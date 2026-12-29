use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::Collider;
use bevy::{
    light::NotShadowCaster,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};

use crate::{
    audio::Sfx,
    graphics::Quality,
    physics_motion::{Debris, dynamic},
    scene::{Graphics, WorldScene},
    session::Session,
    wildlife::THROWN,
};

/// How near the view must be to hear a lord's slam or horn, or a wall come down.
const HEARD: f32 = 200.0;
pub(crate) const CAPACITY: usize = 1408;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .init_resource::<Volley>()
            .add_systems(Update, lay_ready.run_if(resource_exists::<Slaughter>))
            .add_systems(
                Update,
                (
                    launch.after(crate::figure::FillCrowd),
                    loose,
                    stage.run_if(resource_exists::<Staged>),
                    animate,
                    thicken,
                )
                    .chain(),
            );
    }
}

#[derive(Resource)]
struct Artwork {
    arrows: Handle<Mesh>,
    bolts: Handle<Mesh>,
    stones: Handle<Mesh>,
    flakes: Handle<Mesh>,
    timber: Handle<StandardMaterial>,
    iron: Handle<StandardMaterial>,
    stone: Handle<StandardMaterial>,
    flame: Handle<StandardMaterial>,
}

/// Dead animals, which catapults throw in place of stones when the player wants that.
#[derive(Resource)]
pub(crate) struct Carcasses {
    /// By `THROWN`, with their own eyes and with googly ones.
    meshes: [[Handle<Mesh>; 4]; 2],
    halves: [Vec3; 4],
    pub hide: Handle<StandardMaterial>,
    /// What lies ready at each catapult, on the map.
    ready: Vec<(Vec2, usize)>,
}

impl Carcasses {
    pub(crate) fn mesh(&self, animal: usize, googly: bool) -> Handle<Mesh> {
        self.meshes[usize::from(googly)][animal].clone()
    }

    /// On its side in the cup of a catapult.
    pub(crate) fn in_cup(&self, animal: usize) -> Transform {
        Transform::from_xyz(0.0, self.halves[animal].x - 0.2, 0.0)
            .with_rotation(Quat::from_rotation_y(0.4) * Quat::from_rotation_z(FRAC_PI_2))
    }

    fn at(&mut self, place: Vec2) -> &mut (Vec2, usize) {
        let near = |ready: &(Vec2, usize)| ready.0.distance_squared(place);
        let found = (0..self.ready.len()).min_by(|&a, &b| near(&self.ready[a]).total_cmp(&near(&self.ready[b])));
        let i = match found.filter(|&i| near(&self.ready[i]) < 9.0) {
            Some(i) => i,
            None => {
                if self.ready.len() >= 64 {
                    self.ready.remove(0);
                }
                let first = (place.x * 0.7 + place.y * 1.3).abs() as usize % THROWN.len();
                self.ready.push((place, first));
                self.ready.len() - 1
            }
        };
        self.ready[i].0 = place;
        &mut self.ready[i]
    }

    /// What the catapult that stands here throws next.
    pub(crate) fn next(&mut self, place: Vec2) -> usize {
        self.at(place).1
    }

    /// Throws that, and lays another one ready.
    fn throw(&mut self, place: Vec2) -> usize {
        let ready = self.at(place);
        let animal = ready.1;
        ready.1 = (animal + 1) % THROWN.len();
        animal
    }
}

/// A dead animal's body, with its legs as one narrow edge under it: it cannot come to rest on its feet.
fn limp(half: Vec3) -> Collider {
    let (along, round) = (Quat::from_rotation_x(FRAC_PI_2), half.x * 0.85);
    let body = Collider::capsule(round, (half.z * 1.5 - round * 2.0).max(0.05));
    let legs = Collider::capsule(0.04, half.z);
    Collider::compound(vec![
        (Vec3::Y * half.y * 0.25, along, body),
        (Vec3::Y * (0.06 - half.y), along, legs),
    ])
}

/// For pictures: dead animals fly in before the camera all the time.
#[derive(Resource)]
pub(crate) struct Staged;

#[derive(Component)]
struct Stuck;

#[derive(Component)]
struct Flight {
    a: Vec3,
    b: Vec3,
    arc: f32,
    embedded: bool,
    age: f32,
    duration: f32,
    stone: bool,
    /// The dead animal it is in place of a stone.
    animal: Option<usize>,
    fire: bool,
    /// A crossbow bolt: sparks where it strikes.
    bolt: bool,
    /// When the next puff of its trail is due.
    trail: f32,
}

