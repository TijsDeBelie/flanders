//! Render the world at a smaller resolution while leaving the game camera and UI at window size.
use bevy::{
    asset::embedded_asset,
    camera::MainPassResolutionOverride,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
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
    colour_grade::SceneExposure, graphics::Quality, photo::Photo, renderer_options::RendererOptions, ultra_render::Capabilities,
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
            .add_systems(Render, tell.after(RenderSystems::ExtractCommands).before(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                upscale
                    .after(Core3dSystems::MainPass)
                    .before(Core3dSystems::EarlyPostProcess)
                    .before(Core3dSystems::PostProcess),
            );
    }
}

#[derive(Resource, Default)]
struct AdaptiveScale {
    percent: Option<u8>,
    ceiling: u8,
    elapsed: f32,
    times: Vec<f32>,
    trial: Trial,
}

/// A screen that shows 60 frames a second makes a frame that was ready early wait as long as one that was only just
/// ready, so whether there is room for a sharper picture shows only by trying. After each failure the next try comes
/// later.
#[derive(Default)]
struct Trial {
    /// The size that was fine before the try that is going on.
    from: Option<u8>,
    good: u32,
    failures: u32,
}

const PERIOD: f32 = 2.0;
/// Frame time of 60 frames a second, in milliseconds.
const SMOOTH: f32 = 1000.0 / 60.0;
/// For the sake of 60 frames a second the picture gets no coarser than this; only a really slow game goes further.
const FINE: u8 = 75;
const COARSEST: u8 = 50;

fn adjust_scale(
    prefs: Res<crate::settings::Prefs>,
    options: Res<RendererOptions>,
    graphics: Res<crate::scene::Graphics>,
    transition: Res<crate::graphics::QualityTransition>,
    photo: Res<Photo>,
    benchmark: Option<Res<crate::camera::Benchmark>>,
    window: Single<&Window>,
    (time, resting): (Res<Time<Real>>, Res<crate::settings::Resting>),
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
    if resting.spaced || delta <= 0.0 || delta > 0.75 {
        return;
    }
    scale.elapsed += delta;
    scale.times.push(delta * 1000.0);
    if scale.elapsed < PERIOD {
        return;
    }
    let ms = usual(&mut scale.times);
    let current = scale.percent.unwrap_or(ceiling);
    let cap_ms = prefs.frame_limit().interval().map_or(0.0, |time| time.as_secs_f32() * 1000.0);
    let next = scale.trial.next(current, ceiling, ms, cap_ms);
    scale.percent = (next < ceiling).then_some(next);
    scale.elapsed = 0.0;
    scale.times.clear();
}

/// The average frame time, without the few longest: one hitch is no reason for a coarser picture.
fn usual(times: &mut [f32]) -> f32 {
    times.sort_by(f32::total_cmp);
    let kept = times.len() - times.len() / 25;
    times[..kept].iter().sum::<f32>() / kept.max(1) as f32
}

impl Trial {
    fn next(&mut self, current: u8, ceiling: u8, ms: f32, cap_ms: f32) -> u8 {
        let goal = SMOOTH.max(cap_ms);
        if ms > goal * 1.75 {
            *self = Self::default();
            return current.saturating_sub(10).max(COARSEST);
        }
        if ms > goal * 1.06 {
            self.good = 0;
            if let Some(from) = self.from.take() {
                self.failures = (self.failures + 1).min(5);
                return from;
            }
            return if current > FINE {
                current.saturating_sub(5).max(FINE)
            } else {
                current
            };
        }
        self.from = None;
        self.good += 1;
        // Without a limit by the screen the room can be seen; else 6 seconds of patience, up to 3 minutes.
        let patience = if ms < goal * 0.8 { 1 } else { 3 << self.failures };
        if current >= ceiling || self.good < patience {
            return current.min(ceiling);
        }
        self.good = 0;
        self.from = Some(current);
        current.saturating_add(5).min(ceiling)
    }
}

#[derive(Component)]
struct ScaledView {
    /// Made larger where the colours are graded, in the same go. On Ultra other steps need the large picture before that.
    with_the_colours: bool,
}

