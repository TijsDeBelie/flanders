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
};

use crate::{
    graphics::Quality, photo::Photo, renderer_options::RendererOptions, ultra_render::Capabilities,
};

pub(crate) struct RenderScalePlugin;
impl Plugin for RenderScalePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "render_scale.wesl");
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

#[derive(Component)]
struct ScaledView;

fn scale_camera(
    mut commands: Commands,
    options: Extract<Res<RendererOptions>>,
    photo: Extract<Res<Photo>>,
    caps: Extract<Res<Capabilities>>,
    quality: Extract<Res<Quality>>,
    cameras: Extract<Query<(RenderEntity, &Camera), With<Camera3d>>>,
    scaled: Query<(), With<ScaledView>>,
) {
    let scale = u32::from(options.scale());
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
