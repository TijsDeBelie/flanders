//! The blood and gore mode, which the player switches on in Settings: heads and limbs that come off, bellies laid
//! open, bodies that lie for most of a day while they turn pale and rot, with flies and crows on them, graves dug for
//! them, people who cough, and the dead of the village laid out until somebody buries them. Only what is seen
//! changes: the rules know nothing of it. The blood itself is in effects.rs and remains.rs, the bodies in
//! physics_ragdoll.rs, and what the living look like in figure.rs.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    audio::{Sfx, Sound},
    character_art::{Actor, Fabric, Person},
    effects::Effects,
    field::Camps,
    figure::{COUGH_EVERY, Crowd, Draw, FillCrowd, Geo, Look, Paints, Parts, Pose, mix},
    forest::Forest,
    physics_ragdoll::Corpse,
    remains::Fallen,
    scene::WorldScene,
    session::Session,
    settings::Prefs,
    simclock::SimClock,
    tourney::{Land, Place},
};

/// Stages a plague and unburied dead whatever the rules say (`--gore`), and switches the mode on.
#[derive(Resource)]
pub(crate) struct Staged;

pub(crate) struct GorePlugin;

impl Plugin for GorePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare).add_systems(
            Update,
            (
                (stage, gallery).run_if(resource_exists::<Staged>),
                lay_out.in_set(FillCrowd),
                (fling, spurt, spill, rot, flies, crows, bury, cough).after(FillCrowd),
            ),
        );
    }
}

fn stage(mut prefs: ResMut<Prefs>) {
    if !prefs.gore {
        prefs.gore = true;
    }
}

/// With `--gore`: twelve bodies in two rows beside the hall, from just fallen to bare bones, each second one a raider.
fn gallery(
    session: Option<NonSend<Session>>,
    clock: Res<SimClock>,
    (scene, forest, camps): (Res<WorldScene>, Res<Forest>, Res<Camps>),
    mut toll: ResMut<crate::fight::Toll>,
    mut done: Local<bool>,
) {
    let Some(session) = session.filter(|_| !*done && clock.elapsed_secs() > 1.0) else { return };
    *done = true;
    let (world, origin) = (session.world(), scene.ground().origin());
    let Some(hall) = world.buildings_flat().get(2..4).map(|at| Vec2::new(at[0], at[1])) else { return };
    let land = Land::new(world, &forest, &camps, origin);
    let round = (0..25).map(|i| hall + Vec2::from_angle(i as f32 * 0.8) * i as f32 * 5.0);
    let Some(place) = round.into_iter().find_map(|near| land.near(near, Vec2::new(8.0, 4.0))) else {
        warn!("There is no room for the bodies");
        return;
    };
    let middle = place.at(Vec2::ZERO) - hall;
    info!("The bodies lie at {:.1} {:.1} from the hall", middle.x, middle.y);
    for (i, ago) in [0.0, 6.0, 20.0, 40.0, 70.0, 100.0, 135.0, 170.0, 210.0, 250.0, 330.0, 460.0].into_iter().enumerate() {
        let at = place.at(Vec2::new((i % 6) as f32 * 2.7 - 6.7, if i < 6 { -1.2 } else { 2.6 })) - origin;
        let Some(y) = scene.ground().height(at) else { continue };
        let raider = i % 2 == 1;
        let who = crate::wardrobe::someone(i as f32);
        let look = if raider { crate::wardrobe::outlaw(2, who) } else { crate::wardrobe::soldier([0, 2, 1][i / 2 % 3], 0x2c5aa8, 0, who) };
        let look = Look { tool: 0, shield: None, ..look };
        let yaw = i as f32 * 0.7;
        toll.felled.push(crate::fight::Felled { at: Vec3::new(at.x, y, at.y), yaw, size: 1.0, look, ago });
    }
}

/// A number from 0 to 1 that goes with these.
fn chance(at: Vec3, k: f32) -> f32 {
    ((at.x * 12.99 + at.z * 78.23 + k * 37.72).sin() * 43_758.55).rem_euclid(1.0)
}

// ---- how somebody falls -------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Loss {
    /// What is cut off from this bone on.
    Limb(&'static str),
    /// The belly is laid open.
    Guts,
}

/// How somebody falls, and what they lose.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Fate {
    /// On the face instead of on the back.
    pub front: bool,
    /// Left and right the other way round.
    pub mirrored: bool,
    pub loss: Option<Loss>,
}

impl Fate {
    /// That of who falls here.
    pub(crate) fn of(at: Vec3) -> Self {
        let left = chance(at, 2.0) < 0.5;
        let side = |l, r| if left { l } else { r };
        let loss = match (chance(at, 1.0) * 100.0) as u32 {
            0..8 => Some(Loss::Limb("head")),
            8..17 => Some(Loss::Limb(side("fore-l", "fore-r"))),
            17..23 => Some(Loss::Limb(side("arm-l", "arm-r"))),
            23..31 => Some(Loss::Limb(side("shin-l", "shin-r"))),
            31..47 => Some(Loss::Guts),
            _ => None,
        };
        let front = loss != Some(Loss::Guts) && chance(at, 3.0) < 0.38;
        Self { front, mirrored: chance(at, 4.0) < 0.5, loss }
    }
}

// ---- how a body rots ----------------------------------------------------------------------------

/// Seconds after death when a body turns pale, grey, green and black.
const TURNS: [f32; 4] = [16.0, 60.0, 130.0, 205.0];

fn turned(age: f32) -> u8 {
    TURNS.iter().filter(|&&after| age > after).count() as u8
}