fn prepare(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if session.is_none() {
        return;
    }
    let mut surface = |color| {
        materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: 0.94,
            ..default()
        })
    };
    let timber = surface(Color::srgb_u8(74, 58, 42));
    let iron = surface(Color::srgb_u8(64, 64, 61));
    let stone = surface(Color::srgb_u8(138, 135, 130));
    let flame = materials.add(StandardMaterial {
        base_color: Color::srgb_u8(210, 89, 15),
        emissive: LinearRgba::new(1.0, 0.18, 0.02, 1.0),
        ..default()
    });
    commands.insert_resource(Artwork {
        arrows: meshes.add(shaft(1.0, 0.11)),
        bolts: meshes.add(shaft(0.65, 0.09)),
        flakes: meshes.add(Cuboid::new(0.20, 0.13, 0.16)),
        stones: meshes.add(stone_ball()),
        timber,
        iron,
        stone,
        flame,
    });
    let shapes = AsyncComputeTaskPool::get().spawn(async {
        [false, true].map(|googly| {
            THROWN.map(|species| {
                let (shape, half) = crate::wildlife::carcass(species, googly);
                (shape.mesh(), half)
            })
        })
    });
    let hide = materials.add(StandardMaterial { perceptual_roughness: 0.92, ..default() });
    commands.insert_resource(Slaughter(shapes, hide));
}

/// The dead animals that are being made in the background.
#[derive(Resource)]
struct Slaughter(Task<[[(Mesh, Vec3); 4]; 2]>, Handle<StandardMaterial>);

fn lay_ready(mut commands: Commands, mut slaughter: ResMut<Slaughter>, mut meshes: ResMut<Assets<Mesh>>) {
    if let Some(dead) = block_on(poll_once(&mut slaughter.0)) {
        let halves = [0, 1, 2, 3].map(|i| dead[0][i].1);
        commands.insert_resource(Carcasses {
            meshes: dead.map(|all| all.map(|(mesh, _)| meshes.add(mesh))),
            halves,
            hide: slaughter.1.clone(),
            ready: Vec::new(),
        });
        commands.remove_resource::<Slaughter>();
    }
}

/// How large the stone of a catapult is.
const STONE: f32 = 0.25;

/// A ball hewn out of rock: round, but with the flat marks of the chisel.
fn stone_ball() -> Mesh {
    let mut mesh = Sphere::new(STONE).mesh().ico(2).expect("stone mesh");
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for at in positions {
            let p = Vec3::from(*at);
            let dent = (p.x * 24.0 + 1.0).sin() * (p.y * 29.0).sin() + (p.z * 27.0 + p.x * 11.0).sin() * 0.7;
            *at = (p * (0.97 + 0.045 * dent)).to_array();
        }
    }
    mesh.duplicate_vertices();
    mesh.compute_flat_normals();
    mesh
}

/// How thick a shaft is, and how much thicker it is drawn far away, where it would be too thin to see.
const SHAFT: f32 = 0.028;
const FAR_OFF: f32 = 3.0;

/// An arrow or a bolt that points along +z: a thin shaft with an iron head and pale feathers. (The colours make those of the
/// material lighter.)
fn shaft(long: f32, wide: f32) -> Mesh {
    let part = |x: f32, y: f32, z: f32, at: f32, light: f32| {
        let mesh = Mesh::from(Cuboid::new(x, y, z)).translated_by(Vec3::Z * at);
        let corners = mesh.count_vertices();
        mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[light, light, light, 1.0]; corners])
    };
    let feathers = 0.15 - long * 0.5;
    let mut mesh = part(SHAFT, SHAFT, long, 0.0, 1.5);
    for other in [
        part(SHAFT * 1.7, SHAFT * 1.7, 0.07, long * 0.5, 2.5),
        part(wide, 0.006, 0.17, feathers, 9.0),
        part(0.006, wide, 0.17, feathers, 9.0),
    ] {
        mesh.merge(&other).expect("all parts are made alike");
    }
    mesh
}

/// How much thicker than it is a shaft is drawn from this far.
fn thicker(far: f32) -> f32 {
    (far / 22.0).clamp(1.0, FAR_OFF)
}

type Shaft = Or<(With<Stuck>, With<Flight>)>;

