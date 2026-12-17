//! Render the world at a smaller resolution while leaving the game camera and UI at window size.
use bevy::{
    asset::embedded_asset,
    camera::MainPassResolutionOverride,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    prelude::*,
    render::{
        Extract, ExtractSchedule, RenderApp, RenderStartup,
        render_resource::{
            binding_types::{texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderQueue, ViewQuery},
        sync_world::RenderEntity,
        view::ViewTarget,
    },
    time::Real,
};

use crate::{
    graphics::Quality, photo::Photo, renderer_options::RendererOptions, ultra_render::Capabilities,
};

pub(crate) struct RenderScalePlugin;
impl Plugin for RenderScalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "render_scale.wesl");
        app.init_resource::<AdaptiveScale>()
            .add_systems(Update, adjust_scale);
        app.sub_app_mut(RenderApp)
            .add_systems(ExtractSchedule, scale_camera)
            .add_systems(RenderStartup, prepare)
            .add_systems(
                Core3d,
                upscale
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::PostProcess),
            );
    }
}

#[derive(Resource, Default)]
struct AdaptiveScale {
    percent: Option<u8>,
    ceiling: u8,
    elapsed: f32,
    frames: u32,
}

fn adjust_scale(
    prefs: Res<crate::settings::Prefs>,
    options: Res<RendererOptions>,
    graphics: Res<crate::scene::Graphics>,
    transition: Res<crate::graphics::QualityTransition>,
    photo: Res<Photo>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
    window: Single<&Window>,
    time: Res<Time<Real>>,
    mut scale: ResMut<AdaptiveScale>,
) {
    let active = prefs.adaptive_resolution
        && !graphics.software
        && !photo.on
        && !transition.active()
        && window.focused
        && benchmark.is_none();
    let ceiling = options.scale();
    if !active || ceiling != scale.ceiling {
        if scale.percent.is_some() || scale.elapsed > 0.0 || ceiling != scale.ceiling {
            *scale = AdaptiveScale {
                ceiling,
                ..default()
            };
        }
        return;
    }
    let delta = time.delta_secs();
    if delta <= 0.0 || delta > 0.75 {
        return;
    }
    scale.elapsed += delta;
    scale.frames += 1;
    if scale.elapsed < 2.5 {
        return;
    }
    let ms = scale.elapsed * 1000.0 / scale.frames.max(1) as f32;
    let current = scale.percent.unwrap_or(ceiling);
    let cap_ms = prefs.frame_limit().interval().map_or(0.0, |time| time.as_secs_f32() * 1000.0);
    let next = next_scale(current, ceiling, ms, cap_ms);
    scale.percent = (next < ceiling).then_some(next);
    scale.elapsed = 0.0;
    scale.frames = 0;
}

fn next_scale(current: u8, ceiling: u8, ms: f32, cap_ms: f32) -> u8 {
    if ms > 29.0_f32.max(cap_ms + 5.0) {
        current.saturating_sub(10).max(50)
    } else if ms < 19.0_f32.max(cap_ms + 1.5) {
        current.saturating_add(5).min(ceiling)
    } else {
        current
    }
}

#[derive(Component)]
struct ScaledView;

fn scale_camera(
    mut commands: Commands,
    options: Extract<Res<RendererOptions>>,
    adaptive: Extract<Res<AdaptiveScale>>,
    photo: Extract<Res<Photo>>,
    caps: Extract<Res<Capabilities>>,
    quality: Extract<Res<Quality>>,
    cameras: Extract<Query<(RenderEntity, &Camera), With<Camera3d>>>,
    scaled: Query<(), With<ScaledView>>,
) {
    let scale = u32::from(
        adaptive
            .percent
            .unwrap_or(options.scale())
            .min(options.scale()),
    );
    let dlss = (caps.dlss && options.dlss && matches!(**quality, Quality::High | Quality::Ultra))
        || (caps.ray_lighting && options.ray_lighting && **quality == Quality::Ultra);
    for (entity, camera) in &cameras {
        let size = camera
            .physical_viewport_size()
            .filter(|size| size.min_element() >= 32);
        if let Some(size) = size.filter(|_| scale < 100 && !photo.on && !dlss) {
            commands
                .entity(entity)
                .insert((ScaledView, MainPassResolutionOverride(size * scale / 100)));
        } else if scaled.contains(entity) {
            commands.entity(entity).remove::<ScaledView>();
            if !dlss {
                commands
                    .entity(entity)
                    .remove::<MainPassResolutionOverride>();
            }
        }
    }
}

#[derive(Resource)]
struct ScalePipeline {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
}

fn prepare(
    mut commands: Commands,
    server: Res<AssetServer>,
    vertex: Res<FullscreenShader>,
    cache: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "flanders_render_scale",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<UVec2>(false),
            ),
        ),
    );
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("flanders_render_scale".into()),
        layout: vec![layout.clone()],
        vertex: vertex.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: server.load("embedded://flanders_bevy/render_scale.wesl"),
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba16Float,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(ScalePipeline { layout, pipeline });
}

fn upscale(
    view: ViewQuery<(&ViewTarget, &MainPassResolutionOverride), With<ScaledView>>,
    pipeline: Res<ScalePipeline>,
    cache: Res<PipelineCache>,
    queue: Res<RenderQueue>,
    mut context: RenderContext,
    mut size_uniform: Local<UniformBuffer<UVec2>>,
) {
    let Some(pso) = cache.get_render_pipeline(pipeline.pipeline) else {
        return;
    };
    let (target, size) = view.into_inner();
    size_uniform.set(size.0);
    size_uniform.write_buffer(context.render_device(), &queue);
    let Some(uniform) = size_uniform.binding() else {
        return;
    };
    let image = target.post_process_write();
    let bind = context.render_device().create_bind_group(
        "flanders_render_scale",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((image.source, uniform)),
    );
    let mut pass = context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("flanders_render_scale"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: image.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            ..default()
        });
    pass.set_pipeline(pso);
    pass.set_bind_group(0, &bind, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_scale_has_a_stable_range_and_respects_the_manual_limit() {
        assert_eq!(next_scale(80, 90, 50.0, 0.0), 70);
        assert_eq!(next_scale(50, 90, 50.0, 0.0), 50);
        assert_eq!(next_scale(70, 90, 24.0, 0.0), 70);
        assert_eq!(next_scale(88, 90, 15.0, 0.0), 90);
        assert_eq!(next_scale(90, 90, 33.6, 33.3), 90);
        assert_eq!(next_scale(80, 90, 44.0, 33.3), 70);
    }
}
