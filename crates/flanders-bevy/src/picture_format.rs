//! The colour format the village is drawn in.
//!
//! Bevy draws a high-range picture with 16 bits a channel. On Low and Medium nothing needs that: no bloom, no measured
//! exposure, no opacity in the picture. Eleven bits a channel hold the same range in half the memory, and a graphics
//! card that shares its memory with the processor spends much of a frame on moving that memory.

use bevy::{
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        camera::{CameraMainPassTextureFormats, ExtractedCamera, extract_cameras},
        render_resource::{CachedRenderPipelineId, TextureFormat, TextureUsages},
        renderer::{RenderAdapter, RenderDevice},
        settings::WgpuFeatures,
        view::ExtractedView,
    },
    ui_render::RenderUiSystems,
};

use crate::{graphics::Quality, renderer_options::RendererOptions, scene::Graphics};

const FULL: TextureFormat = TextureFormat::Rgba16Float;
const LIGHT: TextureFormat = TextureFormat::Rg11b10Ufloat;

pub(crate) struct PictureFormatPlugin;

impl Plugin for PictureFormatPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(
                ExtractSchedule,
                choose
                    .after(extract_cameras)
                    .before(RenderUiSystems::ExtractCameraViews),
            )
            .add_systems(
                Render,
                apply
                    .after(RenderSystems::ExtractCommands)
                    // Bevy picks the pipelines for a view there.
                    .before(RenderSystems::PrepareAssets),
            );
    }
}

/// Can the graphics card draw and smooth this format?
fn supported(device: &RenderDevice, adapter: &RenderAdapter) -> bool {
    let format = adapter.get_texture_format_features(LIGHT);
    device
        .features()
        .contains(WgpuFeatures::RG11B10UFLOAT_RENDERABLE)
        && format.allowed_usages.contains(TextureUsages::RENDER_ATTACHMENT)
        && format.flags.sample_count_supported(2)
        && format
            .flags
            .contains(wgpu_types::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
        && format
            .flags
            .contains(wgpu_types::TextureFormatFeatureFlags::BLENDABLE)
}

fn choose(
    quality: Extract<Res<Quality>>,
    options: Extract<Res<RendererOptions>>,
    graphics: Extract<Res<Graphics>>,
    device: Res<RenderDevice>,
    adapter: Res<RenderAdapter>,
    mut formats: ResMut<CameraMainPassTextureFormats>,
    mut able: Local<Option<bool>>,
) {
    let plain = matches!(**quality, Quality::Low | Quality::Medium)
        // Water that mirrors the village copies the picture first.
        && !matches!(options.resolve(**quality, &graphics, crate::renderer_options::Group::Water), Quality::High | Quality::Ultra);
    if !plain || graphics.software || !*able.get_or_insert_with(|| supported(&device, &adapter)) {
        return;
    }
    for format in formats.values_mut() {
        if *format == FULL {
            *format = LIGHT;
        }
    }
}

fn apply(
    formats: Res<CameraMainPassTextureFormats>,
    mut views: Query<(Entity, &mut ExtractedView), With<ExtractedCamera>>,
) {
    for (entity, mut view) in &mut views {
        if let Some(format) = formats.get(&entity)
            && view.target_format != *format
        {
            view.target_format = *format;
        }
    }
}

/// A full-screen pass for each of the formats.
pub(crate) struct Pipelines([CachedRenderPipelineId; 2]);

impl Pipelines {
    pub(crate) fn new(queue: impl FnMut(TextureFormat) -> CachedRenderPipelineId) -> Self {
        Self([FULL, LIGHT].map(queue))
    }

    pub(crate) fn of(&self, format: TextureFormat) -> CachedRenderPipelineId {
        self.0[usize::from(format == LIGHT)]
    }
}