fn thicken(
    eye: Option<Single<&GlobalTransform, With<crate::camera::Orbit>>>,
    art: Option<Res<Artwork>>,
    mut shafts: Query<(&Mesh3d, &mut Transform), Shaft>,
) {
    let (Some(eye), Some(art)) = (eye, art) else { return };
    for (mesh, mut transform) in &mut shafts {
        if mesh.0 != art.arrows && mesh.0 != art.bolts {
            continue;
        }
        let thick = thicker(eye.translation().distance(transform.translation));
        if (transform.scale.x - thick).abs() > 0.02 {
            transform.scale = Vec3::new(thick, thick, 1.0);
        }
    }
}

/// Arrows shot outside a battle (a hunter at game), from and to in scene coordinates.
#[derive(Resource, Default)]
pub(crate) struct Volley(pub Vec<(Vec3, Vec3)>);

fn loose(mut commands: Commands, art: Option<Res<Artwork>>, mut volley: ResMut<Volley>) {
    let Some(art) = art else {
        volley.0.clear();
        return;
    };
    for (a, b) in volley.0.drain(..) {
        let distance = a.distance(b);
        commands.spawn((
            Flight {
                a,
                b,
                arc: distance * 0.08,
                embedded: false,
                age: 0.0,
                duration: (distance / 30.0).max(0.3),
                stone: false,
                animal: None,
                fire: false,
                bolt: false,
                trail: 0.0,
            },
            Mesh3d(art.arrows.clone()),
            MeshMaterial3d(art.timber.clone()),
            Transform::from_translation(a),
            NotShadowCaster,
        ));
    }
}

fn stage(
    mut commands: Commands,
    mut prefs: ResMut<crate::settings::Prefs>,
    carcasses: Option<Res<Carcasses>>,
    (scene, orbit): (Res<WorldScene>, Option<Single<&crate::camera::Orbit>>),
    time: Res<crate::simclock::SimClock>,
    (mut wait, mut thrown): (Local<f32>, Local<usize>),
) {
    prefs.carcasses = true;
    let (Some(carcasses), Some(orbit)) = (carcasses, orbit) else { return };
    *wait -= time.delta_secs();
    if *wait > 0.0 {
        return;
    }
    *wait = 0.35;
    let animal = *thrown % THROWN.len();
    let to = orbit.centre().xz() + Vec2::new((*thrown % 7) as f32 * 1.6 - 5.0, (*thrown % 5) as f32 - 2.0);
    let Some(ground) = scene.ground().height_afar(to) else { return };
    let b = Vec3::new(to.x, ground + 0.4, to.y);
    *thrown += 1;
    let flight = Flight {
        a: b + Vec3::new(-22.0, 2.0, -6.0),
        b,
        arc: 7.0,
        embedded: false,
        age: 0.0,
        duration: 1.6,
        stone: true,
        animal: Some(animal),
        fire: false,
        bolt: false,
        trail: 0.0,
    };
    let (mesh, hide) = (Mesh3d(carcasses.mesh(animal, false)), MeshMaterial3d(carcasses.hide.clone()));
    commands.spawn((flight, mesh, hide, Transform::from_translation(b), Visibility::Hidden));
}

