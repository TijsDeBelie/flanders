use avian3d::prelude::*;
use bevy::{app::AnimationSystems, prelude::*, transform::TransformSystems};

use crate::{
    character_art::{Actor, CharacterArt, Person},
    figure::Parts,
    graphics::Quality,
    physics_motion::{Debris, dynamic},
    scene::{Graphics, WorldScene},
    session::Session,
};

pub(crate) fn register(app: &mut App) {
    app.add_systems(Update, casualties).add_systems(
        PostUpdate,
        pose_corpses
            .after(AnimationSystems)
            .after(PhysicsSystems::Writeback)
            .before(TransformSystems::Propagate),
    );
}

#[derive(Component)]
struct Corpse {
    born: f32,
    resting: Transform,
    rig: Entity,
    fall_played: bool,
    skeleton: Vec<DrivenBone>,
    bodies: Vec<Entity>,
    joints: Vec<Entity>,
}

struct DrivenBone {
    joint: Entity,
    parent: Option<usize>,
    local: Transform,
    driver: Option<(Entity, Transform)>,
}

#[derive(Default)]
struct LastBattle {
    tick: u64,
    seed: Option<(u64, Vec2)>,
    alive: Vec<bool>,
}

#[allow(clippy::too_many_arguments)]
fn casualties(
    mut commands: Commands,
    time: Res<crate::simclock::SimClock>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    scene: Res<WorldScene>,
    art: Res<CharacterArt>,
    parts: Option<ResMut<Parts>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    session: Option<NonSend<Session>>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    corpses: Query<(Entity, &Corpse)>,
    mut last: Local<LastBattle>,
    mut fallen: ResMut<crate::remains::Fallen>,
) {
    let (Some(session), Some(camera), Some(person), Some(mut parts)) =
        (session, camera, art.person.as_ref(), parts)
    else {
        return;
    };
    let world = session.world();
    let tick = world.tick();
    let ground = scene.ground();
    let origin = ground.origin();
    let seed = (world.map_seed(), origin);
    let quality = options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics);
    let now = time.elapsed_secs();
    let elsewhere = last.seed != Some(seed) || tick < last.tick;
    // a body lies until it has rotted away, also after the battle; its bones stay a while longer
    for (entity, corpse) in &corpses {
        if elsewhere || now - corpse.born >= crate::remains::ROTTEN {
            for &part in corpse.joints.iter().chain(&corpse.bodies) {
                commands.entity(part).despawn();
            }
            commands.entity(entity).despawn();
        }
    }
    if elsewhere {
        fallen.clear();
    }
    if elsewhere || !world.battle_active() {
        last.alive.clear();
        last.seed = Some(seed);
        last.tick = tick;
        return;
    }
    if tick == last.tick {
        return;
    }
    let consecutive = tick - last.tick <= 8;
    last.tick = tick;
    let units = world.battle_units_flat();
    let alive = units
        .chunks_exact(14)
        .map(|u| u[6] != 0.0)
        .collect::<Vec<_>>();
    if consecutive && last.alive.len() == alive.len() {
        let (most, near) = match quality {
            Quality::Low => (12_usize, 50.0_f32),
            Quality::Medium => (24, 80.0),
            Quality::High | Quality::Ultra => (64, 125.0),
        };
        let mut open = most.saturating_sub(corpses.iter().count());
        for (i, unit) in units.chunks_exact(14).enumerate() {
            if !last.alive[i] || alive[i] || matches!(unit[1], 4.0 | 5.0) {
                continue;
            }
            let point = Vec2::new(unit[2], unit[3]) - origin;
            let Some(y) = ground.height(point) else {
                continue;
            };
            let at = Vec3::new(point.x, y + unit[9], point.y);
            let yaw = std::f32::consts::FRAC_PI_2 - unit[8];
            let size = match unit[10] as u8 {
                0 => 1.0,
                1 => 1.5,
                _ => 2.4,
            };
            fallen.add(at, yaw, size, now);
            let distance = at.distance_squared(camera.translation);
            if open == 0 || distance > near.powi(2) {
                continue;
            }
            let standing = Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(yaw));
            let entity = commands.spawn((standing, Visibility::Inherited)).id();
            let actor = person.spawn(
                &mut commands,
                entity,
                usize::from(distance > 38.0_f32.powi(2)),
            );
            let look = crate::session::soldier_look(
                unit[0] as u8,
                unit[1] as u8,
                i as f32 * 0.731,
                session.colours(),
            );
            parts.dress_body(&mut commands, &mut materials, &actor, &look);
            let mut corpse = Corpse {
                born: now,
                resting: standing,
                rig: actor.root,
                fall_played: false,
                skeleton: Vec::new(),
                bodies: Vec::new(),
                joints: Vec::new(),
            };
            if quality == Quality::Ultra {
                physics_rig(&mut commands, entity, &actor, person, &mut corpse);
            }
            commands.entity(entity).insert(corpse);
            open -= 1;
        }
    }
    last.alive = alive;
}

