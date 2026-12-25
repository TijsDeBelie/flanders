//! The picture of the solid things that water mirrors, on High and Ultra.
//!
//! Bevy makes this copy only for materials in its own pass for glass. Water drawn there went missing: rivers and lakes
//! near the camera were dry. So water stays in the pass for see-through things, as on Medium, and the copy is made here.

use bevy::{
    core_pipeline::{
        Core3dSystems,
        core_3d::{main_opaque_pass_3d, main_transparent_pass_3d},
        schedule::Core3d,
    },
    image::ToExtents,
    pbr::{ScreenSpaceTransmission, ViewTransmissionTexture},
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        camera::ExtractedCamera,
        render_resource::{FilterMode, SamplerDescriptor, TextureDescriptor, TextureDimension, TextureUsages},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::TextureCache,
        view::{ExtractedView, ViewTarget},
    },
};

pub(crate) struct MirrorPlugin;

impl Plugin for MirrorPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                copy.after(main_opaque_pass_3d)
                    .before(main_transparent_pass_3d)
                    .in_set(Core3dSystems::MainPass),
            );
    }
}

fn prepare(
    mut commands: Commands,
    mut textures: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    views: Query<(Entity, &ExtractedCamera, &ExtractedView), With<ScreenSpaceTransmission>>,
    done: Query<Entity, (With<ViewTransmissionTexture>, Without<ScreenSpaceTransmission>)>,
) {
    for view in &done {
        commands.entity(view).remove::<ViewTransmissionTexture>();
    }
    for (entity, camera, view) in &views {
        let Some(size) = camera.physical_target_size else {
            continue;
        };
        let copy = textures.get(
            &device,
            TextureDescriptor {
                label: Some("flanders_mirror"),
                size: size.to_extents(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: view.target_format,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            },
        );
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("flanders_mirror"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        });
        commands.entity(entity).insert(ViewTransmissionTexture {
            texture: copy.texture,
            view: copy.default_view,
            sampler,
        });
    }
}

fn copy(
    view: ViewQuery<(&ExtractedCamera, &ViewTarget, &ViewTransmissionTexture), With<ScreenSpaceTransmission>>,
    mut context: RenderContext,
) {
    let (camera, target, mirror) = view.into_inner();
    let Some(size) = camera.physical_target_size else {
        return;
    };
    context.command_encoder().copy_texture_to_texture(
        target.main_texture().as_image_copy(),
        mirror.texture.as_image_copy(),
        size.to_extents(),
    );
}
