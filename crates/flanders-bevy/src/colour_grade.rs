use bevy::{
    anti_alias::smaa::smaa,
    asset::embedded_asset,
    core_pipeline::tonemapping::tonemapping,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, ViewQuery},
        view::ViewTarget,
    },
    shader::load_shader_library,
};

#[derive(Component, Clone, Copy, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
pub(crate) struct SceneExposure {
    pub(crate) multiplier: f32,
    pub(crate) grain: f32,
    pub(crate) tonemap: u32,
}

impl SceneExposure {
    pub fn from_night(night: f32) -> Self {
        Self {
            multiplier: 0.92 + 0.35 * night,
            grain: 0.0,
            tonemap: 1,
        }
    }
}

pub struct ColourGradePlugin;

impl Plugin for ColourGradePlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "neutral_colour.wesl");
        embedded_asset!(app, "colour_grade.wesl");
        app.add_plugins((
            ExtractComponentPlugin::<SceneExposure>::default(),
            UniformComponentPlugin::<SceneExposure>::default(),
        ));
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(RenderStartup, prepare).add_systems(
                Core3d,
                // After bloom and depth of field, on the HDR image, and before SMAA,
                // which expects the graded picture.
                grade
                    .after(tonemapping)
                    .before(smaa)
                    .in_set(Core3dSystems::PostProcess),
            );
        }
    }
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    formats: crate::picture_format::Pipelines,
}

fn prepare(
    mut commands: Commands,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    pipelines: Res<PipelineCache>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "flanders_colour_grade",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<SceneExposure>(true),
            ),
        ),
    );
    let formats = crate::picture_format::Pipelines::new(|format| pipelines.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("flanders_colour_grade".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load("embedded://flanders_bevy/colour_grade.wesl"),
            targets: vec![Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    }));
    commands.insert_resource(Pipeline { layout, formats });
}

#[derive(Default)]
struct CachedBindings {
    buffer: Option<BufferId>,
    textures: [Option<(TextureViewId, BindGroup)>; 2],
}

fn grade(
    view: ViewQuery<(
        &ViewTarget,
        &DynamicUniformIndex<SceneExposure>,
        &SceneExposure,
    )>,
    pipeline: Res<Pipeline>,
    pipelines: Res<PipelineCache>,
    settings: Res<ComponentUniforms<SceneExposure>>,
    mut cache: Local<CachedBindings>,
    mut context: RenderContext,
) {
    let uniforms = settings.uniforms();
    let (Some(buffer), Some(binding)) = (uniforms.buffer(), uniforms.binding()) else {
        return;
    };
    let (target, index, look) = view.into_inner();
    let id = pipeline.formats.of(target.main_texture_format());
    let Some(render_pipeline) = pipelines.get_render_pipeline(id) else {
        return;
    };
    if look.tonemap == 0 && look.grain == 0.0 {
        return;
    }
    let textures = [target.main_texture_view(), target.main_texture_other_view()];
    if cache.buffer != Some(buffer.id()) {
        cache.textures = [None, None];
        cache.buffer = Some(buffer.id());
    }
    for (cached, texture) in cache.textures.iter_mut().zip(textures) {
        if !cached.as_ref().is_some_and(|(id, _)| *id == texture.id()) {
            *cached = Some((
                texture.id(),
                context.render_device().create_bind_group(
                    "flanders_colour_grade",
                    &pipelines.get_bind_group_layout(&pipeline.layout),
                    &BindGroupEntries::sequential((texture, binding.clone())),
                ),
            ));
        }
    }
    let Some((_, group)) = &cache.textures[0] else {
        return;
    };
    let output = target.post_process_write();
    let mut pass = context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("flanders_colour_grade"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: output.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            ..default()
        });
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, group, &[index.index()]);
    pass.draw(0..3, 0..1);
}
