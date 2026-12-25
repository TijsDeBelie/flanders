use avian3d::prelude::*;
use bevy::{app::AnimationSystems, prelude::*, transform::TransformSystems};

use crate::{
    character_art::{Actor, CharacterArt, Fabric, Person, Posture},
    figure::Parts,
    graphics::Quality,
    physics_motion::{Debris, dynamic},
    scene::{Graphics, WorldScene},
    session::Session,
};

pub(crate) fn register(app: &mut App) {
    app.add_systems(Update, casualties.after(crate::figure::FillCrowd)).add_systems(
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

/// Somebody who falls on their back: arms and legs lie as they fell.
fn limp() -> Posture {
    let turn = |forward: f32, aside: f32| Quat::from_euler(EulerRot::YXZ, 0.0, -forward, aside);
    let legs = [(0.10, 0.24), (-0.02, 0.06)];
    Posture {
        pelvis: Quat::IDENTITY,
        torso: Quat::from_rotation_y(0.12),
        head: Quat::from_rotation_y(0.55),
        thigh: [turn(legs[0].0, 0.16), turn(legs[1].0, -0.10)],
        shin: legs.map(|(_, knee)| Quat::from_rotation_x(knee)),
        arm: [turn(-0.05, 0.75), turn(0.02, -1.15)],
        fore: [turn(0.25, 0.35), turn(0.15, -0.5)],
        legs,
        hop: 0.0,
    }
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
    // the map, its origin and the tick
    mut last: Local<Option<(u64, Vec2, u64)>>,
    (mut fallen, mut toll): (ResMut<crate::remains::Fallen>, ResMut<crate::fight::Toll>),
) {
    let (Some(session), Some(camera), Some(person), Some(mut parts)) =
        (session, camera, art.person.as_ref(), parts)
    else {
        toll.felled.clear();
        return;
    };
    let world = session.world();
    let here = (world.map_seed(), scene.ground().origin(), world.tick());
    let elsewhere =
        last.is_none_or(|last| (last.0, last.1) != (here.0, here.1) || here.2 < last.2);
    *last = Some(here);
    let quality = options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics);
    let now = time.elapsed_secs();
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
        toll.felled.clear();
        return;
    }
    if toll.felled.is_empty() {
        return;
    }
    let (most, near) = match quality {
        Quality::Low => (12_usize, 50.0_f32),
        Quality::Medium => (24, 80.0),
        Quality::High | Quality::Ultra => (64, 125.0),
    };
    let mut open = most.saturating_sub(corpses.iter().count());
    for dead in toll.felled.drain(..) {
        fallen.add(dead.at, dead.yaw, dead.size, now);
        let distance = dead.at.distance_squared(camera.translation);
        if open == 0 || distance > near.powi(2) {
            continue;
        }
        let standing = Transform::from_translation(dead.at)
            .with_rotation(Quat::from_rotation_y(dead.yaw));
        let entity = commands.spawn((standing, Visibility::Inherited)).id();
        let actor = person.spawn(
            &mut commands,
            entity,
            usize::from(distance > 38.0_f32.powi(2)),
            Some(&limp()),
        );
        if let Some(linen) = person.linen(&actor, dead.look.dress)
            && let Some(&(piece, _)) = actor.parts.iter().find(|(_, fabric)| *fabric == Fabric::Linen)
        {
            commands.entity(piece).insert(Mesh3d(linen));
        }
        parts.dress_body(&mut commands, &mut materials, &actor, &dead.look);
        let mut corpse = Corpse {
            born: now,
            resting: standing,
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
    time: Res<crate::simclock::SimClock>,
    mut corpses: Query<(&mut Corpse, &mut Transform), Without<Debris>>,
    bodies: Query<(&Transform, Has<RigidBody>), With<Debris>>,
    mut bones: Query<&mut Transform, (Without<Corpse>, Without<Debris>)>,
) {
    for (mut corpse, mut root) in &mut corpses {
        if corpse.bodies.is_empty() {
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