/// What somebody looks like who has been dead for so long.
fn dead_look(look: Look, turned: u8) -> Look {
    let (skin, much, dirt) = match turned {
        0 => return look,
        1 => (0xa99f86, 0.60, 0.05),
        2 => (0x838a6c, 0.80, 0.18),
        3 => (0x5a6040, 0.90, 0.36),
        _ => (0x352d20, 0.95, 0.58),
    };
    Look {
        // (it stays the same person)
        who: look.whose(),
        skin: mix(look.skin, skin, much),
        body: mix(look.body, 0x3a3022, dirt),
        legs: mix(look.legs, 0x332a1e, dirt),
        rot: turned > 2,
        ..look
    }
}

/// A body or a part of one that rots.
#[derive(Component)]
pub(crate) struct Rotting {
    look: Look,
    pieces: Vec<(Entity, Fabric)>,
    born: f32,
    turned: u8,
}

fn rot(
    mut commands: Commands,
    clock: Res<SimClock>,
    parts: Option<ResMut<Parts>>,
    mut paints: Paints,
    mut bodies: Query<&mut Rotting>,
) {
    let Some(mut parts) = parts else { return };
    let now = clock.elapsed_secs();
    // (not all of a battlefield in one frame)
    let mut left = 3;
    for mut body in &mut bodies {
        let turned = turned(now - body.born);
        if turned != body.turned && left > 0 {
            left -= 1;
            body.turned = turned;
            parts.dress_body(&mut commands, &mut paints, &body.pieces, &dead_look(body.look, turned));
        }
    }
}

// ---- what comes off, and what comes out ---------------------------------------------------------

/// Meshes and materials of the gore.
#[derive(Resource)]
pub(crate) struct Meat {
    stump: Handle<Mesh>,
    guts: Handle<Mesh>,
    shroud: Handle<Mesh>,
    swarm: Handle<Mesh>,
    crow: Handle<Mesh>,
    wings: [Handle<Mesh>; 2],
    grave: Handle<Mesh>,
    wet: Handle<StandardMaterial>,
    dried: Handle<StandardMaterial>,
    dull: Handle<StandardMaterial>,
}

/// Something cut off, on its way to the ground.
#[derive(Component)]
struct Flung {
    velocity: Vec3,
    spin: Vec3,
    /// How far its middle is above the ground when it lies there.
    rest: f32,
    size: f32,
    down: bool,
    drip: f32,
}

/// A stump that bleeds in gushes, for so many seconds more.
#[derive(Component)]
struct Spurting {
    left: f32,
    next: f32,
}

#[derive(Component)]
struct Guts {
    born: f32,
}

/// Does to a body what its fate says. Returns what lies apart from it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn maim(
    commands: &mut Commands,
    meat: &Meat,
    (parts, paints): (&mut Parts, &mut Paints),
    (person, actor): (&Person, &Actor),
    (body, standing): (Entity, Transform),
    (fate, look): (Fate, Look),
    now: f32,
) -> (Vec<Entity>, Option<Entity>) {
    let rotting = |pieces: Vec<(Entity, Fabric)>| Rotting { look, pieces, born: now, turned: 0 };
    commands.entity(body).insert(rotting(actor.parts.clone()));
    let cut = match fate.loss {
        None => return default(),
        Some(Loss::Guts) => {
            let guts = commands
                .spawn((
                    Guts { born: now },
                    Mesh3d(meat.guts.clone()),
                    MeshMaterial3d(meat.wet.clone()),
                    Transform::from_scale(Vec3::splat(0.001))
                        .with_rotation(Quat::from_rotation_y(if fate.mirrored { 0.35 } else { -0.1 })),
                ))
                .id();
            commands.entity(body).add_child(guts);
            return default();
        }
        Some(Loss::Limb(cut)) => cut,
    };
    let Some(index) = person.skeleton.iter().position(|bone| bone.name == cut) else { return default() };
    let bone = &person.skeleton[index];
    let (Some(&joint), Some(up)) = (actor.bones.get(index), bone.parent) else { return default() };
    // the rest of the limb shrinks into its joint, and a stump covers the place
    commands.entity(joint).insert(bone.bind.with_scale(Vec3::splat(0.001)));
    let thick = match cut {
        "head" => 1.0,
        "fore-l" | "fore-r" => 0.78,
        _ => 1.12,
    };
    let stump = commands
        .spawn((
            Spurting { left: if cut == "head" { 3.2 } else { 2.0 }, next: 0.0 },
            Mesh3d(meat.stump.clone()),
            MeshMaterial3d(meat.wet.clone()),
            Transform::from_translation(bone.bind.translation)
                .with_rotation(bone.bind.rotation)
                .with_scale(Vec3::splat(thick)),
        ))
        .id();
    commands.entity(actor.bones[up]).add_child(stump);

    // What came off: the same person, everything but that limb shrunk into the joint.
    let at = standing.mul_transform(bone.world_bind).translation;
    let part = |k: f32| chance(at, k) - 0.5;
    let away = Vec3::new(part(5.0) * 4.4, 2.4 + part(6.0) * 2.0, part(7.0) * 4.4);
    let piece = commands
        .spawn((
            Flung {
                velocity: if cut == "head" { away * Vec3::new(1.0, 1.25, 1.0) } else { away },
                spin: Vec3::new(part(8.0) * 16.0, part(9.0) * 10.0, part(10.0) * 16.0),
                rest: if cut == "head" { 0.10 } else { 0.06 },
                size: standing.scale.x,
                down: false,
                drip: 0.0,
            },
            Transform::from_translation(at).with_rotation(standing.rotation).with_scale(standing.scale),
            Visibility::Inherited,
        ))
        .id();
    let mut whole = person.spawn(commands, piece, actor.level);
    person.dress(commands, &mut whole, &look);
    let mut above = Vec::new();
    let mut next = Some(up);
    while let Some(index) = next {
        above.push(index);
        next = person.skeleton[index].parent;
    }
    for &index in &above {
        let small = if person.skeleton[index].parent.is_none() { 0.001 } else { 1.0 };
        commands.entity(whole.bones[index]).insert(Transform::from_scale(Vec3::splat(small)));
    }
    let rest = Transform::from_rotation(bone.world_bind.rotation).with_scale(Vec3::splat(1000.0));
    commands.entity(whole.bones[index]).insert(rest);
    let seen: &[Fabric] = match cut {
        // (the eyes are with the belts and shoes)
        "head" => &[Fabric::Skin, Fabric::Hair, Fabric::Leather],
        "shin-l" | "shin-r" => &[Fabric::Hose, Fabric::Leather, Fabric::Plate],
        _ => &[Fabric::Linen, Fabric::Skin, Fabric::Trim, Fabric::Plate],
    };
    for &(part, fabric) in &whole.parts {
        if !seen.contains(&fabric) {
            commands.entity(part).insert(Visibility::Hidden);
        }
    }
    let end = commands
        .spawn((
            Mesh3d(meat.stump.clone()),
            MeshMaterial3d(meat.wet.clone()),
            Transform::from_scale(Vec3::splat(thick)).with_rotation(Quat::from_rotation_x(PI)),
        ))
        .id();
    commands.entity(piece).add_child(end);
    parts.dress_body(commands, paints, &whole.parts, &look);
    commands.entity(piece).insert(rotting(whole.parts));
    (vec![piece], Some(joint))
}

