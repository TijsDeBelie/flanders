//! Transient physics for the native renderer. The simulation only supplies event positions.

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::*;
use bevy::{light::NotShadowCaster, prelude::*};

use crate::{
    graphics::Quality,
    scene::{Graphics, WorldScene},
    session::Session,
};

pub(crate) struct MotionPlugin;

impl Plugin for MotionPlugin {
    fn build(&self, app: &mut App) {
        crate::physics_ragdoll::register(app);
        crate::walls::register_physics(app);
        app.add_plugins(PhysicsPlugins::new(PostUpdate))
            .add_systems(Startup, prepare)
            .add_systems(Update, felled_trees)
            .add_systems(
                PostUpdate,
                (expire, floors).chain().before(PhysicsSystems::Prepare),
            );
    }
}

pub(crate) fn body_budget(quality: Quality) -> usize {
    match quality {
        Quality::Low => 0,
        Quality::Medium => 30,
        Quality::High => 150,
        Quality::Ultra => 500,
    }
}

/// Frozen debris has its rigid body removed. Its mesh lasts until a ruin absorbs it or
/// its display time runs out.
#[derive(Component)]
pub(crate) struct Debris {
    pub(crate) group: Option<Entity>,
    born: f32,
    settle: f32,
    expires: f32,
}

impl Debris {
    pub(crate) fn new(now: f32, settle_after: f32, hide_after: f32) -> Self {
        Self {
            group: None,
            born: now,
            settle: now + settle_after,
            expires: now + hide_after,
        }
    }
}

pub(crate) fn dynamic(collider: Collider, velocity: Vec3, spin: Vec3, bounce: f32) -> impl Bundle {
    (
        RigidBody::Dynamic,
        collider,
        LinearVelocity(velocity),
        AngularVelocity(spin),
        LinearDamping(0.35),
        AngularDamping(1.5),
        Friction::new(0.79),
        Restitution::new(bounce),
    )
}

#[derive(Resource)]
struct Timber {
    trunk: Handle<Mesh>,
    log: Handle<Mesh>,
    crown: Handle<Mesh>,
    wood: Handle<StandardMaterial>,
    leaves: Handle<StandardMaterial>,
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Timber {
        log: meshes.add(Cylinder::new(0.31, 1.65).mesh().resolution(8)),
        trunk: meshes.add(Cylinder::new(0.31, 5.2).mesh().resolution(8)),
        crown: meshes.add(Sphere::new(1.0).mesh().ico(1).expect("crown mesh")),
        wood: materials.add(StandardMaterial {
            base_color: Color::srgb(0.29, 0.19, 0.095),
            perceptual_roughness: 0.98,
            ..default()
        }),
        leaves: materials.add(StandardMaterial {
            base_color: Color::srgb(0.23, 0.37, 0.125),
            perceptual_roughness: 0.95,
            ..default()
        }),
    });
}

#[derive(Component)]
struct FelledTree(bool);

#[derive(Default)]
struct Clearing {
    seed: Option<(u64, Vec2)>,
    tick: u64,
    version: u32,
    seen: BTreeSet<(u32, u32)>,
}

