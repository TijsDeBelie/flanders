//! The wild places you have found (web/src/render/camps.ts and the `place` functions of
//! main.ts): their models on the map, the people who live there, the smoke of their fires, and
//! what the core tells of them. The shapes are in wild_art.rs, the page in wild_page.rs.

use std::{collections::HashMap, f32::consts::FRAC_PI_2};

use bevy::{light::NotShadowCaster, prelude::*};
use game_core::World;

use crate::{
    barriers::{Barriers, Cuts, Standing},
    camera::Orbit,
    effects::Effects,
    figure::{Crowd, Draw, FillCrowd, Geo, Look, Pose, hat, tool},
    scene::WorldScene,
    session::Session,
    simclock::SimClock,
    wardrobe::{self, Wear},
    wild_art::{self, Fate, Flag, Layer, PLACE_RADIUS},
};

pub(crate) const NAMES: [&str; 8] = [
    "Abbey",
    "Ruined castle",
    "Bandit camp",
    "Lair",
    "Plague Doctor's camp",
    "Abandoned mineshaft",
    "Manor site",
    "Territory",
];

/// How often the list of places is read again, in ticks of the simulation.
const LOOK_EVERY: u64 = 5;
/// Beyond this distance from what the camera looks at no smoke rises.
const SMOKE_REACH: f32 = 260.0;
const SMOKE_EVERY: f32 = 0.35;
const SKINS: [u32; 5] = [0xe0b48f, 0xc99a74, 0xa87655, 0xe8c4a0, 0x8a5c3c];

/// A wild place as the core tells it (`neutral_info`); `a`, `b` and `c` depend on the kind.
/// Abbey: goodwill, days to the next healing, days it lies sacked. Camp: times it came back,
/// days before outlaws may return, watched. Shaft: garrison, ore a day, the ore.
/// The marker of a territory (territories.rs) is one more kind: `a` is our garrison there.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Place {
    pub kind: u8,
    pub at: Vec2,
    pub done: bool,
    /// The strength an army needs to clear a camp.
    pub need: f32,
    pub gold: i32,
    pub iron: i32,
    /// A camp's strength (0 to 1); a shaft's chance of an attack a day, in percent.
    pub h: f32,
    pub index: u32,
    pub a: i32,
    pub b: i32,
    pub c: i32,
    /// A shaft's road, the ore at its mouth, the ore on the mule train and the days it takes.
    pub road: bool,
    pub pile: i32,
    pub cart: i32,
    pub cart_days: i32,
}

impl Place {
    fn read(v: &[f32]) -> Option<Self> {
        let v: &[f32; 16] = v.try_into().ok()?;
        Some(Self {
            kind: v[0] as u8,
            at: Vec2::new(v[1], v[2]),
            done: v[3] > 0.0,
            need: v[4],
            gold: v[5] as i32,
            iron: v[6] as i32,
            h: v[7],
            index: v[8].max(0.0) as u32,
            a: v[9] as i32,
            b: v[10] as i32,
            c: v[11] as i32,
            road: v[12] > 0.0,
            pile: v[13] as i32,
            cart: v[14] as i32,
            cart_days: v[15] as i32,
        })
    }

    /// The place whose centre is at `at` (map coordinates), if it is known.
    pub(crate) fn known(world: &World, at: Vec2) -> Option<Self> {
        Self::read(&world.neutral_info(at.x, at.y, 3.0)).or_else(|| crate::territories::place(world, at, 1.0))
    }

