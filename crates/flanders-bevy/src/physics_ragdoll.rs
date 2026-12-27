use avian3d::prelude::*;
use bevy::{app::AnimationSystems, prelude::*, transform::TransformSystems};

use crate::{
    character_art::{Actor, CharacterArt, Fabric, Person, Posture},
    figure::{Paints, Parts},
    gore::{Fate, Meat},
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
pub(crate) struct Corpse {
    pub born: f32,
    /// Where the middle of the body lies.
    pub middle: Vec3,
    /// A grave has been dug for it.
    pub buried: bool,
    fate: Fate,
    /// The joint from which a limb is gone, and what lies apart from the body.
    gone: Option<Entity>,
    loose: Vec<Entity>,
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

/// Somebody who falls on their back, or on their face: arms and legs lie as they fell.
fn limp(fate: Fate) -> Posture {
    let way = if fate.mirrored { -1.0 } else { 1.0 };
    let turn = |forward: f32, aside: f32| Quat::from_euler(EulerRot::YXZ, 0.0, -forward, aside * way);
    let mut legs = [(0.10, 0.24), (-0.02, 0.06)];
    let mut arm = [turn(-0.05, 0.75), turn(0.02, -1.15)];
    let mut fore = [turn(0.25, 0.35), turn(0.15, -0.5)];
    let mut thigh = [turn(legs[0].0, 0.16), turn(legs[1].0, -0.10)];
    if fate.front {
        // (one arm thrown out over the head, the other beside the body)
        arm = [turn(0.10, 2.35), turn(-0.10, -0.55)];
        fore = [turn(0.10, 0.45), turn(0.20, -0.35)];
        legs = [(0.0, 0.05), (0.06, 0.30)];
        thigh = [turn(0.0, 0.07), turn(0.06, -0.24)];
    }
    if fate.mirrored {
        for pair in [&mut arm, &mut fore, &mut thigh] {
            pair.swap(0, 1);
        }
        legs.swap(0, 1);
    }
    Posture {
        pelvis: Quat::IDENTITY,
        torso: Quat::from_rotation_y(0.12 * way),
        head: Quat::from_rotation_y(if fate.front { 1.1 } else { 0.55 } * way),
        thigh,
        shin: legs.map(|(_, knee)| Quat::from_rotation_x(knee)),
        arm,
        fore,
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
    mut paints: Paints,
    session: Option<NonSend<Session>>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    corpses: Query<(Entity, &Corpse)>,
    // the map, its origin, the tick and whether there is blood and gore
    mut last: Local<Option<(u64, Vec2, u64, bool)>>,
    (mut fallen, mut toll): (ResMut<crate::remains::Fallen>, ResMut<crate::fight::Toll>),
    (prefs, meat): (Res<crate::settings::Prefs>, Option<Res<Meat>>),
) {
    let (Some(session), Some(camera), Some(person), Some(mut parts)) =
        (session, camera, art.person.as_ref(), parts)
    else {
        toll.felled.clear();
        return;
    };
    let world = session.world();
    let here = (world.map_seed(), scene.ground().origin(), world.tick(), prefs.gore);
    let elsewhere =
        last.is_none_or(|last| (last.0, last.1, last.3) != (here.0, here.1, here.3) || here.2 < last.2);
    *last = Some(here);
    let quality = options.resolve(*quality, &graphics, crate::renderer_options::Group::Physics);
    let now = time.elapsed_secs();
    let gore = prefs.gore;
    let (most, near) = match (quality, gore) {
        (Quality::Low, _) => (12_usize, 50.0_f32),
        (Quality::Medium, false) => (24, 80.0),
        (Quality::Medium, true) => (32, 80.0),
        (Quality::High | Quality::Ultra, _) => (64, 125.0),
    };
    // (what falls now has a body, and the oldest lose theirs)
    let mut old = Vec::new();
    if gore && !toll.felled.is_empty() {
        let mut lying: Vec<_> = corpses.iter().map(|(entity, corpse)| (corpse.born, entity)).collect();
        lying.sort_by(|a, b| a.0.total_cmp(&b.0));
        lying.truncate((lying.len() + toll.felled.len()).saturating_sub(most));
        old = lying.into_iter().map(|(_, entity)| entity).collect();
    }
    // a body lies until it has rotted away, also after the battle; its bones stay a while longer
    for (entity, corpse) in &corpses {
        let rotten = now - corpse.born >= crate::remains::pace(gore).rotten;
        if corpse.buried {
            fallen.bury(corpse.middle);
        }
        if elsewhere || rotten || corpse.buried || old.contains(&entity) {
            for &part in corpse.joints.iter().chain(&corpse.bodies).chain(&corpse.loose) {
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
    let mut open = most.saturating_sub(corpses.iter().count() - old.len());
    for dead in toll.felled.drain(..) {
        let fate = if gore { Fate::of(dead.at) } else { Fate::default() };
        let faces = dead.yaw + if fate.front { std::f32::consts::PI } else { 0.0 };
        let now = now - dead.ago;
        let middle = fallen.add(dead.at, faces, dead.size, now);
        let distance = dead.at.distance_squared(camera.translation);
        if open == 0 || distance > near.powi(2) {
            continue;
        }
        let mut standing = Transform::from_translation(dead.at)
            .with_rotation(Quat::from_rotation_y(dead.yaw));
        if quality != Quality::Ultra {
            standing.scale = Vec3::splat(dead.size);
        }
        let entity = commands.spawn((standing, Visibility::Inherited)).id();
        let actor = person.spawn(
            &mut commands,
            entity,
            usize::from(distance > if gore { 22.0_f32 } else { 38.0 }.powi(2)),
            Some(&limp(fate)),
        );
        let look = crate::figure::Look { blood: if gore { 2 } else { 0 }, ..dead.look };
        if let Some(linen) = person.linen(&actor, look.dress)
            && let Some(&(piece, _)) = actor.parts.iter().find(|(_, fabric)| *fabric == Fabric::Linen)
        {
            commands.entity(piece).insert(Mesh3d(linen));
        }
        parts.dress_body(&mut commands, &mut paints, &actor.parts, &look);
        let (loose, gone) = match &meat {
            Some(meat) if gore => crate::gore::maim(
                &mut commands,
                meat,
                (&mut parts, &mut paints),
                (person, &actor),
                (entity, standing),
                (fate, look),
                now,
            ),
            _ => default(),
        };
        let mut corpse = Corpse {
            born: now,
            middle,
            buried: false,
            fate,
            gone,
            loose,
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
            let age = time.elapsed_secs() - corpse.born;
            let fall = age.clamp(0.0, 0.79) / 0.79;
            let over = if corpse.fate.front { 1.57 } else { -1.57 };
            root.rotation = corpse.resting.rotation * Quat::from_rotation_x(over * fall * fall);
            // (a rotting body sinks in: its depth, now upwards, and how high it lies)
            let sunk = 1.0 - 0.4 * ((age - 130.0) / 170.0).clamp(0.0, 1.0);
            let size = corpse.resting.scale;
            root.scale = size * Vec3::new(1.0, 1.0, sunk);
            root.translation.y = corpse.resting.translation.y + fall * 0.18 * sunk * size.y;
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
                if corpse.gone == Some(bone.joint) {
                    transform.scale = Vec3::splat(0.001);
                }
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
