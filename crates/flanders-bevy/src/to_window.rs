//! Draws the graded village and the panels over it straight into the window.
//!
//! Bevy grades into a picture of its own, draws the panels on that, and copies the whole of it to the window in the
//! end. Where nothing else needs the graded picture, on Low and Medium, that copy only costs time.

use bevy::{
    core_pipeline::{
        Core3dSystems,
        schedule::Core3d,
        upscaling::{ViewUpscalingPipeline, upscaling},
    },
    anti_alias::{contrast_adaptive_sharpening::ContrastAdaptiveSharpening, smaa::Smaa, taa::TemporalAntiAliasing},
    camera::NormalizedRenderTarget,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        camera::ExtractedCamera,
        diagnostic::RecordDiagnostics,
        render_phase::{SortedRenderPhase, ViewSortedRenderPhases},
        render_resource::{CachedRenderPipelineId, PipelineCache, RenderPassDescriptor, TextureFormat},
        renderer::{RenderContext, ViewQuery},
        sync_world::{MainEntity, RenderEntity},
        view::{ExtractedView, ExtractedWindow, RetainedViewEntity, ViewTarget},
    },
    ui_render::{TransparentUi, UiCameraView, UiViewTarget, ui_pass},
};

use crate::colour_grade::{Pipeline, SceneExposure};

pub(crate) struct ToWindowPlugin;

impl Plugin for ToWindowPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<Fitting>()
            .init_resource::<Straight>()
            .init_resource::<Panels>()
            .add_systems(ExtractSchedule, fitting)
            .add_systems(
                Render,
                (
                    choose
                        .after(RenderSystems::ExtractCommands)
                        // The pipelines for the panels are picked after this.
                        .before(RenderSystems::PrepareAssets),
                    no_copy
                        .after(RenderSystems::Prepare)
                        .before(RenderSystems::Render),
                ),
            )
            .add_systems(
                Core3d,
                (
                    draw_panels
                        .pipe(set_aside)
                        .after(Core3dSystems::PostProcess)
                        .before(ui_pass),
                    put_back.after(ui_pass).before(upscaling),
                ),
            );
    }
}

/// The camera whose picture nothing changes any more once it is graded.
#[derive(Resource, Default)]
struct Fitting(Option<Entity>);

/// The camera that draws into the window itself this frame, and what grades its picture for that.
#[derive(Resource, Default)]
pub(crate) struct Straight(Option<(Entity, CachedRenderPipelineId)>);

impl Straight {
    pub(crate) fn of(&self, view: Entity) -> Option<CachedRenderPipelineId> {
        self.0.filter(|(camera, _)| *camera == view).map(|(_, pipeline)| pipeline)
    }
}

type Finished = (Without<Smaa>, Without<TemporalAntiAliasing>, Without<ContrastAdaptiveSharpening>);

fn fitting(
    cameras: Extract<Query<(RenderEntity, &Camera, &SceneExposure), Finished>>,
    mut fitting: ResMut<Fitting>,
) {
    fitting.0 = cameras
        .iter()
        .find(|(_, camera, look)| camera.is_active && camera.viewport.is_none() && look.tonemap != 0)
        .map(|(camera, ..)| camera);
}

fn choose(
    fitting: Res<Fitting>,
    grading: Option<Res<Pipeline>>,
    pipelines: Res<PipelineCache>,
    cameras: Query<&ExtractedCamera>,
    windows: Query<(MainEntity, &ExtractedWindow)>,
    mut panels: Query<(&mut ExtractedView, &UiViewTarget)>,
    mut straight: ResMut<Straight>,
    mut made: Local<Option<(TextureFormat, CachedRenderPipelineId)>>,
) {
    straight.0 = None;
    let (Some(camera), Some(grading)) = (fitting.0, grading) else {
        return;
    };
    let Some(NormalizedRenderTarget::Window(window)) =
        cameras.get(camera).ok().and_then(|camera| camera.target.as_ref())
    else {
        return;
    };
    let Some(format) = windows
        .iter()
        .find(|(entity, _)| *entity == window.entity())
        .and_then(|(_, window)| window.swap_chain_texture_view_format)
    else {
        return;
    };
    let (_, pipeline) = *match &mut *made {
        Some(made) if made.0 == format => made,
        made => made.insert((format, grading.for_format(&pipelines, format))),
    };
    // (until it is ready the picture goes the long way)
    if pipelines.get_render_pipeline(pipeline).is_none() {
        return;
    }
    for (mut view, target) in &mut panels {
        if target.0 == camera {
            view.target_format = format;
        }
    }
    straight.0 = Some((camera, pipeline));
}

/// Without this Bevy does not copy; it puts it back every frame.
fn no_copy(mut commands: Commands, straight: Res<Straight>) {
    if let Some((camera, _)) = straight.0 {
        commands.entity(camera).try_remove::<ViewUpscalingPipeline>();
    }
}

/// The panels while Bevy's own pass for them runs, which has nothing to draw then.
#[derive(Resource, Default)]
struct Panels(Option<(RetainedViewEntity, SortedRenderPhase<TransparentUi>)>);

fn draw_panels(
    world: &World,
    view: ViewQuery<(&UiCameraView, &ViewTarget)>,
    straight: Res<Straight>,
    views: Query<&ExtractedView>,
    phases: Res<ViewSortedRenderPhases<TransparentUi>>,
    mut context: RenderContext,
) -> Option<RetainedViewEntity> {
    straight.of(view.entity())?;
    let (panels, target) = view.into_inner();
    let id = views.get(panels.0).ok()?.retained_view_entity;
    let phase = phases.get(&id)?;
    let window = target.out_texture_color_attachment(None);
    if window.is_none() || phase.items.is_empty() {
        return Some(id);
    }
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("flanders_panels"),
        color_attachments: &[window],
        ..default()
    });
    let span = diagnostics.pass_span(&mut pass, "ui");
    if let Err(error) = phase.render(&mut pass, world, panels.0) {
        error!("The panels were not drawn completely: {error:?}");
    }
    span.end(&mut pass);
    Some(id)
}

fn set_aside(
    In(drawn): In<Option<RetainedViewEntity>>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
    mut panels: ResMut<Panels>,
) {
    if let Some(view) = drawn {
        panels.0 = phases.remove(&view).map(|phase| (view, phase));
    }
}

fn put_back(mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>, mut panels: ResMut<Panels>) {
    if let Some((view, phase)) = panels.0.take() {
        phases.insert(view, phase);
    }
}
