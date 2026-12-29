//! The last step for the picture: the colours, the darker edges, and below Ultra also smoothing the stairs along edges and
//! making a picture larger that was drawn with fewer pixels. One go over the whole screen costs an integrated graphics
//! card about as much as any other, so what can be done together is.

use bevy::{
    anti_alias::{contrast_adaptive_sharpening::cas, fxaa::fxaa, smaa::smaa},
    asset::embedded_asset,
    core_pipeline::tonemapping::tonemapping,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    ecs::{schedule::ScheduleConfigs, system::ScheduleSystem},
    post_process::effect_stack::Vignette,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{sampler, texture_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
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
    /// Whether the stairs along edges are smoothed in the same go, for a picture with one sample a pixel.
    pub(crate) smooth_edges: u32,
    /// From `Edges`: how strong, how wide the clear middle, and how soft; and the colour.
    pub(crate) edges: Vec4,
    pub(crate) edge_colour: Vec4,
    /// How many pixels were drawn, for a picture that is made larger in the same go; zero where all of them were.
    pub(crate) drawn: Vec4,
}

/// The darker edges of the picture. Bevy's `Vignette` draws the whole screen once more for them; where the colours are
/// graded here anyway, that does both in one go.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct Edges {
    pub intensity: f32,
    pub radius: f32,
    pub smoothness: f32,
    pub colour: Color,
}

impl Default for Edges {
    /// The browser's warm vignette (style.css `.vignette`).
    fn default() -> Self {
        Self { intensity: 0.34, radius: 0.85, smoothness: 1.5, colour: Color::srgb_u8(38, 27, 12) }
    }
}

fn shade_edges(
    mut commands: Commands,
    mut cameras: Query<(Entity, &Edges, Option<&mut SceneExposure>, Option<&mut Vignette>)>,
) {
    for (camera, edges, look, bevys) in &mut cameras {
        let own = look.as_ref().is_some_and(|look| look.tonemap != 0);
        let Edges { intensity, radius, smoothness, colour } = *edges;
        if let Some(mut look) = look {
            let strength = if own { intensity } else { 0.0 };
            let (shape, tint) = (Vec4::new(strength, radius, smoothness, 0.0), colour.to_srgba().to_vec4());
            if (look.edges, look.edge_colour) != (shape, tint) {
                (look.edges, look.edge_colour) = (shape, tint);
            }
        }
        match bevys {
            Some(_) if own => _ = commands.entity(camera).remove::<Vignette>(),
            Some(mut vignette) => {
                if (vignette.intensity, vignette.radius, vignette.smoothness, vignette.color)
                    != (intensity, radius, smoothness, colour)
                {
                    *vignette = Vignette { intensity, radius, smoothness, color: colour, ..default() };
                }
            }
            None if !own => {
                commands.entity(camera).insert(Vignette { intensity, radius, smoothness, color: colour, ..default() });
            }
            None => {}
        }
    }
}

impl SceneExposure {
    pub fn from_night(night: f32) -> Self {
        Self {
            multiplier: 0.92 + 0.35 * night,
            grain: 0.0,
            tonemap: 1,
            smooth_edges: 0,
            edges: Vec4::ZERO,
            edge_colour: Vec4::ZERO,
            drawn: Vec4::ZERO,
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
        ))
        .add_systems(PostUpdate, shade_edges);
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_systems(RenderStartup, prepare)
                .add_systems(Core3d, in_order());
        }
    }
}

/// After bloom and depth of field, on the HDR image, and before what smooths and sharpens the graded one. Each of these
/// reads one of the camera's two pictures, writes the other and swaps them. Two at the same moment read and write the
/// same picture, and then the graphics card ends the game.
fn in_order() -> ScheduleConfigs<ScheduleSystem> {
    grade
        .after(tonemapping)
        .before(fxaa)
        .before(smaa)
        .before(cas)
        .in_set(Core3dSystems::PostProcess)
}

#[derive(Resource)]
pub(crate) struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    formats: crate::picture_format::Pipelines,
    template: RenderPipelineDescriptor,
    sampler: Sampler,
}

impl Pipeline {
    pub(crate) fn for_format(&self, pipelines: &PipelineCache, format: TextureFormat) -> CachedRenderPipelineId {
        pipelines.queue_render_pipeline(with_format(&self.template, format))
    }
}

fn with_format(template: &RenderPipelineDescriptor, format: TextureFormat) -> RenderPipelineDescriptor {
    let mut descriptor = template.clone();
    if let Some(fragment) = &mut descriptor.fragment {
        fragment.targets = vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })];
    }
    descriptor
}

fn prepare(
    mut commands: Commands,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
    pipelines: Res<PipelineCache>,
    device: Res<RenderDevice>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "flanders_colour_grade",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                uniform_buffer::<SceneExposure>(true),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let template = RenderPipelineDescriptor {
        label: Some("flanders_colour_grade".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load("embedded://flanders_bevy/colour_grade.wesl"),
            ..default()
        }),
        ..default()
    };
    let formats = crate::picture_format::Pipelines::new(|format| {
        pipelines.queue_render_pipeline(with_format(&template, format))
    });
    let sampler = device.create_sampler(&SamplerDescriptor {
        label: Some("flanders_colour_grade"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(Pipeline { layout, formats, template, sampler });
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
    straight: Res<crate::to_window::Straight>,
    mut cache: Local<CachedBindings>,
    mut context: RenderContext,
) {
    let uniforms = settings.uniforms();
    let (Some(buffer), Some(binding)) = (uniforms.buffer(), uniforms.binding()) else {
        return;
    };
    let straight = straight.of(view.entity());
    let (target, index, look) = view.into_inner();
    let id = straight.unwrap_or_else(|| pipeline.formats.of(target.main_texture_format()));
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
                    &BindGroupEntries::sequential((texture, binding.clone(), &pipeline.sampler)),
                ),
            ));
        }
    }
    let Some((_, group)) = &cache.textures[0] else {
        return;
    };
    let attachment = if straight.is_some() {
        target.out_texture_color_attachment(None)
    } else {
        Some(RenderPassColorAttachment {
            view: target.post_process_write().destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })
    };
    if attachment.is_none() {
        return;
    }
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(context.command_encoder(), "colour_grade");
    let mut pass = context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("flanders_colour_grade"),
            color_attachments: &[attachment],
            ..default()
        });
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, group, &[index.index()]);
    pass.draw(0..3, 0..1);
    drop(pass);
    span.end(context.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::schedule::{IntoSystemSet, NodeId};

    #[test]
    fn smoothing_and_sharpening_wait_for_the_colours() {
        let mut schedule = Core3d::base_schedule();
        schedule.add_systems(in_order());
        let graph = schedule.graph();
        let (grade, ..) = graph.systems.iter().next().unwrap();
        for (name, step) in [
            ("fxaa", fxaa.into_system_set().intern()),
            ("smaa", smaa.into_system_set().intern()),
            ("cas", cas.into_system_set().intern()),
        ] {
            let step = graph.system_sets.get_key(step).expect(name);
            assert!(
                graph.dependency().contains_edge(NodeId::System(grade), NodeId::Set(step)),
                "{name} may swap the pictures while the colours are being graded"
            );
        }
    }
}