/// Tells the last step how many pixels were drawn.
fn tell(mut views: Query<(&mut SceneExposure, Option<(&ScaledView, &MainPassResolutionOverride)>)>) {
    for (mut look, scaled) in &mut views {
        look.drawn = match scaled {
            Some((ScaledView { with_the_colours: true }, size)) => size.as_vec2().extend(0.0).extend(0.0),
            _ => Vec4::ZERO,
        };
    }
}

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
            commands.entity(entity).insert((
                ScaledView { with_the_colours: **quality != Quality::Ultra },
                MainPassResolutionOverride(size * scale / 100),
            ));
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
    formats: crate::picture_format::Pipelines,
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
    let formats = crate::picture_format::Pipelines::new(|format| cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("flanders_render_scale".into()),
        layout: vec![layout.clone()],
        vertex: vertex.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: server.load("embedded://flanders_bevy/render_scale.wesl"),
            targets: vec![Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    }));
    commands.insert_resource(ScalePipeline { layout, formats });
}

fn upscale(
    view: ViewQuery<(&ViewTarget, &MainPassResolutionOverride, &ScaledView)>,
    pipeline: Res<ScalePipeline>,
    cache: Res<PipelineCache>,
    queue: Res<RenderQueue>,
    mut context: RenderContext,
    mut size_uniform: Local<UniformBuffer<UVec2>>,
) {
    let (target, size, scaled) = view.into_inner();
    if scaled.with_the_colours {
        return;
    }
    let id = pipeline.formats.of(target.main_texture_format());
    let Some(pso) = cache.get_render_pipeline(id) else {
        return;
    };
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
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(context.command_encoder(), "render_scale");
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
    drop(pass);
    span.end(context.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_step_knows_how_many_pixels_were_drawn() {
        let mut app = App::new();
        app.add_systems(Update, tell);
        let size = UVec2::new(1440, 900);
        let look = SceneExposure::from_night(0.0);
        let whole = app.world_mut().spawn(look).id();
        let [together, apart] = [true, false].map(|with_the_colours| {
            app.world_mut().spawn((look, ScaledView { with_the_colours }, MainPassResolutionOverride(size))).id()
        });
        app.update();
        let drawn = |app: &App, view| app.world().get::<SceneExposure>(view).unwrap().drawn;
        assert_eq!(drawn(&app, whole), Vec4::ZERO);
        assert_eq!(drawn(&app, together), Vec4::new(1440.0, 900.0, 0.0, 0.0));
        assert_eq!(drawn(&app, apart), Vec4::ZERO, "Ultra makes it larger before the colours");
        app.world_mut().entity_mut(together).remove::<ScaledView>();
        app.update();
        assert_eq!(drawn(&app, together), Vec4::ZERO);
    }

    #[test]
    fn adaptive_scale_goes_for_sixty_and_respects_the_limits() {
        let next = |current, ms, cap| Trial::default().next(current, 90, ms, cap);
        assert_eq!(next(80, 50.0, 0.0), 70);
        assert_eq!(next(50, 50.0, 0.0), 50);
        // Not quite 60: small steps, and not too coarse for it.
        assert_eq!(next(90, 20.0, 0.0), 85);
        assert_eq!(next(75, 20.0, 0.0), 75);
        assert_eq!(next(60, 24.0, 0.0), 60);
        assert_eq!(next(88, 11.0, 0.0), 90);
        assert_eq!(next(80, 16.7, 0.0), 80);
        // A limit of 30 frames a second is no lack of speed.
        assert_eq!(next(90, 33.6, 33.3), 90);
        assert_eq!(next(80, 60.0, 33.3), 70);
    }

    #[test]
    fn a_failed_try_goes_back_and_waits_longer() {
        let mut trial = Trial::default();
        let wait = |trial: &mut Trial| {
            let mut count = 0;
            while trial.next(80, 100, 16.7, 0.0) == 80 {
                count += 1;
            }
            assert_eq!(trial.next(85, 100, 19.0, 0.0), 80);
            count
        };
        let waits = [0; 7].map(|_| wait(&mut trial));
        assert_eq!(waits[..3], [2, 5, 11]);
        assert_eq!(waits[5], waits[6]);
        // One that works stays.
        while trial.next(80, 100, 16.7, 0.0) == 80 {}
        assert_eq!(trial.next(85, 100, 16.7, 0.0), 85);
        assert_eq!(trial.next(85, 100, 19.0, 0.0), 80);
    }

    #[test]
    fn a_single_hitch_does_not_count() {
        let mut times = vec![16.7; 119];
        times.push(400.0);
        assert!(usual(&mut times) < 17.0);
        for time in &mut times[..12] {
            *time = 33.4;
        }
        assert!(usual(&mut times) > SMOOTH * 1.06);
    }
}