    pub(crate) fn name(&self) -> &'static str {
        NAMES[usize::from(self.kind.min(7))]
    }

    pub(crate) fn strength_word(&self) -> &'static str {
        match self.h {
            ..0.25 => "weak",
            ..0.55 => "well armed",
            ..0.8 => "strong",
            _ => "fearsome",
        }
    }

    pub(crate) fn status(&self) -> String {
        match (self.kind, self.done) {
            (7, true) if self.a > 0 => format!("Yours: {} soldiers hold it", self.a),
            (7, true) => "Yours".into(),
            (6, _) => match self.a {
                2 => "Tower House",
                3 => "Knight's fee",
                _ => "Manor House",
            }
            .into(),
            (5, true) => format!("Yours: {} soldiers hold it", self.a),
            (5, false) => "Abandoned".into(),
            (0, _) if self.c == 1 => "Sacked by outlaws (1 day)".into(),
            (0, _) if self.c > 0 => format!("Sacked by outlaws ({} days)", self.c),
            (0, true) => "Visited: the monks have helped you".into(),
            (0, false) => "The monks will help an army that comes to them".into(),
            (1, true) => "Looted".into(),
            (1, false) => "Its hoard is still there".into(),
            (_, true) => "Cleared".into(),
            (_, false) => "Still held".into(),
        }
    }

    /// The note beside the pointer (main.ts `placeTip`).
    pub(crate) fn tip(&self, armies: usize) -> String {
        const TIMES: [&str; 6] = ["", "second", "third", "fourth", "fifth", "sixth"];
        let mut words = format!("{} · ", self.name());
        if self.kind == 2 && !self.done {
            words += self.strength_word();
            if self.a > 0 {
                let time = TIMES.get(self.a as usize).copied().unwrap_or("umpteenth");
                words += &format!(", back for the {time} time");
            }
            words += " · ";
        }
        words += &self.status();
        words += " · click for details";
        if armies > 0 && !self.done {
            words += " · right-click to send the selected armies in";
        }
        words
    }
}

/// The wild place on the ground at `at` (map coordinates), if one has been found there.
pub(crate) fn place_at(world: &World, at: Vec2) -> Option<Place> {
    world
        .neutrals_flat()
        .chunks_exact(4)
        .map(|place| (place[0] as usize, Vec2::new(place[1], place[2])))
        .filter(|(kind, centre)| {
            PLACE_RADIUS
                .get(*kind)
                .is_some_and(|radius| centre.distance(at) < *radius)
        })
        .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
        .and_then(|(_, centre)| Place::known(world, centre))
        .or_else(|| crate::territories::place(world, at, crate::territories::RADIUS))
}

pub(crate) struct WildPlugin;

impl Plugin for WildPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WildView>()
            .add_systems(Startup, prepare)
            .add_systems(
                Update,
                (
                    sync.after(crate::terrain::refresh_foundations),
                    stir,
                    people.in_set(FillCrowd),
                )
                    .chain(),
            );
    }
}

#[derive(Resource)]
struct WildArt {
    pieces: Handle<StandardMaterial>,
    ground: Handle<StandardMaterial>,
    fire: Handle<StandardMaterial>,
    sick_fire: Handle<StandardMaterial>,
    flame: Handle<Mesh>,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |hex: u32| {
        let base_color = crate::field_art::colour(hex);
        materials.add(StandardMaterial {
            base_color,
            unlit: true,
            ..default()
        })
    };
    let (fire, sick_fire) = (glow(0xff8a1e), glow(0x7dff4a));
    commands.insert_resource(WildArt {
        pieces: materials.add(StandardMaterial {
            perceptual_roughness: 0.95,
            double_sided: true,
            cull_mode: None,
            ..default()
        }),
        ground: materials.add(StandardMaterial {
            perceptual_roughness: 1.0,
            reflectance: 0.2,
            alpha_mode: AlphaMode::Blend,
            depth_bias: 12.0,
            ..default()
        }),
        fire,
        sick_fire,
        flame: meshes.add(
            Geo::cone(0.45, 1.3, 6, 0xffffff)
                .moved(Vec3::Y * 0.65)
                .mesh(),
        ),
    });
}

/// What a model was built for: its kind, where it lies, the state of a manor, and the height of
/// the ground at its centre.
#[derive(Clone, Copy, PartialEq)]
struct Site {
    kind: u8,
    at: Vec2,
    status: u8,
    origin: Vec2,
    height: f32,
}

struct Shown {
    site: Site,
    root: Entity,
    layers: Vec<(Entity, Layer)>,
    flags: Vec<(Entity, f32)>,
    flames: Vec<(Entity, wild_art::Flame)>,
    fire: Option<Vec2>,
    lookout: Option<Vec2>,
    seed: f64,
    fate: Fate,
    smoke: f32,
    /// Its walls, tents and trunks as somebody on foot meets them.
    cuts: Vec<(Layer, Cuts)>,
}