fn fling(
    clock: Res<SimClock>,
    scene: Res<WorldScene>,
    mut effects: ResMut<Effects>,
    mut fallen: ResMut<Fallen>,
    mut pieces: Query<(&mut Flung, &mut Transform)>,
) {
    let (dt, now) = (clock.delta_secs().min(0.05), clock.elapsed_secs());
    if dt == 0.0 {
        return;
    }
    for (mut piece, mut at) in &mut pieces {
        if piece.down {
            continue;
        }
        piece.velocity.y -= 9.8 * dt;
        at.translation += piece.velocity * dt;
        let spin = piece.spin * dt;
        at.rotation = (Quat::from_scaled_axis(spin) * at.rotation).normalize();
        piece.drip -= dt;
        if piece.drip <= 0.0 {
            piece.drip = 0.05;
            effects.bleed(at.translation, 5, piece.velocity * 0.3);
        }
        let Some(ground) = scene.ground().height(at.translation.xz()) else {
            piece.down = true;
            continue;
        };
        let floor = ground + piece.rest * piece.size;
        if at.translation.y < floor {
            at.translation.y = floor;
            let hard = -piece.velocity.y;
            fallen.splash(at.translation, 0.35 + 0.08 * hard.max(0.0), now * 7.0, now);
            piece.velocity = Vec3::new(piece.velocity.x * 0.45, hard * 0.22, piece.velocity.z * 0.45);
            piece.spin *= 0.45;
            piece.down = piece.velocity.length() < 0.7;
        }
    }
}

fn spurt(
    mut commands: Commands,
    clock: Res<SimClock>,
    mut effects: ResMut<Effects>,
    mut stumps: Query<(Entity, &mut Spurting, &GlobalTransform)>,
) {
    let dt = clock.delta_secs();
    for (entity, mut stump, at) in &mut stumps {
        stump.left -= dt;
        stump.next -= dt;
        if stump.left <= 0.0 {
            commands.entity(entity).remove::<Spurting>();
        } else if stump.next <= 0.0 && dt > 0.0 {
            stump.next = 0.07;
            // the heart still beats, weaker and weaker
            let beat = 0.35 + 0.65 * (stump.left * 9.0).sin().abs();
            let force = beat * (0.7 + stump.left * 0.5);
            effects.bleed(at.translation(), 7, (at.up() * 1.1 + Vec3::Y * 0.5) * force);
        }
    }
}

fn spill(clock: Res<SimClock>, meat: Option<Res<Meat>>, mut guts: Query<(&Guts, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>) {
    let Some(meat) = meat else { return };
    let now = clock.elapsed_secs();
    for (guts, mut transform, mut material) in &mut guts {
        let age = now - guts.born;
        let out = ((age - 0.35) / 1.1).clamp(0.001, 1.0);
        let out = out * (2.0 - out);
        transform.scale = Vec3::new(out, 0.6 + 0.4 * out, out).max(Vec3::splat(0.001));
        if turned(age) > 1 && material.0 != meat.dried {
            material.0 = meat.dried.clone();
        }
    }
}

// ---- flies and crows ----------------------------------------------------------------------------

/// Where there is something dead to come to, for how long it has been there.
fn carrion<'a>(bodies: impl Iterator<Item = &'a Corpse>, laid: &Laid, now: f32) -> Vec<(Vec3, f32)> {
    let bodies = bodies.map(|body| (body.middle, now - body.born));
    bodies.chain(laid.0.iter().map(|&(at, yaw)| (at - Vec3::new(yaw.sin(), 0.0, yaw.cos()) * 0.9, 150.0))).collect()
}

#[derive(Component)]
struct Swarm(usize);

const SWARMS: usize = 9;
/// Seconds after death when the flies come, and until when they stay.
const FLIES: (f32, f32) = (55.0, 330.0);