fn felled_trees(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    art: Res<Timber>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    mut clearing: Local<Clearing>,
) {
    let (Some(session), Some(camera)) = (session, camera) else {
        return;
    };
    let world = session.world();
    let ground = scene.ground();
    let origin = ground.origin();
    let key = (world.map_seed(), origin);
    let version = world.map_version();
    let tick = world.tick();
    let fresh = clearing.seed != Some(key) || tick < clearing.tick;
    clearing.tick = tick;
    if !fresh && version == clearing.version {
        return;
    }
    clearing.version = version;
    clearing.seed = Some(key);
    let mut seen = BTreeSet::new();
    let now = time.elapsed_secs();
    let budget =
        body_budget(options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics));
    for f in world.felled_flat().chunks_exact(3).filter(|f| f[2] == 2.4) {
        let marker = (f[0].to_bits(), f[1].to_bits());
        seen.insert(marker);
        if fresh || clearing.seen.contains(&marker) || budget == 0 {
            continue;
        }
        let p = Vec2::new(f[0], f[1]) - origin;
        let Some(y) = ground.height(p) else { continue };
        let centre = Vec3::new(p.x, y + 2.85, p.y);
        if centre.distance_squared(camera.translation) > 160.0_f32.powi(2) {
            continue;
        }
        let yaw = (p.x + p.y).sin() * std::f32::consts::PI;
        let spin = Quat::from_rotation_y(yaw) * Vec3::Z;
        commands
            .spawn((
                FelledTree(false),
                Debris::new(now, 5.0, 22.0),
                Transform::from_translation(centre)
                    .with_rotation(Quat::from_axis_angle(spin, 0.18)),
                Mesh3d(art.trunk.clone()),
                MeshMaterial3d(art.wood.clone()),
                dynamic(Collider::capsule(0.31, 5.2), Vec3::ZERO, spin * 1.1, 0.24),
            ))
            .with_children(|tree| {
                tree.spawn((
                    Mesh3d(art.crown.clone()),
                    MeshMaterial3d(art.leaves.clone()),
                    Transform::from_xyz(0.0, 2.7, 0.0).with_scale(Vec3::new(2.0, 2.8, 2.0)),
                    NotShadowCaster,
                ));
            });
    }
    clearing.seen = seen;
}

fn expire(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    timber: Res<Timber>,
    mut debris: Query<(Entity, &Debris, Option<&RigidBody>, Option<&mut FelledTree>)>,
) {
    let now = time.elapsed_secs();
    let mut active = Vec::new();
    for (entity, debris, body, tree) in &mut debris {
        if now >= debris.expires {
            commands.entity(entity).despawn();
        } else if body.is_some() {
            if now >= debris.settle {
                freeze(&mut commands, entity);
            } else {
                active.push((debris.born, entity, debris.group));
            }
        } else if let Some(mut tree) = tree {
            if !tree.0 && now - debris.born >= 8.0 {
                tree.0 = true;
                commands
                    .entity(entity)
                    .despawn_children()
                    .remove::<Mesh3d>()
                    .with_children(|parts| {
                        for i in [-1.0, 0.0, 1.0] {
                            parts.spawn((
                                Mesh3d(timber.log.clone()),
                                MeshMaterial3d(timber.wood.clone()),
                                Transform::from_xyz(i * 0.26, i * 1.72, 0.0),
                            ));
                        }
                    });
            }
        }
    }
    let remove = active.len().saturating_sub(body_budget(options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Physics,
    )));
    if remove > 0 {
        active.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let groups: BTreeSet<_> = active
            .iter()
            .take(remove)
            .filter_map(|&(_, _, group)| group)
            .collect();
        for (i, (_, entity, group)) in active.into_iter().enumerate() {
            if i < remove || group.is_some_and(|group| groups.contains(&group)) {
                freeze(&mut commands, entity);
            }
        }
    }
}

fn freeze(commands: &mut Commands, entity: Entity) {
    commands.entity(entity).remove::<(RigidBody, Collider)>();
}

/// Five of the ground's own squares (2.5 to a side), each measured at its corners and halfway: so the floor goes up and
/// down exactly where the ground does, and nothing floats on a bank.
const FLOOR_TILE: f32 = 12.5;
const FLOOR_SAMPLES: usize = 11;

