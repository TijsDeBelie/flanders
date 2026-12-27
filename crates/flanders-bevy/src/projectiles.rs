use avian3d::prelude::Collider;
use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    audio::Sfx,
    graphics::Quality,
    physics_motion::{Debris, dynamic},
    scene::{Graphics, WorldScene},
    session::Session,
};

/// How near the view must be to hear a lord's slam or horn, or a wall come down.
const HEARD: f32 = 200.0;
pub(crate) const CAPACITY: usize = 1408;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .init_resource::<Volley>()
            .add_systems(Update, (launch.after(crate::figure::FillCrowd), loose, animate).chain());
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
        arrows: meshes.add(Cuboid::new(0.08, 0.08, 1.3)),
        bolts: meshes.add(Cuboid::new(0.12, 0.12, 0.65)),
        flakes: meshes.add(Cuboid::new(0.20, 0.13, 0.16)),
        stones: meshes.add(stone_ball()),
        timber,
        iron,
        stone,
        flame,
    });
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

fn launch(
    mut commands: Commands,
    session: Option<NonSendMut<Session>>,
    art: Option<Res<Artwork>>,
    scene: Res<WorldScene>,
    inflight: Query<&Flight>,
    mut effects: ResMut<crate::effects::Effects>,
    (high, ticks): (Res<crate::fight::High>, Res<Time<Fixed>>),
    (mut sound, orbit): (Option<ResMut<crate::audio::Sound>>, Option<Single<&crate::camera::Orbit>>),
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
        commands.spawn((
            Flight {
                a,
                b,
                arc: distance * arc,
                embedded,
                age: -crate::fight::loosed_after(s, tick),
                duration: (distance / speed).max(minimum),
                stone,
                fire,
                bolt,
                trail: 0.0,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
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
            if flight.stone && physics {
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
        if (flight.stone || flight.fire) && flight.age >= flight.trail {
            flight.trail = flight.age + 1.0 / 30.0;
            effects.trail(transform.translation, flight.fire);
        }
        if flight.stone {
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