fn flies(
    clock: Res<SimClock>,
    prefs: Res<Prefs>,
    laid: Res<Laid>,
    bodies: Query<&Corpse>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut swarms: Query<(&Swarm, &mut Transform, &mut Visibility)>,
) {
    let Some(camera) = camera else { return };
    let (now, eye) = (clock.elapsed_secs(), camera.translation());
    let mut places: Vec<(Vec3, f32)> = Vec::new();
    if prefs.gore {
        places = carrion(bodies.iter(), &laid, now);
        places.retain(|(at, age)| *age > FLIES.0 && *age < FLIES.1 && at.distance_squared(eye) < 34.0 * 34.0);
        places.sort_by(|a, b| a.0.distance_squared(eye).total_cmp(&b.0.distance_squared(eye)));
    }
    for (swarm, mut transform, mut visibility) in &mut swarms {
        // (two clouds that turn through each other over every body)
        let Some(&(at, age)) = places.get(swarm.0 / 2) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let t = now + swarm.0 as f32 * 3.7;
        let way = if swarm.0.is_multiple_of(2) { 1.0 } else { -1.3 };
        let many = ((age - FLIES.0) / 30.0).clamp(0.2, 1.0);
        transform.translation = at + Vec3::new((t * 1.9).sin() * 0.12, 0.42 + (t * 2.7).sin() * 0.07, (t * 1.4).cos() * 0.12);
        transform.rotation = Quat::from_euler(EulerRot::YXZ, t * 2.6 * way, (t * 3.3).sin() * 0.8, (t * 2.9).cos() * 0.8);
        transform.scale = Vec3::splat(many * (0.85 + 0.2 * (t * 7.0).sin()));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Flight {
    Away,
    Coming,
    Eating,
    Leaving,
}

#[derive(Component)]
struct Crow {
    flight: Flight,
    /// Seconds left of that.
    left: f32,
    /// The place on the ground, and where it comes from and goes to.
    spot: Vec3,
    from: Vec3,
    seed: f32,
}

#[derive(Component)]
struct Wing(f32);

const CROWS: usize = 6;
const COMING: f32 = 2.6;
const LEAVING: f32 = 2.4;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn crows(
    clock: Res<SimClock>,
    prefs: Res<Prefs>,
    laid: Res<Laid>,
    session: Option<NonSend<Session>>,
    crowd: Res<Crowd>,
    bodies: Query<&Corpse>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut crows: Query<(&mut Crow, &mut Transform, &mut Visibility), Without<Wing>>,
    mut wings: Query<(&Wing, &ChildOf, &mut Transform, &mut Visibility), Without<Crow>>,
    mut sound: Option<ResMut<Sound>>,
) {
    let (Some(camera), Some(session)) = (camera, session) else { return };
    let (now, dt, eye) = (clock.elapsed_secs(), clock.delta_secs(), camera.translation());
    let quiet = prefs.gore && !session.world().battle_active();
    let mut food = if quiet { carrion(bodies.iter(), &laid, now) } else { Vec::new() };
    food.retain(|(at, age)| *age > 28.0 && at.distance_squared(eye) < 110.0 * 110.0);
    for (mut crow, mut transform, mut visibility) in &mut crows {
        crow.left -= dt;
        let seed = crow.seed;
        let dice = |k: f32| chance(Vec3::new(seed, 0.0, (now * 3.0).floor()), k);
        match crow.flight {
            Flight::Away if crow.left <= 0.0 => {
                crow.left = 1.5;
                if !food.is_empty() {
                    let (at, _) = food[(dice(1.0) * food.len() as f32) as usize % food.len()];
                    let turn = dice(2.0) * TAU;
                    let spot = at + Vec3::new(turn.cos(), 0.0, turn.sin()) * (0.45 + 0.35 * dice(3.0));
                    if spot.distance(eye) > 8.0 {
                        let far = Vec3::new((turn + 0.6).cos() * 17.0, 9.0 + dice(4.0) * 4.0, (turn + 0.6).sin() * 17.0);
                        (crow.spot, crow.from) = (spot, spot + far);
                        (crow.flight, crow.left) = (Flight::Coming, COMING);
                    }
                }
            }
            Flight::Coming if crow.left <= 0.0 => {
                (crow.flight, crow.left) = (Flight::Eating, 14.0 + 26.0 * dice(5.0));
                if dice(6.0) < 0.5
                    && let Some(sound) = &mut sound
                {
                    sound.play_at(Sfx::Caw, crow.spot);
                }
            }
            Flight::Eating => {
                let scared = |at: Vec3, near: f32| at.distance_squared(crow.spot) < near * near;
                let people = || crowd.people.iter().any(|one| one.pose != Pose::Lie && scared(one.at, 2.6));
                if crow.left <= 0.0 || !quiet || scared(eye, 5.5) || people() {
                    let turn = dice(7.0) * TAU;
                    crow.from = crow.spot + Vec3::new(turn.cos() * 19.0, 11.0, turn.sin() * 19.0);
                    (crow.flight, crow.left) = (Flight::Leaving, LEAVING);
                }
            }
            Flight::Leaving if crow.left <= 0.0 => (crow.flight, crow.left) = (Flight::Away, 3.0 + 9.0 * dice(8.0)),
            _ => {}
        }
        let shown = crow.flight != Flight::Away;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let (at, way, nose) = match crow.flight {
            Flight::Coming => {
                let left = (crow.left / COMING).clamp(0.0, 1.0);
                (crow.spot.lerp(crow.from, left * left), crow.spot - crow.from, 0.15 - 0.5 * (1.0 - left).powi(3))
            }
            Flight::Leaving => {
                let gone = 1.0 - (crow.left / LEAVING).clamp(0.0, 1.0);
                (crow.spot.lerp(crow.from, gone * gone), crow.from - crow.spot, -0.35)
            }
            // it pecks a few times, looks up, and hops round a little
            _ => {
                let t = now * 1.3 + seed * 9.0;
                let pecks = if (t * 0.31).sin() > -0.2 { (t * 4.2).sin().max(0.0).powi(2) } else { 0.0 };
                let step = (t * 0.23).floor() + ((t * 0.23).fract() * 7.0).min(1.0);
                let hop = ((t * 0.23).fract() * 7.0).min(1.0);
                let turn = seed * 6.0 + step * 1.9;
                let up = Vec3::Y * (hop * PI).sin() * 0.09;
                (crow.spot + up, Vec3::new(turn.cos(), 0.0, turn.sin()), pecks * 0.75)
            }
        };
        *transform = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(way.x.atan2(way.z)) * Quat::from_rotation_x(nose));
    }
    for (wing, of, mut transform, mut visibility) in &mut wings {
        let Ok((crow, ..)) = crows.get(of.parent()) else { continue };
        let open = matches!(crow.flight, Flight::Coming | Flight::Leaving);
        visibility.set_if_neq(if open { Visibility::Inherited } else { Visibility::Hidden });
        if open {
            transform.rotation = Quat::from_rotation_z(wing.0 * (0.15 + 0.75 * (now * 21.0 + crow.seed).sin()));
        }
    }
}

// ---- graves, and the dead of the village --------------------------------------------------------

#[derive(Component)]
struct Grave(f32);

const CHAPEL: u8 = 17;
const GRAVEYARD: u8 = 40;
/// Seconds a body lies before the first is buried, from one grave to the next, and how long a grave is seen.
const WAKE: f32 = 150.0;
const DIGGING: f32 = 18.0;
const SUNKEN: f32 = 700.0;

/// With a chapel or a graveyard the fallen round the village get a grave, one after another, once the fight is over.
fn bury(
    mut commands: Commands,
    clock: Res<SimClock>,
    prefs: Res<Prefs>,
    meat: Option<Res<Meat>>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    mut bodies: Query<&mut Corpse>,
    graves: Query<(Entity, &Grave)>,
    mut wait: Local<f32>,
) {
    let (Some(meat), Some(session)) = (meat, session) else { return };
    let now = clock.elapsed_secs();
    for (entity, grave) in &graves {
        if !prefs.gore || now - grave.0 > SUNKEN || grave.0 > now {
            commands.entity(entity).despawn();
        }
    }
    *wait -= clock.delta_secs();
    let world = session.world();
    if !prefs.gore || *wait > 0.0 || world.battle_active() {
        return;
    }
    *wait = 1.0;
    let Some(mut body) = bodies.iter_mut().filter(|body| now - body.born > WAKE).min_by(|a, b| a.born.total_cmp(&b.born)) else {
        return;
    };
    let ground = scene.ground();
    let here = body.middle.xz() + ground.origin();
    let buildings = world.buildings_flat();
    let mut near = false;
    let mut blessed = false;
    for b in buildings.chunks_exact(10) {
        blessed |= matches!(b[0] as u8, CHAPEL | GRAVEYARD);
        near |= Vec2::new(b[2], b[3]).distance_squared(here) < 45.0 * 45.0;
    }
    if !near || !blessed {
        return;
    }
    *wait = DIGGING;
    body.buried = true;
    if let Some(y) = ground.height(body.middle.xz()) {
        commands.spawn((
            Grave(now),
            Mesh3d(meat.grave.clone()),
            MeshMaterial3d(meat.dull.clone()),
            Transform::from_xyz(body.middle.x, y, body.middle.z)
                .with_rotation(Quat::from_rotation_y(chance(body.middle, 1.0) * 0.5)),
        ));
    }
}

/// The dead of the village who wait for a grave: where their feet are, and which way those point.
#[derive(Resource, Default)]
struct Laid(Vec<(Vec3, f32)>);

#[derive(Component)]
struct Shroud(usize);

/// The most that are laid out, and how many side by side.
const LAID: usize = 12;
const ROW: usize = 6;

#[allow(clippy::too_many_arguments)]
fn lay_out(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    prefs: Res<Prefs>,
    staged: Option<Res<Staged>>,
    (scene, forest, camps): (Res<WorldScene>, Res<Forest>, Res<Camps>),
    meat: Option<Res<Meat>>,
    mut laid: ResMut<Laid>,
    mut crowd: ResMut<Crowd>,
    mut shrouds: Query<(&Shroud, &mut Transform, &mut Visibility)>,
    // the place, for the village with so many buildings at this origin
    mut place: Local<Option<((usize, Vec2), Option<Place>)>>,
) {
    let (Some(session), Some(meat)) = (session, meat) else { return };
    let world = session.world();
    let count = match (prefs.gore, staged.is_some()) {
        (false, _) => 0,
        (true, true) => 8,
        // (nobody is out to lay them down while there is a fight)
        (true, false) => (world.vitals()[9] as usize).min(LAID),
    };
    laid.0.clear();
    if count == 0 {
        *place = None;
    } else {
        let (ground, buildings) = (scene.ground(), world.buildings_flat());
        let origin = ground.origin();
        let village = (buildings.len(), origin);
        if place.as_ref().is_none_or(|(of, _)| *of != village) {
            let rank = |kind: f32| match kind as u8 {
                GRAVEYARD => 0,
                CHAPEL => 1,
                15 => 2,
                _ => 3,
            };
            let beside = buildings.chunks_exact(10).min_by_key(|b| rank(b[0])).map(|b| Vec2::new(b[2], b[3]));
            let land = Land::new(world, &forest, &camps, origin);
            // (in a crowded village they lie farther away)
            let found = beside.and_then(|near| {
                (0..16)
                    .map(|i| near + Vec2::from_angle(i as f32 * 0.8) * i as f32 * 8.0)
                    .find_map(|near| land.near(near, Vec2::new(ROW as f32 * 0.5, 2.3)))
            });
            if staged.is_some()
                && let (Some(place), Some(hall)) = (&found, buildings.get(2..4))
            {
                let at = place.at(Vec2::ZERO) - Vec2::new(hall[0], hall[1]);
                info!("The dead are laid out at {:.1} {:.1} from the hall", at.x, at.y);
            }
            *place = Some((village, found));
        }
        if let Some((_, Some(place))) = &*place {
            for i in 0..count {
                let (column, row) = ((i % ROW) as f32, (i / ROW) as f32);
                let off = Vec2::new((column + 0.5) * 0.98 - ROW as f32 * 0.49, if row > 0.0 { -0.35 } else { 1.95 });
                let at = place.at(off) - origin;
                let feet = place.at(off + Vec2::Y) - place.at(off);
                if let Some(y) = ground.height(at) {
                    let askew = (chance(Vec3::splat(i as f32), 1.0) - 0.5) * 0.16;
                    laid.0.push((Vec3::new(at.x, y, at.y), feet.x.atan2(feet.y) + askew));
                }
            }
        }
    }
    for i in shrouds.iter().count()..laid.0.len() {
        commands.spawn((
            Shroud(i),
            Mesh3d(meat.shroud.clone()),
            MeshMaterial3d(meat.dull.clone()),
            Transform::from_scale(Vec3::ZERO),
            Visibility::Hidden,
        ));
    }
    // every third has no shroud yet
    let bare = |i: usize| i % 3 == 1;
    for (shroud, mut transform, mut visibility) in &mut shrouds {
        let Some(&(at, yaw)) = laid.0.get(shroud.0).filter(|_| !bare(shroud.0)) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let long = 0.94 + 0.12 * chance(Vec3::splat(shroud.0 as f32), 2.0);
        transform.set_if_neq(
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)).with_scale(Vec3::splat(long)),
        );
    }
    for (i, &(at, yaw)) in laid.0.iter().enumerate().filter(|(i, _)| bare(*i)) {
        let woman = i % 2 == 0;
        let look = Look {
            body: [0x7d7360, 0x6a5f52, 0x8a8068][i / 3 % 3],
            legs: 0x4a3f34,
            skin: [0xd9b896, 0xc89f78][i / 3 % 2],
            dress: woman,
            who: crate::wardrobe::someone(i as f32 * 1.3),
            sores: true,
            ..default()
        };
        crowd.people.push(Draw { at, yaw, pose: Pose::Lie, look: dead_look(look, 1 + (i / 3 % 2) as u8), scale: 1.0, ..default() });
    }
}

