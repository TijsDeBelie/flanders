use bevy::{light::NotShadowCaster, prelude::*};

use crate::{scene::WorldScene, session::Session};

pub(crate) const CAPACITY: usize = 1408;

pub struct ProjectilePlugin;

impl Plugin for ProjectilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, prepare)
            .init_resource::<Volley>()
            .add_systems(Update, (launch, loose, animate).chain());
    }
}

#[derive(Resource)]
struct Artwork {
    arrows: Handle<Mesh>,
    bolts: Handle<Mesh>,
    stones: Handle<Mesh>,
    timber: Handle<StandardMaterial>,
    iron: Handle<StandardMaterial>,
    stone: Handle<StandardMaterial>,
    flame: Handle<StandardMaterial>,
}

#[derive(Component)]
struct Flight {
    a: Vec3,
    b: Vec3,
    arc: f32,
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
        stones: meshes.add(Sphere::new(0.32).mesh().ico(0).expect("stone mesh")),
        timber,
        iron,
        stone,
        flame,
    });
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
) {
    let (Some(mut session), Some(art)) = (session, art) else {
        return;
    };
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
        let Some(y) = ground.height(at) else { continue };
        let at = Vec3::new(at.x, y, at.y);
        match s[0] as u8 {
            2 => effects.slam(at, 3.5),
            3 => effects.horn(at, 32.0),
            _ => effects.collapse(at, 5.0),
        }
    }
    for s in shots
        .chunks_exact(7)
        .filter(|s| matches!(s[0], 0.0 | 1.0))
        .take(open)
    {
        let a = Vec2::new(s[1], s[2]) - origin;
        let b = Vec2::new(s[3], s[4]) - origin;
        let (Some(y0), Some(y1)) = (ground.height(a), ground.height(b)) else {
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
        let a = Vec3::new(a.x, y0 + if stone { 2.4 } else { 1.5 }, a.y);
        let b = Vec3::new(b.x, y1 + if stone { 0.4 } else { 1.1 }, b.y);
        let distance = a.distance(b);
        commands.spawn((
            Flight {
                a,
                b,
                arc: distance * arc,
                age: 0.0,
                duration: (distance / speed).max(minimum),
                stone,
                fire,
                bolt,
                trail: 0.0,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(a),
            NotShadowCaster,
        ));
    }
}

fn animate(
    mut commands: Commands,
    time: Res<Time>,
    mut effects: ResMut<crate::effects::Effects>,
    mut flights: Query<(Entity, &mut Flight, &mut Transform)>,
) {
    for (entity, mut flight, mut transform) in &mut flights {
        flight.age += time.delta_secs();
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
            commands.entity(entity).despawn();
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
