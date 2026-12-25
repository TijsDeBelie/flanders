//! Leaves out the part of the village that lies behind an opaque panel.
//!
//! The Build panel alone covers a fifth of the screen, and what is behind it costs as much as what is seen. Before
//! anything is drawn, the depth of those areas is set to the nearest there is, so nothing drawn there gets any further.

use bevy::{
    asset::embedded_asset,
    camera::MainPassResolutionOverride,
    core_pipeline::{
        Core3dSystems,
        core_3d::CORE_3D_DEPTH_FORMAT,
        schedule::Core3d,
    },
    platform::collections::HashMap,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::{binding_types::uniform_buffer, *},
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::ViewDepthStencilTexture,
    },
    ui::{CalculatedClip, UiGlobalTransform, UiSystems},
    window::PrimaryWindow,
};

use crate::graphics::Quality;

const AREAS: usize = 4;
/// The least part of the window that is worth it.
const LEAST: f32 = 0.02;

/// Opaque parts of the interface, in clip space: left, bottom, right, top.
#[derive(Resource, Default, Clone, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
struct Covered(Vec<Vec4>);

pub(crate) struct CoveredPlugin;

impl Plugin for CoveredPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "covered.wesl");
        app.init_resource::<Covered>()
            .add_plugins(ExtractResourcePlugin::<Covered>::default())
            .add_systems(PostUpdate, find.after(UiSystems::PostLayout));
        app.sub_app_mut(RenderApp)
            .add_systems(RenderStartup, start)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                block
                    .after(Core3dSystems::Prepass)
                    .before(Core3dSystems::MainPass),
            );
    }
}

fn find(
    quality: Res<Quality>,
    window: Query<&Window, With<PrimaryWindow>>,
    // What scrolls inside a panel is behind the panel's own edge at most, so the panel itself is enough.
    nodes: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &BackgroundColor,
            &InheritedVisibility,
        ),
        Without<CalculatedClip>,
    >,
    mut covered: ResMut<Covered>,
) {
    let mut found = Vec::new();
    // High and Ultra measure depths first, for effects that look beyond the edge of a panel.
    if let Ok(window) = window.single()
        && !quality.enhanced()
    {
        let size = window.physical_size().as_vec2();
        for (node, at, colour, visible) in &nodes {
            if !visible.get()
                || colour.0.alpha() < 1.0
                || node.size.x * node.size.y < LEAST * size.x * size.y
                || at.matrix2 != Mat2::IDENTITY
            {
                continue;
            }
            // Rounded corners let the village through.
            let corners = node.border_radius;
            let round = [corners.top_left, corners.top_right, corners.bottom_right, corners.bottom_left]
                .into_iter()
                .map(|corner| corner.max_element())
                .fold(0.0, f32::max);
            let area = Rect::from_center_size(at.translation, node.size)
                .inflate(-(round.ceil() + 1.0))
                .intersect(Rect::from_corners(Vec2::ZERO, size));
            if area.width() * area.height() >= LEAST * size.x * size.y {
                found.push((area.width() * area.height(), clip_space(area, size)));
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.truncate(AREAS);
    }
    covered.set_if_neq(Covered(found.into_iter().map(|(_, area)| area).collect()));
}

fn clip_space(area: Rect, size: Vec2) -> Vec4 {
    let place = |at: Vec2| Vec2::new(at.x / size.x * 2.0 - 1.0, 1.0 - at.y / size.y * 2.0);
    let (upper, lower) = (place(area.min), place(area.max));
    Vec4::new(upper.x, lower.y, lower.x, upper.y)
}

#[derive(Resource)]
struct Blocker {
    layout: BindGroupLayoutDescriptor,
    shader: Handle<Shader>,
    pipelines: HashMap<u32, CachedRenderPipelineId>,
    areas: UniformBuffer<[Vec4; AREAS]>,
}

fn start(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(Blocker {
        layout: BindGroupLayoutDescriptor::new(
            "flanders_covered",
            &BindGroupLayoutEntries::single(
                ShaderStages::VERTEX,
                uniform_buffer::<[Vec4; AREAS]>(false),
            ),
        ),
        shader: server.load("embedded://flanders_bevy/covered.wesl"),
        pipelines: HashMap::new(),
        areas: UniformBuffer::default(),
    });
}

fn prepare(
    covered: Option<Res<Covered>>,
    mut blocker: ResMut<Blocker>,
    views: Query<&Msaa, With<ViewDepthStencilTexture>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let Some(covered) = covered.filter(|covered| !covered.0.is_empty()) else {
        return;
    };
    let mut areas = [Vec4::ZERO; AREAS];
    for (slot, area) in areas.iter_mut().zip(&covered.0) {
        *slot = *area;
    }
    blocker.areas.set(areas);
    blocker.areas.write_buffer(&device, &queue);
    for msaa in &views {
        let samples = msaa.samples();
        if blocker.pipelines.contains_key(&samples) {
            continue;
        }
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("flanders_covered".into()),
            layout: vec![blocker.layout.clone()],
            vertex: VertexState {
                shader: blocker.shader.clone(),
                ..default()
            },
            depth_stencil: Some(DepthStencilState {
                format: CORE_3D_DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Always),
                stencil: default(),
                bias: default(),
            }),
            multisample: MultisampleState {
                count: samples,
                ..default()
            },
            ..default()
        });
        blocker.pipelines.insert(samples, id);
    }
}