/// Those who are ill cough, some of them blood.
fn cough(
    clock: Res<SimClock>,
    crowd: Res<Crowd>,
    camera: Option<Single<&GlobalTransform, With<Camera3d>>>,
    mut effects: ResMut<Effects>,
    mut sound: Option<ResMut<Sound>>,
) {
    let Some(camera) = camera else { return };
    let (dt, eye) = (clock.delta_secs(), camera.translation());
    let begins = |one: &&Draw| {
        one.look.ill
            && one.pose == Pose::Idle
            && one.phase.rem_euclid(COUGH_EVERY) < dt
            && one.at.distance_squared(eye) < 18.0 * 18.0
    };
    for one in crowd.people.iter().filter(begins).take(2) {
        let ahead = Vec3::new(one.yaw.sin(), 0.0, one.yaw.cos());
        let mouth = one.at + (Vec3::Y * 1.48 + ahead * 0.32) * one.scale;
        if one.look.sores {
            effects.bleed(mouth, 4, ahead * 1.1);
        }
        if let Some(sound) = &mut sound {
            sound.play_at(Sfx::Cough, mouth);
        }
    }
}

// ---- the pieces ---------------------------------------------------------------------------------

/// A tube along these places, this thick at each.
fn tube(path: &[(Vec3, f32)], colour: impl Fn(f32) -> u32) -> Geo {
    const ROUND: usize = 7;
    let (mut positions, mut normals, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, &(at, thick)) in path.iter().enumerate() {
        let (before, after) = (path[i.saturating_sub(1)].0, path[(i + 1).min(path.len() - 1)].0);
        let along = (after - before).normalize_or(Vec3::X);
        let side = along.cross(if along.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalize_or(Vec3::Y);
        let over = side.cross(along);
        let hex = colour(i as f32 / path.len() as f32);
        let tint = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).to_linear().to_f32_array();
        for k in 0..ROUND {
            let a = k as f32 / ROUND as f32 * TAU;
            let out = side * a.cos() + over * a.sin();
            positions.push((at + out * thick).to_array());
            normals.push(out.to_array());
            colours.push(tint);
        }
        if i > 0 {
            let (last, this) = (((i - 1) * ROUND) as u32, (i * ROUND) as u32);
            for k in 0..ROUND as u32 {
                let next = (k + 1) % ROUND as u32;
                indices.extend([last + k, last + next, this + k, last + next, this + next, this + k]);
            }
        }
    }
    let uvs = positions.iter().map(|p: &[f32; 3]| [p[0] * 3.0, p[1] * 3.0]).collect();
    Geo::from_parts(positions, normals, uvs, colours, indices)
}

