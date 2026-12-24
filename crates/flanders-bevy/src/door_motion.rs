//! Door hinges belong to the imported building scenes. Only the leaf rotates.
use bevy::prelude::*;
use std::collections::BTreeMap;

use crate::{
    audio::{Sfx, Sound},
    figure::{Crowd, FillCrowd},
    graphics::Quality,
    scene::Graphics,
    session::Session,
};

pub(crate) struct DoorMotionPlugin;

impl Plugin for DoorMotionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                find_hinges,
                find_drawbridge_decks,
                move_drawbridge_decks,
                show_interiors,
                swing.after(FillCrowd),
            )
                .chain(),
        );
    }
}

#[derive(Component)]
pub(crate) struct Hinge {
    rest: Quat,
    angle: f32,
    until: f32,
}

#[derive(Component)]
struct Interior;

pub(crate) const DRAWBRIDGE: u8 = 23;

#[derive(Component)]
pub(crate) struct DrawbridgeRoot(pub Vec2);

#[derive(Component)]
struct DrawbridgeDeck {
    at: Vec2,
    rest: Quat,
    angle: f32,
}

fn find_drawbridge_decks(
    mut commands: Commands,
    added: Query<(Entity, &Transform, &ChildOf), Added<Transform>>,
    roots: Query<&DrawbridgeRoot>,
    parents: Query<&ChildOf>,
) {
    for (entity, pose, parent) in &added {
        // The GLB preserves the deck as a group at its hinge, including in older asset packs.
        if pose.translation.distance_squared(Vec3::new(0.0, -0.1, -6.4)) > 1e-6 {
            continue;
        }
        let mut ancestor = parent.parent();
        loop {
            if let Ok(root) = roots.get(ancestor) {
                commands.entity(entity).insert(DrawbridgeDeck {
                    at: root.0,
                    rest: pose.rotation,
                    angle: 0.0,
                });
                break;
            }
            let Ok(parent) = parents.get(ancestor) else { break };
            ancestor = parent.parent();
        }
    }
}

fn move_drawbridge_decks(
    scene: Res<crate::scene::WorldScene>,
    session: Option<NonSend<Session>>,
    time: Res<crate::simclock::SimClock>,
    mut decks: Query<(&mut Transform, &mut DrawbridgeDeck)>,
    mut revision: Local<Option<u64>>,
    mut raised: Local<BTreeMap<(u32, u32), bool>>,
) {
    let Some(session) = session else { return };
    if decks.is_empty() {
        return;
    }
    let origin = scene.ground().origin();
    let key = |at: Vec2| (at.x.to_bits(), at.y.to_bits());
    if *revision != Some(session.revision()) {
        *revision = Some(session.revision());
        let world = session.world();
        raised.clear();
        raised.extend(world.buildings_flat().chunks_exact(10).enumerate().filter_map(
            |(index, building)| {
                world.drawbridge_raised(index as u32).map(|up| {
                    (key(Vec2::new(building[2], building[3]) - origin), up)
                })
            },
        ));
    }
    let blend = 1.0 - (-2.0 * time.delta_secs()).exp();
    for (mut transform, mut deck) in &mut decks {
        let target = if raised.get(&key(deck.at)).copied().unwrap_or(false) {
            -1.3
        } else {
            0.0
        };
        let delta = target - deck.angle;
        if delta.abs() > 0.0001 {
            deck.angle += delta * blend;
            transform.rotation = deck.rest * Quat::from_rotation_x(deck.angle);
        }
    }
}

fn find_hinges(mut commands: Commands, names: Query<(Entity, &Name, &Transform), Added<Name>>) {
    for (entity, name, pose) in &names {
        if name.as_str().starts_with("native-door-hinge") {
            commands.entity(entity).insert(Hinge {
                rest: pose.rotation,
                angle: 0.0,
                until: 0.0,
            });
        } else if name.as_str().starts_with("native-interior") {
            commands.entity(entity).insert(Interior);
        }
    }
}

fn show_interiors(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    mut interiors: Query<&mut Visibility, With<Interior>>,
) {
    let visibility = if options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Textures,
    ) == Quality::Ultra
    {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut shown in &mut interiors {
        shown.set_if_neq(visibility);
    }
}

fn swing(
    crowd: Res<Crowd>,
    time: Res<crate::simclock::SimClock>,
    camera: Option<Single<(&GlobalTransform, &crate::camera::Orbit), With<Camera3d>>>,
    close: Res<crate::close_camera::CloseCamera>,
    mut hinges: Query<(&GlobalTransform, &mut Transform, &mut Hinge), Without<Camera3d>>,
    mut audio: Option<ResMut<Sound>>,
) {
    let Some(camera) = camera else {
        return;
    };
    let eye = camera.0.translation();
    let now = time.elapsed_secs();
    let dt = time.delta_secs().min(0.10);
    for (global, mut local, mut hinge) in &mut hinges {
        let at = global.translation();
        if at.distance_squared(eye) > 85.0_f32.powi(2) {
            if hinge.angle > 0.001 {
                hinge.angle = 0.0;
                local.rotation = hinge.rest;
            }
            continue;
        }
        let away = global.compute_transform().rotation * Vec3::X;
        let latch = at + away * 0.43;
        let busy = crowd.people.iter().any(|person| {
            person.speed > 0.12
                && person.at.xz().distance_squared(latch.xz()) < 1.2_f32.powi(2)
                && (person.at.y - at.y).abs() < 1.75
        });
        let player =
            close.active() && camera.1.centre().xz().distance_squared(latch.xz()) < 1.5_f32.powi(2);
        if busy || player {
            if hinge.until <= now
                && hinge.angle < 0.15
                && at.distance_squared(eye) < 22.0_f32.powi(2)
                && let Some(audio) = &mut audio
            {
                audio.play_at(Sfx::Door, at);
            }
            hinge.until = now + 0.78;
        }
        let angle = if hinge.until > now { 1.31 } else { 0.0 };
        hinge.angle += (angle - hinge.angle) * (1.0 - (-7.0 * dt).exp());
        // Only a door that moves: a write alone makes the engine place all its parts again.
        let turned = hinge.rest * Quat::from_rotation_y(-hinge.angle);
        if local.rotation != turned {
            local.rotation = turned;
        }
    }
}