#[derive(Resource, Default)]
pub(crate) struct WildView {
    places: Vec<Shown>,
    read: Option<(u64, u64, Vec2)>,
    /// The camp a raid sets out from: black smoke stands over it.
    alarm: Option<Vec2>,
}

/// Puts up the places that have been found, changes those whose fate has, and takes down the
/// ones no longer listed.
#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Res<WildArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    (mut view, mut standing): (ResMut<WildView>, ResMut<Standing>),
    mut visibility: Query<&mut Visibility>,
) {
    let ground = scene.ground();
    let origin = ground.origin();
    let Some(session) = session.filter(|session| session.is_village()) else {
        for place in std::mem::take(&mut view.places) {
            commands.entity(place.root).despawn();
        }
        view.read = None;
        return;
    };
    let world = session.world();
    let now = (session.revision(), world.tick() / LOOK_EVERY, origin);
    if view.read == Some(now) {
        return;
    }
    view.read = Some(now);
    view.alarm = match world.raid_source()[..] {
        [x, z] => Some(Vec2::new(x, z)),
        _ => None,
    };
    let mut wanted = HashMap::new();
    for row in world.neutrals_flat().chunks_exact(4) {
        let (kind, at) = (row[0] as u8, Vec2::new(row[1], row[2]));
        let Some(height) = ground.height(at - origin).filter(|_| kind < 7) else {
            continue;
        };
        let site = Site {
            kind,
            at,
            status: if kind == 6 { row[3] as u8 } else { 0 },
            origin,
            height,
        };
        let sacked = kind == 0 && Place::known(world, at).is_some_and(|place| place.c > 0);
        let fate = Fate {
            kind,
            done: row[3] > 0.0,
            sacked,
        };
        wanted.insert((kind, at.x.to_bits(), at.y.to_bits()), (site, fate));
    }
    let mut changed = false;
    view.places.retain(|place| {
        let key = (place.site.kind, place.site.at.x.to_bits(), place.site.at.y.to_bits());
        let keep = wanted.get(&key).is_some_and(|(site, _)| *site == place.site);
        if !keep {
            commands.entity(place.root).despawn();
            changed = true;
        }
        keep
    });
    for place in &mut view.places {
        let key = (place.site.kind, place.site.at.x.to_bits(), place.site.at.y.to_bits());
        let Some((_, fate)) = wanted.remove(&key) else {
            continue;
        };
        if fate == place.fate {
            continue;
        }
        place.fate = fate;
        changed = true;
        let mut show = |entity: Entity, on: bool| {
            if let Ok(mut shown) = visibility.get_mut(entity) {
                shown.set_if_neq(seen(on));
            }
        };
        for (entity, layer) in &place.layers {
            show(*entity, layer.shown(fate));
        }
        for (entity, _) in &place.flags {
            show(*entity, Flag::shown(fate));
        }
        for (entity, flame) in &place.flames {
            show(*entity, flame.shown(fate));
        }
    }
    for (_, (site, fate)) in wanted {
        let place = put_up(&mut commands, &mut meshes, &art, &scene, site, fate);
        view.places.push(place);
        changed = true;
    }
    if changed {
        let mut solid = Barriers::default();
        for place in &view.places {
            let there = place.cuts.iter().filter(|(layer, _)| layer.shown(place.fate));
            there.for_each(|(_, cuts)| cuts.put(&mut solid, place.site.at - origin));
        }
        standing.wild = solid;
        standing.changes += 1;
    }
}