/// What comes out of a belly, for somebody who stands upright (they lie on their back when it is seen, so forwards is
/// up): coils on the belly that slide off on one side.
fn guts() -> Geo {
    const LONG: usize = 170;
    let path: Vec<(Vec3, f32)> = (0..LONG)
        .map(|i| {
            let s = i as f32 / (LONG - 1) as f32;
            let wobble = Vec3::new((s * 61.0).sin(), (s * 47.0 + 1.0).sin(), (s * 53.0 + 2.0).sin()) * 0.012;
            let coil = |middle: Vec3, wide: f32, turns: f32, s: f32| {
                let a = s * turns * TAU;
                middle + Vec3::new(a.cos() * wide, a.sin() * wide * 0.8, (s * 9.0).sin() * 0.018)
            };
            // on the belly, over the side, and on the ground beside it
            let on = coil(Vec3::new(0.02, 1.02, 0.155 + 0.03 * s), 0.045 + 0.06 * s, 7.0, s);
            let over = s - 0.52;
            let down = coil(Vec3::new(0.43, 0.98, -0.125), 0.05 + 0.16 * over.max(0.0), 6.0, s);
            let slide = (over / 0.12).clamp(0.0, 1.0);
            let slide = slide * slide * (3.0 - 2.0 * slide);
            let arch = (slide * PI).sin() * 0.06;
            let bulge = 1.0 + 0.2 * (i as f32 * 1.25).sin();
            (on.lerp(down, slide) + wobble + Vec3::Z * arch, 0.0185 * bulge)
        })
        .collect();
    tube(&path, |s| if (s * 40.0).sin() > 0.5 { 0x5e1b17 } else { 0x7e332c })
        .with(Geo::ellipsoid(Vec3::new(0.085, 0.055, 0.03), 0x4a100e, Vec3::new(-0.05, 1.10, 0.135), 0.2, 1))
        .with(Geo::ellipsoid(Vec3::new(0.13, 0.10, 0.02), 0x3c0808, Vec3::new(0.01, 1.03, 0.122), 0.0, 1))
        .with(Geo::ellipsoid(Vec3::new(0.05, 0.035, 0.03), 0x6c1a16, Vec3::new(0.34, 1.08, -0.12), 0.0, 1))
}