fn block(
    view: ViewQuery<(
        &ViewDepthStencilTexture,
        &Msaa,
        Option<&MainPassResolutionOverride>,
    )>,
    covered: Option<Res<Covered>>,
    blocker: Res<Blocker>,
    cache: Res<PipelineCache>,
    mut context: RenderContext,
) {
    let (depth, msaa, scaled) = view.into_inner();
    let Some(covered) = covered.filter(|covered| !covered.0.is_empty()) else {
        return;
    };
    let (Some(pipeline), Some(areas)) = (
        blocker
            .pipelines
            .get(&msaa.samples())
            .and_then(|id| cache.get_render_pipeline(*id)),
        blocker.areas.binding(),
    ) else {
        return;
    };
    let bind = context.render_device().create_bind_group(
        "flanders_covered",
        &cache.get_bind_group_layout(&blocker.layout),
        &BindGroupEntries::single(areas),
    );
    let diagnostics = context.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(context.command_encoder(), "covered");
    let mut pass = context
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("flanders_covered"),
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
    if let Some(scaled) = scaled {
        pass.set_viewport(0.0, 0.0, scaled.0.x as f32, scaled.0.y as f32, 0.0, 1.0);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind, &[]);
    pass.draw(0..covered.0.len() as u32 * 6, 0..1);
    drop(pass);
    span.end(context.command_encoder());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_of_the_window_becomes_clip_space() {
        let size = Vec2::new(200.0, 100.0);
        let all = clip_space(Rect::from_corners(Vec2::ZERO, size), size);
        assert_eq!(all, Vec4::new(-1.0, -1.0, 1.0, 1.0));
        let right = clip_space(Rect::new(150.0, 25.0, 200.0, 100.0), size);
        assert_eq!(right, Vec4::new(0.5, -1.0, 1.0, 0.5));
    }

    #[test]
    fn only_large_opaque_and_visible_panels_count() {
        let mut app = App::new();
        app.insert_resource(Quality::Medium)
            .init_resource::<Covered>()
            .add_systems(Update, find);
        app.world_mut().spawn((
            Window {
                resolution: bevy::window::WindowResolution::new(1000, 500),
                ..default()
            },
            PrimaryWindow,
        ));
        let mut panel = |size: Vec2, colour: Color, visible: InheritedVisibility| {
            app.world_mut().spawn((
                Node::default(),
                ComputedNode { size, ..default() },
                UiGlobalTransform::from_xy(800.0, 250.0),
                BackgroundColor(colour),
                visible,
            ));
        };
        panel(Vec2::new(200.0, 400.0), Color::WHITE, InheritedVisibility::VISIBLE);
        panel(Vec2::new(300.0, 400.0), Color::srgba(1.0, 1.0, 1.0, 0.9), InheritedVisibility::VISIBLE);
        panel(Vec2::new(300.0, 400.0), Color::WHITE, InheritedVisibility::HIDDEN);
        panel(Vec2::new(30.0, 30.0), Color::WHITE, InheritedVisibility::VISIBLE);
        app.update();
        let covered = app.world().resource::<Covered>();
        assert_eq!(covered.0.len(), 1);
        assert!((covered.0[0].x - (701.0 / 500.0 - 1.0)).abs() < 1e-5);
        app.insert_resource(Quality::High);
        app.update();
        assert!(app.world().resource::<Covered>().0.is_empty());
    }
}