fn seen(on: bool) -> Visibility {
    if on {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

fn put_up(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    art: &WildArt,
    scene: &WorldScene,
    site: Site,
    fate: Fate,
) -> Shown {
    let local = site.at - site.origin;
    let land = |beside: Vec2| {
        scene
            .ground()
            .height(local + beside)
            .map_or(0.0, |height| height - site.height)
    };
    let model = wild_art::build(site.kind, site.at, site.status, &land);
    let cuts = model.layers.iter().map(|(layer, piece)| {
        let (positions, _, _, indices) = piece.raw();
        let mut cuts = Cuts::default();
        cuts.add_faces(positions, indices, &land);
        cuts.fill();
        (*layer, cuts)
    });
    let cuts = cuts.collect();
    let root = commands
        .spawn((
            Transform::from_xyz(local.x, site.height, local.y),
            Visibility::Inherited,
        ))
        .id();
    commands.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(model.ground)),
        MeshMaterial3d(art.ground.clone()),
        NotShadowCaster,
        Transform::default(),
    ));
    let layers = model
        .layers
        .into_iter()
        .map(|(layer, piece)| {
            let entity = commands
                .spawn((
                    ChildOf(root),
                    Mesh3d(meshes.add(piece.mesh())),
                    MeshMaterial3d(art.pieces.clone()),
                    Transform::default(),
                    seen(layer.shown(fate)),
                ))
                .id();
            (entity, layer)
        })
        .collect();
    let flags = model
        .flags
        .into_iter()
        .map(|flag| {
            let (long, high) = (2.2, 0.7);
            let at = |x: f32, y: f32| Vec3::new(x, y, 0.0);
            let (a, b, c, d) = (at(0.0, -high), at(long, -high), at(long, high), at(0.0, high));
            let cloth = Geo::triangles(&[[a, b, c], [a, c, d]], flag.hex);
            let entity = commands
                .spawn((
                    ChildOf(root),
                    Mesh3d(meshes.add(cloth.mesh())),
                    MeshMaterial3d(art.pieces.clone()),
                    NotShadowCaster,
                    Transform::from_translation(flag.at)
                        .with_rotation(Quat::from_rotation_y(flag.yaw)),
                    seen(Flag::shown(fate)),
                ))
                .id();
            (entity, flag.yaw)
        })
        .collect();
    let fire = if model.sick { &art.sick_fire } else { &art.fire };
    let flames = model
        .flames
        .into_iter()
        .map(|flame| {
            let entity = commands
                .spawn((
                    ChildOf(root),
                    Mesh3d(art.flame.clone()),
                    MeshMaterial3d(fire.clone()),
                    NotShadowCaster,
                    Transform::from_translation(flame.at).with_scale(Vec3::splat(flame.size)),
                    seen(flame.shown(fate)),
                ))
                .id();
            (entity, flame)
        })
        .collect();
    Shown {
        site,
        root,
        layers,
        flags,
        flames,
        fire: model.fire,
        lookout: model.lookout,
        seed: model.seed,
        fate,
        smoke: 0.0,
        cuts,
    }
}

/// Fires flicker, banners stir, and smoke rises from what burns.
fn stir(
    clock: Res<SimClock>,
    orbit: Option<Single<&Orbit>>,
    mut effects: ResMut<Effects>,
    mut view: ResMut<WildView>,
    mut transforms: Query<&mut Transform, Without<Orbit>>,
) {
    let (t, dt) = (clock.elapsed_secs(), clock.delta_secs().min(0.1));
    if dt <= 0.0 {
        return;
    }
    let centre = orbit.map_or(Vec2::ZERO, |orbit| orbit.centre().xz());
    let alarm = view.alarm;
    for place in &mut view.places {
        let local = place.site.at - place.site.origin;
        if local.distance(centre) > SMOKE_REACH {
            continue;
        }
        let seed = (place.seed % 1000.0) as f32;
        let base = Vec3::new(local.x, place.site.height, local.y);
        place.smoke -= dt;
        let puff = place.smoke <= 0.0;
        if puff {
            place.smoke = SMOKE_EVERY;
        }
        for (entity, flame) in &place.flames {
            if !flame.shown(place.fate) {
                continue;
            }
            let k = 0.85 + 0.15 * (t * 9.0 + seed).sin() + 0.1 * (t * 23.0 + seed * 2.0).sin();
            if let Ok(mut transform) = transforms.get_mut(*entity) {
                transform.scale = Vec3::new(k, 0.8 + 0.4 * k, k) * flame.size;
            }
            if puff {
                effects.hearth_smoke(base + flame.at + Vec3::Y);
            }
        }
        if Flag::shown(place.fate) {
            for (entity, yaw) in &place.flags {
                if let Ok(mut transform) = transforms.get_mut(*entity) {
                    transform.rotation =
                        Quat::from_rotation_y(yaw + 0.3 * (t * 1.7 + seed).sin());
                }
            }
        }
        if alarm.is_some_and(|at| at.distance(place.site.at) < 1.0) {
            effects.beacon_smoke(base + Vec3::Y * 2.0, dt);
        }
    }
}