/// Raw flesh with the bone in the middle, at the end of what is left of a limb.
fn stump() -> Geo {
    Geo::ellipsoid(Vec3::new(0.054, 0.026, 0.054), 0x5e0c0a, Vec3::ZERO, 0.0, 1)
        .with(Geo::cylinder(0.017, 0.019, 0.05, 8, 0xd8ccb0).moved(Vec3::Y * -0.018))
        .with(Geo::cylinder(0.017, 0.019, 0.05, 8, 0xd8ccb0).moved(Vec3::Y * 0.018))
        .with(Geo::ellipsoid(Vec3::new(0.02, 0.018, 0.014), 0x8a221c, Vec3::new(0.026, 0.014, 0.018), 0.3, 0))
        .with(Geo::ellipsoid(Vec3::new(0.016, 0.02, 0.018), 0x7a1814, Vec3::new(-0.022, 0.012, -0.024), 0.0, 0))
}

/// Somebody in a shroud, the feet at the middle, lying away from there along -z as `Pose::Lie` does.
fn shroud() -> Geo {
    const LINEN: u32 = 0xc9bd9f;
    let profile = [
        (0.0, 0.0),
        (0.075, 0.015),
        (0.095, 0.08),
        (0.082, 0.20),
        (0.095, 0.46),
        (0.150, 0.80),
        (0.185, 1.12),
        (0.195, 1.34),
        (0.105, 1.47),
        (0.112, 1.60),
        (0.075, 1.71),
        (0.0, 1.745),
    ];
    let stain = |p: Vec3| {
        let blot = |at: Vec3, size: f32| (1.3 - p.distance(at) / size).clamp(0.0, 1.0);
        blot(Vec3::new(0.05, 0.16, -1.05), 0.24).max(blot(Vec3::new(-0.05, 0.14, -1.58), 0.13)) * 0.75
    };
    let body = Geo::lathe(&[&profile], 14, 0xffffff)
        .scaled(Vec3::new(1.15, 1.0, 0.82))
        .turned(Quat::from_rotation_x(-FRAC_PI_2))
        .moved(Vec3::Y * 0.125)
        .coat(LINEN, 0x5a2a1c, stain);
    [(0.24, 0.10), (0.84, 0.164), (1.45, 0.122)].into_iter().fold(body, |body, (along, wide)| {
        let rope = Geo::cylinder(wide, wide, 0.028, 14, 0x6e5a3c)
            .scaled(Vec3::new(1.15, 1.0, 0.84))
            .turned(Quat::from_rotation_x(-FRAC_PI_2));
        body.with(rope.moved(Vec3::new(0.0, 0.125, -along)))
    })
}

/// Flies: specks in a ball, thickest in its middle.
fn swarm() -> Geo {
    (0..17).fold(Geo::default(), |swarm, i| {
        let part = |k: f32| chance(Vec3::splat(i as f32), k) - 0.5;
        let at = Vec3::new(part(1.0), part(2.0) * 0.7, part(3.0)) * (0.5 + 1.1 * chance(Vec3::splat(i as f32), 4.0));
        swarm.with(Geo::boxed(Vec3::new(0.011, 0.009, 0.015), 0x0c0d10, at))
    })
}

fn crow() -> Geo {
    const BLACK: u32 = 0x17181d;
    Geo::ellipsoid(Vec3::new(0.068, 0.072, 0.145), BLACK, Vec3::new(0.0, 0.155, 0.0), -0.25, 1)
        .with(Geo::ellipsoid(Vec3::new(0.044, 0.046, 0.056), BLACK, Vec3::new(0.0, 0.245, 0.135), 0.0, 1))
        .with(Geo::taper(Vec3::new(0.0, 0.243, 0.175), Vec3::new(0.0, 0.226, 0.25), 0.017, 0.004, 0x2a2a2c))
        .with(Geo::boxed(Vec3::new(0.062, 0.012, 0.17), BLACK, Vec3::ZERO).turned(Quat::from_rotation_x(-0.2)).moved(Vec3::new(0.0, 0.115, -0.19)))
        .with(Geo::ellipsoid(Vec3::new(0.018, 0.05, 0.135), 0x101116, Vec3::new(0.062, 0.165, -0.03), -0.2, 1))
        .with(Geo::ellipsoid(Vec3::new(0.018, 0.05, 0.135), 0x101116, Vec3::new(-0.062, 0.165, -0.03), -0.2, 1))
        .with(Geo::boxed(Vec3::new(0.01, 0.10, 0.01), 0x242222, Vec3::new(0.03, 0.05, 0.02)))
        .with(Geo::boxed(Vec3::new(0.01, 0.10, 0.01), 0x242222, Vec3::new(-0.03, 0.05, 0.02)))
}

/// An open wing on this side, seen from above and from below.
fn wing(side: f32) -> Geo {
    let at = |x: f32, z: f32| Vec3::new(x * side, 0.0, z);
    let [root, back, elbow, tip, trail] = [at(0.03, 0.07), at(0.03, -0.08), at(0.22, 0.10), at(0.46, -0.03), at(0.24, -0.10)];
    let faces = [[root, back, elbow], [elbow, back, trail], [elbow, trail, tip]];
    let turned = faces.map(|[a, b, c]| [a, c, b]);
    Geo::triangles(&[faces, turned].concat(), 0x14151a)
}