fn launch(
    mut commands: Commands,
    session: Option<NonSendMut<Session>>,
    art: Option<Res<Artwork>>,
    scene: Res<WorldScene>,
    inflight: Query<&Flight>,
    mut effects: ResMut<crate::effects::Effects>,
    (high, ticks): (Res<crate::fight::High>, Res<Time<Fixed>>),
    (mut sound, orbit): (Option<ResMut<crate::audio::Sound>>, Option<Single<&crate::camera::Orbit>>),
    (prefs, jests, mut carcasses): (Res<crate::settings::Prefs>, Res<crate::jests::Jests>, Option<ResMut<Carcasses>>),
) {
    let (Some(mut session), Some(art)) = (session, art) else {
        return;
    };
    let tick = ticks.timestep().as_secs_f32();
    let shots = session.take_projectiles();
    if shots.is_empty() {
        return;
    }
    let open = CAPACITY.saturating_sub(inflight.iter().count());
    let ground = scene.ground();
    let origin = ground.origin();
    // A boss's slam (2), a warlord's horn (3), a wall or siege tower coming down (4).
    for s in shots.chunks_exact(7).filter(|s| matches!(s[0], 2.0..=4.0)) {
        let at = Vec2::new(s[1], s[2]) - origin;
        let Some(y) = ground.height_afar(at) else { continue };
        let at = Vec3::new(at.x, y, at.y);
        if let (Some(sound), Some(orbit)) = (&mut sound, &orbit)
            && orbit.centre().xz().distance(at.xz()) < HEARD
        {
            sound.play(if s[0] == 3.0 { Sfx::Warhorn } else { Sfx::Slam });
        }
        match s[0] as u8 {
            2 => effects.slam(at, 3.5),
            3 => effects.horn(at, 32.0),
            _ => effects.collapse(at, 5.0),
        }
    }
    let buildings: std::collections::BTreeSet<_> = session
        .world()
        .buildings_flat()
        .chunks_exact(10)
        .map(|building| (building[2].to_bits(), building[3].to_bits()))
        .collect();
    for s in shots
        .chunks_exact(7)
        .filter(|s| matches!(s[0], 0.0 | 1.0))
        .take(open)
    {
        let a = Vec2::new(s[1], s[2]) - origin;
        let b = Vec2::new(s[3], s[4]) - origin;
        let (Some(y0), Some(y1)) = (ground.height_afar(a), ground.height_afar(b)) else {
            continue;
        };
        let stone = s[0] == 1.0;
        let bolt = !stone && s[6] == 7.0;
        let fire = s[5] > 0.5 && !bolt && !stone;
        let (mesh, material, speed, arc, minimum) = if stone {
            (&art.stones, &art.stone, 15.0, 0.35, 0.35)
        } else if bolt {
            (&art.bolts, &art.iron, 50.0, 0.025, 0.2)
        } else {
            (
                &art.arrows,
                if fire { &art.flame } else { &art.timber },
                30.0,
                0.08,
                0.35,
            )
        };
        // (whoever stands on a wall or a tower shoots from there, and is hit there)
        let feet = |x: f32, z: f32, ground: f32| high.at(Vec2::new(x, z)).unwrap_or(ground);
        let (y0, y1) = (feet(s[1], s[2], y0), feet(s[3], s[4], y1));
        let a = Vec3::new(a.x, y0 + if stone { 2.4 } else { 1.5 }, a.y);
        let embedded = buildings.contains(&(s[3].to_bits(), s[4].to_bits()));
        let b = Vec3::new(b.x, y1 + if stone { 0.4 } else { 1.1 }, b.y);
        let distance = a.distance(b);
        let dead = carcasses.as_mut().filter(|_| stone && prefs.carcasses);
        let dead = dead.map(|dead| {
            let animal = dead.throw(Vec2::new(s[1], s[2]));
            (animal, dead.mesh(animal, prefs.googly_eyes || jests.googly()), dead.hide.clone())
        });
        let animal = dead.as_ref().map(|dead| dead.0);
        let (mesh, material) = dead.map_or_else(|| (mesh.clone(), material.clone()), |(_, mesh, hide)| (mesh, hide));
        commands.spawn((
            Flight {
                a,
                b,
                arc: distance * arc,
                embedded,
                age: -crate::fight::loosed_after(s, tick),
                duration: (distance / speed).max(minimum),
                stone,
                animal,
                fire,
                bolt,
                trail: 0.0,
            },
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(a),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
}

fn animate(
    mut commands: Commands,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    art: Option<Res<Artwork>>,
    stuck: Query<(), With<Stuck>>,
    (prefs, carcasses): (Res<crate::settings::Prefs>, Option<Res<Carcasses>>),
    time: Res<crate::simclock::SimClock>,
    mut effects: ResMut<crate::effects::Effects>,
    mut flights: Query<(Entity, &mut Flight, &mut Transform, &mut Visibility)>,
) {
    let physics = options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics)
        != Quality::Low;
    let mut arrows = stuck.iter().count();
    let now = time.elapsed_secs();
    for (entity, mut flight, mut transform, mut shown) in &mut flights {
        flight.age += time.delta_secs();
        if flight.age < 0.0 {
            continue; // still on the string
        }
        shown.set_if_neq(Visibility::Inherited);
        let fraction = flight.age / flight.duration;
        if fraction >= 1.0 {
            // A stone lands in a burst of dust; a fire arrow in a lick of flame.
            if flight.stone {
                effects.burst(flight.b - Vec3::Y * 0.4, true);
            } else if flight.fire {
                effects.trail(flight.b, true);
            } else if flight.bolt {
                effects.bolt_hit(flight.b, flight.a);
            }
            let approach = flight.b - flight.a;
            let roll = Vec3::new(approach.x, 0.0, approach.z).normalize_or_zero();
            if let Some((animal, half)) =
                flight.animal.and_then(|animal| Some((animal, carcasses.as_ref()?.halves[animal])))
            {
                if prefs.gore {
                    effects.hit(flight.b, true);
                }
                // (it falls down before the wall it hits, not inside it)
                let at = flight.b - roll * if flight.embedded { 1.9 + half.z } else { 0.0 };
                let back = if flight.embedded { -0.4 } else { 1.0 };
                let mut dead = commands.entity(entity);
                dead.remove::<(Flight, NotShadowCaster)>();
                if physics {
                    dead.insert((
                        Transform::from_translation(at + Vec3::Y * half.x).with_rotation(transform.rotation),
                        Debris::new(now, 3.5, 20.0),
                        dynamic(
                            limp(half),
                            roll * 3.2 * back + Vec3::Y * 1.4,
                            Vec3::Y.cross(roll) * 3.5 * back + roll * (animal as f32 - 1.5),
                            0.12,
                        ),
                    ));
                } else {
                    let turn = Quat::from_rotation_y(flight.b.x * 3.0 + flight.b.z * 5.0);
                    dead.insert((
                        Transform::from_translation(at + Vec3::Y * (half.x * 0.9 - 0.4))
                            .with_rotation(turn * Quat::from_rotation_z(FRAC_PI_2)),
                        Debris::new(now, 0.0, 14.0),
                    ));
                }
            } else if flight.stone && physics {
                let mut stone = commands.entity(entity);
                stone.remove::<Flight>().insert((
                    Transform::from_translation(flight.b),
                    Debris::new(now, 3.5, 14.0),
                    dynamic(
                        Collider::sphere(STONE),
                        roll * 4.0 + Vec3::Y * 2.4,
                        Vec3::Y.cross(roll) * 7.0,
                        0.36,
                    ),
                ));
                if let Some(art) = art.as_ref().filter(|_| flight.embedded) {
                    for i in [-1.0, 0.0, 1.0] {
                        let spur = roll * -2.0 + Vec3::Y * 2.0 + roll.cross(Vec3::Y) * i * 1.5;
                        commands.spawn((
                            Mesh3d(art.flakes.clone()),
                            MeshMaterial3d(art.stone.clone()),
                            Transform::from_translation(flight.b + Vec3::Y * (0.25 + 0.1 * i)),
                            Debris::new(now, 2.1, 10.0),
                            dynamic(
                                Collider::cuboid(0.20, 0.13, 0.16),
                                spur,
                                Vec3::new(3.0, i, 2.0),
                                0.1,
                            ),
                        ));
                    }
                }
            } else if !flight.stone && arrows < 180 {
                let direction = (approach - Vec3::Y * (4.0 * flight.arc)).normalize_or_zero();
                let point = if flight.embedded {
                    flight.b - roll * 1.75
                } else {
                    flight.b - Vec3::Y
                };
                if direction != Vec3::ZERO {
                    *transform = Transform::from_translation(point - direction * 0.35)
                        .with_rotation(Quat::from_rotation_arc(Vec3::Z, direction));
                }
                commands
                    .entity(entity)
                    .remove::<Flight>()
                    .insert((Stuck, Debris::new(now, 0.0, 11.0)));
                arrows += 1;
            } else {
                commands.entity(entity).despawn();
            }
            continue;
        }
        let altitude = 4.0 * flight.arc * fraction * (1.0 - fraction);
        transform.translation = flight.a.lerp(flight.b, fraction) + Vec3::Y * altitude;
        if (flight.stone && flight.animal.is_none() || flight.fire) && flight.age >= flight.trail {
            flight.trail = flight.age + 1.0 / 30.0;
            effects.trail(transform.translation, flight.fire);
        }
        if let Some(animal) = flight.animal {
            // (head over heels, each in its own way)
            let way = (flight.b.x - flight.a.x).atan2(flight.b.z - flight.a.z);
            let lean = flight.age * (1.1 + 0.5 * animal as f32) + flight.b.x;
            transform.rotation = Quat::from_rotation_y(way + 0.5)
                * Quat::from_rotation_x(flight.age * 5.0)
                * Quat::from_rotation_z(lean);
        } else if flight.stone {
            transform.rotation = Quat::from_rotation_x(flight.age * 8.0);
        } else {
            let tangent =
                flight.b - flight.a + Vec3::Y * (4.0 * flight.arc * (1.0 - 2.0 * fraction));
            if let Some(direction) = tangent.try_normalize() {
                transform.rotation = Quat::from_rotation_arc(Vec3::Z, direction);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn carcasses() -> Carcasses {
        let halves = THROWN.map(|species| crate::wildlife::carcass(species, false).1);
        Carcasses { meshes: default(), halves, hide: default(), ready: Vec::new() }
    }

    #[test]
    fn an_arrow_is_slender_near_the_eye_and_still_to_be_seen_from_afar() {
        for (long, wide) in [(1.0, 0.11), (0.65, 0.09)] {
            let half = shaft(long, wide)
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|at| at.as_float3())
                .unwrap()
                .iter()
                .fold(Vec3::ZERO, |most, at| most.max(Vec3::from(*at).abs()));
            assert!(half.z >= long * 0.5 && half.z < long * 0.5 + 0.05 && half.x.max(half.y) <= wide * 0.5 + 1e-4, "{half}");
        }
        assert_eq!(thicker(3.0), 1.0);
        assert!(SHAFT * thicker(80.0) >= 0.08);
    }

    #[test]
    fn a_catapult_throws_the_animal_that_lay_ready_and_then_another() {
        let mut dead = carcasses();
        let (one, other) = (Vec2::new(10.0, 4.0), Vec2::new(60.0, -30.0));
        let mut seen = std::collections::BTreeSet::new();
        for step in 0..4 {
            // (it rolls on a little between two throws)
            let at = one + Vec2::X * step as f32;
            let (ready, beside) = (dead.next(at), dead.next(other));
            assert_eq!(dead.throw(at), ready);
            assert_ne!(dead.next(at), ready);
            assert_eq!(dead.next(other), beside);
            seen.insert(ready);
        }
        assert_eq!(seen.len(), THROWN.len());
        assert_eq!(dead.ready.len(), 2);
        for far in 0..200 {
            dead.next(Vec2::splat(far as f32 * 50.0));
        }
        assert!(dead.ready.len() <= 64);
    }

    #[test]
    fn no_dead_animal_comes_to_rest_on_its_feet() {
        use avian3d::prelude::{PhysicsPlugins, RigidBody};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::transform::TransformPlugin,
            bevy::asset::AssetPlugin::default(),
            PhysicsPlugins::new(PostUpdate),
        ))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)));
        app.finish();
        app.cleanup();
        let floor = Collider::heightfield(vec![vec![0.0; 3]; 3], Vec3::new(80.0, 1.0, 80.0));
        app.world_mut().spawn((floor, RigidBody::Static, Transform::IDENTITY));
        let dead = carcasses();
        let bodies: Vec<(Entity, Vec3)> = (0..24)
            .map(|i| {
                let half = dead.halves[i % 4];
                let turn = Quat::from_rotation_z(i as f32 * 0.27);
                let at = Transform::from_xyz((i % 6) as f32 * 5.0 - 13.0, half.y + 0.4, (i / 6) as f32 * 5.0 - 8.0);
                let falls = dynamic(limp(half), Vec3::X * 2.0, Vec3::new(0.4, 0.0, -1.0), 0.12);
                (app.world_mut().spawn((at.with_rotation(turn), falls)).id(), half)
            })
            .collect();
        for _ in 0..210 {
            app.update();
        }
        for (i, (body, half)) in bodies.into_iter().enumerate() {
            let at = app.world().get::<Transform>(body).unwrap();
            let up = (at.rotation * Vec3::Y).y;
            assert!(up < 0.8, "animal {i} stands: {up}");
            assert!(at.translation.y > 0.0 && at.translation.y < half.y + 0.1, "animal {i} at {}", at.translation.y);
        }
    }

    #[test]
    fn thrown_animals_are_whole_and_turn_about_their_middle() {
        for googly in [false, true] {
            for species in THROWN {
                let (shape, half) = crate::wildlife::carcass(species, googly);
                let (low, high) = shape.bounds();
                assert!((low + high).length() < 0.01, "{species}: {low} {high}");
                assert!(half.max_element() < 0.95 && half.min_element() > 0.05, "{species}: {half}");
            }
        }
    }
}