/// A person at a place: where beside its centre, which way they look and what they do.
struct Post {
    at: Vec2,
    up: f32,
    draw: Draw,
}

/// The people of a held place `t` seconds in (camps.ts `draw`): outlaws round the fire, on the
/// lookout and on patrol; monks in the cloister; your garrison at a shaft.
fn staff(place: &Shown, t: f32) -> Vec<Post> {
    let mut posts = Vec::new();
    let seed = (place.seed % 1000.0) as f32;
    let skin = |step: usize| SKINS[(place.seed.rem_euclid(5.0) as usize + step) % 5];
    let mut post = |at: Vec2, up: f32, draw: Draw| {
        posts.push(Post { at, up, draw });
    };
    let person = |look: Look, yaw: f32, pose: Pose, phase: f32| Draw {
        yaw,
        pose,
        phase,
        look,
        scale: 1.0,
        ..default()
    };
    let hearth = place.fire.unwrap_or_default();
    match (place.site.kind, place.fate) {
        (2..=4, Fate { done: false, .. }) => {
            let camp = place.site.kind == 2;
            let outlaw = |i: usize| Look { skin: skin(i), tool: 0, shield: None, ..wardrobe::outlaw(0, wardrobe::someone(seed + i as f32)) };
            let count = if camp { 4 } else { 3 };
            for i in 0..count {
                let turn = i as f32;
                let a = turn / count as f32 * std::f32::consts::TAU
                    + wild_art::rand(place.seed + i as f64) * 0.5;
                // Now and then one gets up to swing at the air.
                let up = (t * 0.3 + turn * 2.1 + seed).sin() > 0.85;
                let look = Look {
                    tool: if i % 2 == 1 { tool::CLUB } else { tool::SWORD },
                    ..outlaw(i)
                };
                let pose = if up { Pose::Fight } else { Pose::Sit };
                let mut draw = person(look, (-a.cos()).atan2(-a.sin()), pose, t + turn);
                draw.swing = up.then(|| ((t * 3.0 + turn).sin() + 1.0) * 0.3);
                post(hearth + Vec2::from_angle(a) * 1.9, 0.0, draw);
            }
            let round = t * 0.18 + seed;
            let walker = Look { tool: tool::SPEAR, ..outlaw(8) };
            let yaw = (-round.sin()).atan2(round.cos());
            let reach = if camp { 7.5 } else { 6.5 };
            let mut draw = person(walker, yaw, Pose::Walk, t * 6.0);
            draw.speed = 1.3;
            post(Vec2::from_angle(round) * reach, 0.0, draw);
            if let Some(tower) = place.lookout {
                let look = Look { hat: Some(hat::HOOD), tool: tool::BOW, ..outlaw(6) };
                let yaw = tower.x.atan2(tower.y) + (t * 0.4).sin() * 0.8;
                post(tower, 4.9, person(look, yaw, Pose::Idle, t));
            }
        }
        (0, Fate { sacked: false, .. }) => {
            // One monk walks the garth, another works at the graves.
            let gap = wild_art::rand(place.seed + 9.0) * 6.283;
            let turned = |u: f32, v: f32| Vec2::from_angle(gap).rotate(Vec2::new(u, v));
            let monk = Look {
                body: 0x4a3a2a,
                legs: 0x4a3a2a,
                skin: SKINS[3],
                hat: Some(hat::HOOD),
                cap: 0x41332a,
                dress: true,
                wear: Wear::Habit,
                who: 52,
                ..default()
            };
            let round = t * 0.15 + seed;
            let at = turned(round.cos() * 2.2, 6.0 + round.sin() * 1.6);
            let step = turned(-round.sin() * 2.2, round.cos() * 1.6);
            let mut draw = person(monk, step.x.atan2(step.y), Pose::Walk, t * 4.0);
            draw.speed = 0.6;
            post(at, 0.0, draw);
            let digger = Look { skin: SKINS[1], tool: tool::HOE, hat: None, who: 90, ..monk };
            let yaw = wild_art::rand(place.seed) * 6.283;
            post(turned(-6.5, -3.8), 0.0, person(digger, yaw, Pose::Work, t));
        }
        (5, Fate { done: true, .. }) => {
            // One by the fire, a sentry before the mouth.
            let guard = Look { shield: None, ..wardrobe::soldier(0, 0x2f5fa8, 0, 33) };
            post(hearth + Vec2::X * 1.6, 0.0, person(guard, -FRAC_PI_2, Pose::Sit, t));
            let beat = t * 0.25 + seed;
            let yaw = if beat.cos() > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
            let sentry = Look { skin: SKINS[0], who: 60, ..guard };
            let mut draw = person(sentry, yaw, Pose::Walk, t * 5.0);
            draw.speed = 1.0;
            post(Vec2::new(beat.sin() * 2.5, 1.5), 0.0, draw);
        }
        _ => {}
    }
    posts
}