fn physics_rig(
    commands: &mut Commands,
    owner: Entity,
    actor: &Actor,
    person: &Person,
    corpse: &mut Corpse,
) {
    let base = corpse.resting;
    let drift = base.rotation * Vec3::new(0.10, 0.0, -0.75);
    let mut parts = std::collections::BTreeMap::new();
    for bone in &person.skeleton {
        let (offset, radius, length) = match bone.name.as_str() {
            "torso" => (0.27, 0.15, 0.35),
            "head" => (0.12, 0.105, 0.09),
            name if name.starts_with("arm-") => (-0.14, 0.06, 0.21),
            name if name.starts_with("fore-") => (-0.13, 0.054, 0.19),
            name if name.starts_with("thigh-") => (-0.20, 0.074, 0.30),
            name if name.starts_with("shin-") => (-0.20, 0.061, 0.29),
            _ => continue,
        };
        let bind = base.mul_transform(bone.world_bind);
        let transform = Transform::from_translation(bind.translation + Vec3::Y * offset);
        let mut debris = Debris::new(corpse.born, 4.0, f32::INFINITY);
        debris.group = Some(owner);
        let body = commands
            .spawn((
                debris,
                transform,
                CollisionLayers::new(4_u32, 1_u32),
                dynamic(
                    Collider::capsule(radius, length),
                    drift,
                    Vec3::new(0.5, 0.0, 0.35),
                    0.03,
                ),
            ))
            .id();
        parts.insert(bone.name.as_str(), (body, transform, bind));
        corpse.bodies.push(body);
    }
    for (i, bone) in person.skeleton.iter().enumerate() {
        let driver = parts.get(bone.name.as_str()).or_else(|| {
            (bone.name == "pelvis")
                .then(|| parts.get("torso"))
                .flatten()
        });
        let Some(&joint) = actor.bones.get(i) else {
            return;
        };
        let driven = driver.map(|&(body, transform, _)| {
            let bind = base.mul_transform(bone.world_bind);
            let from_body =
                Transform::from_matrix(transform.to_matrix().inverse() * bind.to_matrix());
            (body, from_body)
        });
        corpse.skeleton.push(DrivenBone {
            joint,
            parent: bone.parent,
            local: bone.bind,
            driver: driven,
        });
        let Some(&(body, transform, bind)) = parts.get(bone.name.as_str()) else {
            continue;
        };
        let parent_name = bone.parent.map(|p| person.skeleton[p].name.as_str());
        let Some(parent_name) = parent_name else {
            continue;
        };
        let a = if parent_name == "pelvis" {
            "torso"
        } else {
            parent_name
        };
        let Some(&(parent_body, parent_transform, _)) = parts.get(a) else {
            continue;
        };
        let constraint = SphericalJoint::new(parent_body, body)
            .with_local_anchor1(bind.translation - parent_transform.translation)
            .with_local_anchor2(bind.translation - transform.translation)
            .with_swing_limits(-0.88, 0.88)
            .with_twist_limits(-0.52, 0.52);
        corpse.joints.push(commands.spawn(constraint).id());
    }
}

fn pose_corpses(
    mut commands: Commands,
    art: Res<CharacterArt>,
    time: Res<crate::simclock::SimClock>,
    mut corpses: Query<(&mut Corpse, &mut Transform), Without<Debris>>,
    mut players: Query<&mut AnimationPlayer>,
    bodies: Query<(&Transform, Has<RigidBody>), With<Debris>>,
    mut bones: Query<&mut Transform, (Without<Corpse>, Without<Debris>)>,
) {
    for (mut corpse, mut root) in &mut corpses {
        if corpse.bodies.is_empty() {
            if !corpse.fall_played {
                if let (Some(person), Ok(mut player)) =
                    (art.person.as_ref(), players.get_mut(corpse.rig))
                {
                    person.play_death(&mut player);
                    corpse.fall_played = true;
                }
            }
            let fall = (time.elapsed_secs() - corpse.born).clamp(0.0, 0.79) / 0.79;
            root.rotation = corpse.resting.rotation * Quat::from_rotation_x(-1.57 * fall * fall);
            root.translation.y = corpse.resting.translation.y + fall * 0.18;
            continue;
        }
        let mut world = Vec::with_capacity(corpse.skeleton.len());
        let origin = corpse.resting.to_matrix();
        for bone in &corpse.skeleton {
            let parent = bone.parent.map_or(origin, |p| world[p]);
            let current = bone
                .driver
                .and_then(|(body, offset)| {
                    bodies
                        .get(body)
                        .ok()
                        .map(|(at, _)| at.to_matrix() * offset.to_matrix())
                })
                .unwrap_or_else(|| parent * bone.local.to_matrix());
            world.push(current);
            if let Ok(mut transform) = bones.get_mut(bone.joint) {
                *transform = Transform::from_matrix(parent.inverse() * current);
            }
        }
        if corpse
            .bodies
            .iter()
            .all(|&body| bodies.get(body).is_ok_and(|(_, active)| !active))
        {
            for joint in std::mem::take(&mut corpse.joints) {
                commands.entity(joint).despawn();
            }
        }
    }
}
