//! Draws what is solid and what is see-through in one go.
//!
//! Bevy has a pass for each. With smoothed edges, each of them ends with bringing the samples of the whole picture
//! together. Only effects that use the picture of the solid things need that in between, and Low and Medium have none.

use bevy::{
    camera::{MainPassResolutionOverride, Viewport},
    core_pipeline::{
        Core3dSystems,
        core_3d::{
            AlphaMask3d, Opaque3d, Transparent3d, main_opaque_pass_3d, main_transparent_pass_3d,
        },
        oit::OrderIndependentTransparencySettings,
        schedule::Core3d,
        skybox::SkyboxPipelineId,
    },
    pbr::{ExtractedAtmosphere, Transmissive3d},
    prelude::*,
    render::{
        RenderApp,
        camera::ExtractedCamera,
        diagnostic::RecordDiagnostics,
        render_phase::{
            BinnedRenderPhase, SortedRenderPhase, ViewBinnedRenderPhases, ViewSortedRenderPhases,
        },
        render_resource::{RenderPassDescriptor, StoreOp},
        renderer::{RenderContext, ViewQuery},
        view::{ExtractedView, RetainedViewEntity, ViewDepthStencilTexture, ViewTarget},
    },
};

pub(crate) struct OnePassPlugin;

impl Plugin for OnePassPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app.init_resource::<Done>().add_systems(
            Core3d,
            (
                draw.pipe(set_aside).before(main_opaque_pass_3d),
                put_back.after(main_transparent_pass_3d),
            )
                // After the graphics card has worked out what is in view.
                .in_set(Core3dSystems::MainPass),
        );
    }
}

/// What has been drawn already. Bevy's own passes skip a view that has no list of things to draw, so its lists are kept
/// here until those are over.
#[derive(Resource, Default)]
struct Done {
    view: Option<RetainedViewEntity>,
    solid: Option<BinnedRenderPhase<Opaque3d>>,
    clear: Option<SortedRenderPhase<Transparent3d>>,
}

type Plain = (
    Without<ExtractedAtmosphere>,
    Without<OrderIndependentTransparencySettings>,
    Without<SkyboxPipelineId>,
);

fn draw(
    world: &World,
    view: ViewQuery<
        (
            &ExtractedCamera,
            &ExtractedView,
            &ViewTarget,
            &ViewDepthStencilTexture,
            &Msaa,
            Option<&MainPassResolutionOverride>,
        ),
        Plain,
    >,
    solid: Res<ViewBinnedRenderPhases<Opaque3d>>,
    cut_out: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    glass: Res<ViewSortedRenderPhases<Transmissive3d>>,
    clear: Res<ViewSortedRenderPhases<Transparent3d>>,
    mut context: RenderContext,
) -> Option<RetainedViewEntity> {
    let entity = view.entity();
    let (camera, extracted, target, depth, msaa, scaled) = view.into_inner();
    let id = extracted.retained_view_entity;
    let (Some(solid), Some(cut_out), Some(clear)) = (solid.get(&id), cut_out.get(&id), clear.get(&id)) else {
        return None;
    };
    if msaa.samples() == 1 || clear.items.is_empty() || glass.get(&id).is_some_and(|glass| !glass.items.is_empty()) {
        return None;
    }
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let colours = [Some(target.get_color_attachment())];
    let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("flanders_one_pass"),
        color_attachments: &colours,
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    let span = diagnostics.pass_span(&mut pass, "main_opaque_pass_3d");
    if let Some(viewport) = Viewport::from_viewport_and_override(camera.viewport.as_ref(), scaled) {
        pass.set_camera_viewport(&viewport);
    }
    let drawn = solid
        .render(&mut pass, world, entity)
        .and_then(|()| cut_out.render(&mut pass, world, entity))
        .and_then(|()| clear.render(&mut pass, world, entity));
    if let Err(error) = drawn {
        error!("The village was not drawn completely: {error:?}");
    }
    span.end(&mut pass);
    Some(id)
}

fn set_aside(
    In(drawn): In<Option<RetainedViewEntity>>,
    mut solid: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    mut clear: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut done: ResMut<Done>,
) {
    let Some(view) = drawn else { return };
    *done = Done {
        view: Some(view),
        solid: solid.remove(&view),
        clear: clear.remove(&view),
    };
}

fn put_back(
    mut solid: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    mut clear: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut done: ResMut<Done>,
) {
    let Some(view) = done.view.take() else { return };
    if let Some(all) = done.solid.take() {
        solid.insert(view, all);
    }
    if let Some(all) = done.clear.take() {
        clear.insert(view, all);
    }
}