fn floors(
    mut commands: Commands,
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    bodies: Query<&Transform, (With<RigidBody>, With<Debris>)>,
    mut tiles: Local<BTreeMap<(i32, i32), Entity>>,
    mut revision: Local<Option<(Vec2, u32)>>,
) {
    let Some(session) = session else { return };
    let ground = scene.ground();
    let version = (ground.origin(), session.world().terrain_version());
    if *revision != Some(version) {
        for entity in std::mem::take(&mut *tiles).into_values() {
            commands.entity(entity).despawn();
        }
        *revision = Some(version);
    }
    let first = ground.squares().0;
    let mut needed = BTreeSet::new();
    for body in &bodies {
        let p = body.translation.xz() - first;
        let lower = ((p - Vec2::splat(1.4)) / FLOOR_TILE).floor().as_ivec2();
        let upper = ((p + Vec2::splat(1.4)) / FLOOR_TILE).floor().as_ivec2();
        for x in lower.x..=upper.x {
            for z in lower.y..=upper.y {
                needed.insert((x, z));
            }
        }
    }
    tiles.retain(|key, entity| {
        if needed.contains(key) {
            return true;
        }
        commands.entity(*entity).despawn();
        false
    });
    let spacing = FLOOR_TILE / (FLOOR_SAMPLES as f32 - 1.0);
    for (x, z) in needed {
        tiles.entry((x, z)).or_insert_with(|| {
            let start = first + Vec2::new(x as f32, z as f32) * FLOOR_TILE;
            // Parry flattens each X column in order, with successive Z samples.
            let heights = (0..FLOOR_SAMPLES)
                .map(|column| {
                    (0..FLOOR_SAMPLES)
                        .map(|row| {
                            let at = start + Vec2::new(column as f32, row as f32) * spacing;
                            ground.height(at).unwrap_or(0.0)
                        })
                        .collect()
                })
                .collect();
            let centre = start + Vec2::splat(FLOOR_TILE * 0.5);
            commands
                .spawn((
                    RigidBody::Static,
                    Collider::heightfield(heights, Vec3::new(FLOOR_TILE, 1.0, FLOOR_TILE)),
                    Transform::from_xyz(centre.x, 0.0, centre.y),
                ))
                .id()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[test]
    fn the_body_budget_freezes_old_debris_and_keeps_its_transform() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<crate::simclock::SimClock>()
            .insert_resource(Quality::Medium)
            .init_resource::<crate::renderer_options::RendererOptions>()
            .insert_resource(Graphics {
                software: false,
                full_building_detail: false,
            })
            .insert_resource(Timber {
                trunk: Handle::default(),
                log: Handle::default(),
                crown: Handle::default(),
                wood: Handle::default(),
                leaves: Handle::default(),
            })
            .add_systems(Update, expire);
        let debris: Vec<_> = (0..32)
            .map(|i| {
                app.world_mut()
                    .spawn((
                        Transform::from_xyz(i as f32, 0.0, 0.0),
                        RigidBody::Dynamic,
                        Debris::new(i as f32, 100.0, f32::INFINITY),
                    ))
                    .id()
            })
            .collect();
        app.update();
        let world = app.world();
        for (i, entity) in debris.iter().enumerate() {
            assert_eq!(world.get::<RigidBody>(*entity).is_some(), i >= 2);
            assert_eq!(
                world.get::<Transform>(*entity).unwrap().translation.x,
                i as f32
            );
        }
    }

    #[test]
    fn an_avian_debris_body_falls_and_settles_on_the_ground() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::transform::TransformPlugin,
            bevy::asset::AssetPlugin::default(),
            PhysicsPlugins::new(PostUpdate),
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )));
        app.finish();
        app.cleanup();
        app.world_mut().spawn((
            // (a ridge along z, so that a floor laid the wrong way round shows)
            Collider::heightfield(vec![vec![0.0; 3], vec![1.0; 3], vec![1.0; 3]], Vec3::new(8.0, 1.0, 8.0)),
            RigidBody::Static,
            Transform::IDENTITY,
        ));
        let body = app
            .world_mut()
            .spawn((
                Transform::from_xyz(2.0, 4.0, -2.0),
                dynamic(Collider::sphere(0.32), Vec3::ZERO, Vec3::ZERO, 0.18),
            ))
            .id();
        for _ in 0..180 {
            app.update();
        }
        let y = app.world().get::<Transform>(body).unwrap().translation.y;
        assert!((1.27..1.40).contains(&y), "settled sphere height {y}");
    }
}