/// Fresh earth with a cross of two sticks.
fn grave() -> Geo {
    let earth = (0..9).fold(
        Geo::ellipsoid(Vec3::new(0.46, 0.21, 0.98), 0x4e3b28, Vec3::ZERO, 0.0, 2),
        |earth, i| {
            let part = |k: f32| chance(Vec3::splat(i as f32 + 0.5), k) - 0.5;
            let clod = Vec3::new(part(1.0) * 0.85, 0.05 + 0.1 * chance(Vec3::splat(i as f32), 2.0), part(3.0) * 1.7);
            earth.with(Geo::ellipsoid(Vec3::new(0.10, 0.06, 0.09), 0x5a452f, clod, part(4.0), 0))
        },
    );
    earth
        .with(Geo::boxed(Vec3::new(0.06, 0.95, 0.05), 0x6b553b, Vec3::new(0.0, 0.40, -1.02)))
        .with(Geo::boxed(Vec3::new(0.46, 0.06, 0.05), 0x6b553b, Vec3::new(0.0, 0.62, -0.985)))
}

fn prepare(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.init_resource::<Laid>();
    let mut material = |roughness: f32, reflectance: f32, tint: Color| {
        materials.add(StandardMaterial { base_color: tint, perceptual_roughness: roughness, reflectance, ..default() })
    };
    let (wet, dried, dull) = (
        material(0.44, 0.25, Color::WHITE),
        material(0.75, 0.3, Color::srgb(0.52, 0.42, 0.34)),
        material(0.92, 0.25, Color::WHITE),
    );
    let mut mesh = |geo: Geo| meshes.add(geo.mesh());
    let meat = Meat {
        stump: mesh(stump()),
        guts: mesh(guts()),
        shroud: mesh(shroud()),
        swarm: mesh(swarm()),
        crow: mesh(crow()),
        wings: [mesh(wing(1.0)), mesh(wing(-1.0))],
        grave: mesh(grave()),
        wet,
        dried,
        dull,
    };
    for i in 0..SWARMS * 2 {
        commands.spawn((
            Swarm(i),
            Mesh3d(meat.swarm.clone()),
            MeshMaterial3d(meat.dull.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
    for i in 0..CROWS {
        let seed = i as f32 * 0.618;
        commands
            .spawn((
                Crow { flight: Flight::Away, left: 1.0 + i as f32 * 1.7, spot: Vec3::ZERO, from: Vec3::ZERO, seed },
                Mesh3d(meat.crow.clone()),
                MeshMaterial3d(meat.dull.clone()),
                Transform::default(),
                Visibility::Hidden,
            ))
            .with_children(|crow| {
                for (mesh, side) in meat.wings.iter().zip([1.0, -1.0]) {
                    crow.spawn((
                        Wing(side),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(meat.dull.clone()),
                        Transform::from_xyz(0.0, 0.18, 0.0),
                        Visibility::Hidden,
                    ));
                }
            });
    }
    commands.insert_resource(meat);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_lose_a_limb_and_nobody_with_an_open_belly_lies_on_it() {
        let fates: Vec<Fate> = (0..2000).map(|i| Fate::of(Vec3::new(i as f32 * 1.7, 0.0, (i % 41) as f32 * 2.3))).collect();
        let share = |of: fn(&Fate) -> bool| fates.iter().filter(|fate| of(fate)).count() as f32 / 2000.0;
        let heads = share(|fate| fate.loss == Some(Loss::Limb("head")));
        let limbs = share(|fate| matches!(fate.loss, Some(Loss::Limb(cut)) if cut != "head"));
        let guts = share(|fate| fate.loss == Some(Loss::Guts));
        assert!((0.04..0.13).contains(&heads) && (0.15..0.32).contains(&limbs) && (0.10..0.23).contains(&guts), "{heads} {limbs} {guts}");
        assert!(!fates.iter().any(|fate| fate.front && fate.loss == Some(Loss::Guts)));
        assert!((0.2..0.45).contains(&share(|fate| fate.front)));
        assert_eq!(Fate::of(Vec3::X), Fate::of(Vec3::X), "the same place, the same fate");
    }

    #[test]
    fn a_body_turns_step_by_step_and_is_black_before_only_bones_are_left() {
        let look = Look { skin: 0xe8c4a0, body: 0x3b5f8c, legs: 0x4a3a2a, blood: 2, ..default() };
        assert_eq!(dead_look(look, turned(1.0)), look, "who has just died looks as before");
        let bright = |hex: u32| (hex >> 16 & 255) + (hex >> 8 & 255) + (hex & 255);
        let skins: Vec<u32> = [70.0, 140.0, 220.0].map(|age| bright(dead_look(look, turned(age)).skin)).to_vec();
        assert!(skins.windows(2).all(|two| two[1] < two[0]), "darker and darker: {skins:?}");
        assert!(dead_look(look, turned(220.0)).rot && turned(crate::remains::pace(true).rotten) == TURNS.len() as u8);
    }

    #[test]
    fn guts_lie_on_the_belly_and_beside_the_body_and_a_shroud_covers_a_body() {
        let (low, high) = guts().bounds();
        // (the body lies 0.18 m over the ground, and what was in front is above)
        assert!(low.z > -0.18 && high.z < 0.30, "{low} {high}");
        assert!(low.x > -0.25 && high.x > 0.45 && high.x < 0.75, "{low} {high}");
        let (low, high) = shroud().bounds();
        assert!(low.y > -0.05 && high.y < 0.4 && low.z < -1.6 && high.z < 0.1, "{low} {high}");
        let (low, _) = grave().bounds();
        assert!(low.y < -0.05, "a grave is not on top of the ground");
    }

    #[test]
    fn a_wing_is_seen_from_both_sides() {
        let wing = wing(1.0);
        let (_, normals, ..) = wing.raw();
        assert!(normals.iter().any(|n| n[1] > 0.9) && normals.iter().any(|n| n[1] < -0.9));
    }
}
