//! Door hinges belong to the imported building scenes. Only the leaf rotates.
use bevy::prelude::*;

use crate::{
    audio::{Sfx, Sound},
    figure::{Crowd, FillCrowd},
    graphics::Quality,
    scene::Graphics,
};

pub(crate) struct DoorMotionPlugin;

impl Plugin for DoorMotionPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (find_hinges, show_interiors, swing.after(FillCrowd)).chain(),
        );
    }
}

#[derive(Component)]
struct Hinge {
    rest: Quat,
    angle: f32,
    until: f32,
}

#[derive(Component)]
struct Interior;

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
    time: Res<Time>,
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
        local.rotation = hinge.rest * Quat::from_rotation_y(-hinge.angle);
    }
}