fn people(
    clock: Res<SimClock>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    orbit: Option<Single<&Orbit>>,
    view: Res<WildView>,
    mut crowd: ResMut<Crowd>,
) {
    let Some(session) = session else {
        return;
    };
    // While the fight for a lair is on its band is drawn by the battle.
    let fighting = session.world().battle_active();
    let ground = scene.ground();
    // As far as soldiers are drawn (`crowdView` of main.ts).
    let (centre, near) = orbit.map_or((Vec2::ZERO, f32::MAX), |orbit| {
        let near = (orbit.distance() * 1.7 + 50.0).max(90.0);
        (orbit.centre().xz(), near)
    });
    for place in &view.places {
        let local = place.site.at - place.site.origin;
        if local.distance(centre) > near + 15.0 || (fighting && matches!(place.site.kind, 3 | 4)) {
            continue;
        }
        for Post { at, up, mut draw } in staff(place, clock.elapsed_secs()) {
            let spot = local + at;
            let y = ground.height(spot).unwrap_or(place.site.height) + up;
            draw.at = Vec3::new(spot.x, y, spot.y);
            crowd.people.push(draw);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(kind: u8, done: bool) -> Place {
        Place {
            kind,
            at: Vec2::ZERO,
            done,
            need: 0.0,
            gold: 0,
            iron: 0,
            h: 0.6,
            index: 0,
            a: 0,
            b: 0,
            c: 0,
            road: false,
            pile: 0,
            cart: 0,
            cart_days: 0,
        }
    }

    #[test]
    fn a_place_says_what_has_become_of_it() {
        let camp = Place { a: 1, ..place(2, false) };
        assert_eq!(
            camp.tip(0),
            "Bandit camp · strong, back for the second time · Still held · click for details"
        );
        assert!(camp.tip(2).ends_with("right-click to send the selected armies in"));
        let shaft = Place { a: 5, ..place(5, true) };
        assert_eq!(shaft.status(), "Yours: 5 soldiers hold it");
        assert!(!shaft.tip(2).contains("right-click"));
        let abbey = Place { c: 4, ..place(0, true) };
        assert_eq!(abbey.status(), "Sacked by outlaws (4 days)");
    }

    #[test]
    fn places_are_found_by_the_ground_they_stand_on() {
        let world = World::new(1337, 0, 0);
        for row in world.neutrals_flat().chunks_exact(4) {
            let centre = Vec2::new(row[1], row[2]);
            let found = place_at(&world, centre + Vec2::X * 2.0);
            assert_eq!(found.map(|place| place.at), Some(centre));
        }
        assert!(place_at(&world, Vec2::splat(1.0e6)).is_none());
    }
}
