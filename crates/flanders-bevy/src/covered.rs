//! Leaves out what lies behind an opaque panel or a building close by.
//!
//! The Build panel alone covers a fifth of the screen, and what is behind it costs as much as what is seen. Before
//! anything is drawn, the depth of those areas is set to the nearest there is, so nothing drawn there gets any further.
//! Somebody who walks along a wall has the whole village behind it: the few buildings that fill the view give their
//! depth first too.

use bevy::{
    asset::embedded_asset,
    camera::{
        MainPassResolutionOverride,
        primitives::{Aabb, Frustum, Sphere},
        visibility::{VisibilityRange, VisibilitySystems},
    },
    core_pipeline::{
        Core3dSystems,
        core_3d::CORE_3D_DEPTH_FORMAT,
        prepass::DepthPrepass,
        schedule::Core3d,
    },
    mesh::MeshVertexBufferLayoutRef,
    platform::collections::HashMap,
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        mesh::{RenderMesh, RenderMeshBufferInfo, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_resource::{binding_types::uniform_buffer, *},
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{ExtractedView, ViewDepthStencilTexture},
    },
    ui::{CalculatedClip, UiGlobalTransform, UiSystems},
    window::PrimaryWindow,
};

use crate::{building_surfaces::BuildingMaterial, graphics::Quality};

const AREAS: usize = 4;
/// The least part of the window that is worth it.
const LEAST: f32 = 0.02;

/// Opaque parts of the interface, in clip space: left, bottom, right, top.
#[derive(Resource, Default, Clone, PartialEq, ExtractResource)]
#[extract_app(RenderApp)]
struct Covered(Vec<Vec4>);

/// The most buildings that give their depth first (as many as `covered.wesl` has room for), and the most corners they
/// have together: it must cost less than it saves.
const CLOSE: usize = 24;
const CORNERS: u32 = 120_000;
/// How large something must be, its radius against its distance, to hide enough behind it.
const LARGE: f32 = 0.5;

/// The shapes that fill the view of the village's camera, the largest first, and where they stand.
#[derive(Resource, Default, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct Close {
    camera: Option<Entity>,
    /// (and which side of their faces is not drawn: what shows nothing there may not hide anything either)
    shapes: Vec<(AssetId<Mesh>, Mat4, Option<Face>)>,
}

#[derive(ShaderType, Clone)]
struct Places {
    clip_from_world: Mat4,
    world_from_local: [Mat4; CLOSE],
}

impl Default for Places {
    fn default() -> Self {
        Self { clip_from_world: Mat4::IDENTITY, world_from_local: [Mat4::IDENTITY; CLOSE] }
    }
}

pub(crate) struct CoveredPlugin;

impl Plugin for CoveredPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "covered.wesl");
        app.init_resource::<Covered>()
            .init_resource::<Close>()
            .add_plugins((ExtractResourcePlugin::<Covered>::default(), ExtractResourcePlugin::<Close>::default()))
            .add_systems(
                PostUpdate,
                (find.after(UiSystems::PostLayout), find_close.after(VisibilitySystems::CheckVisibility)),
            );
        app.sub_app_mut(RenderApp)
            .add_systems(RenderStartup, start)
            .add_systems(Render, (prepare, prepare_close).in_set(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                block
                    .before(Core3dSystems::Prepass)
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
    // (Ultra has effects that look beyond the edge of a panel.)
    if let Ok(window) = window.single()
        && *quality != Quality::Ultra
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

fn find_close(
    camera: Option<Single<(Entity, &GlobalTransform, &Frustum, Has<DepthPrepass>), With<crate::camera::Orbit>>>,
    // (what fades in or out with its distance is not whole)
    parts: Query<
        (&ViewVisibility, &Mesh3d, &MeshMaterial3d<BuildingMaterial>, &GlobalTransform, &Aabb),
        (Without<VisibilityRange>, Without<crate::blocks::InBlock>),
    >,
    materials: Option<Res<Assets<BuildingMaterial>>>,
    mut close: ResMut<Close>,
) {
    let close = &mut *close;
    close.shapes.clear();
    close.camera = None;
    let (Some(camera), Some(materials)) = (camera, materials) else { return };
    let (camera, eye, frustum, prepass) = camera.into_inner();
    // (with a depth pass of its own everything is hidden like this already)
    if prepass {
        return;
    }
    close.camera = Some(camera);
    let eye = eye.translation_vec3a();
    let mut found: Vec<(f32, AssetId<Mesh>, Mat4, Option<Face>)> = parts
        .iter()
        .filter(|(visible, ..)| visible.get())
        .filter_map(|(_, mesh, material, place, bounds)| {
            let sphere = Sphere {
                center: place.affine().transform_point3a(bounds.center),
                radius: place.radius_vec3a(bounds.half_extents),
            };
            let large = sphere.radius / sphere.center.distance(eye).max(0.1);
            let shown = large > LARGE && frustum.intersects_sphere(&sphere, false);
            let base = &materials.get(&material.0).filter(|_| shown)?.base;
            (base.alpha_mode == AlphaMode::Opaque).then(|| (large, mesh.id(), place.to_matrix(), base.cull_mode))
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(CLOSE);
    close.shapes.extend(found.into_iter().map(|(_, mesh, place, side)| (mesh, place, side)));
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
    solids: HashMap<(u32, Option<Face>, MeshVertexBufferLayoutRef), Option<CachedRenderPipelineId>>,
    solid_layout: BindGroupLayoutDescriptor,
    places: UniformBuffer<Places>,
    /// What is drawn this time: the pipeline, the shape and its place in `places`.
    drawn: Vec<(CachedRenderPipelineId, AssetId<Mesh>, u32)>,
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
        solids: HashMap::new(),
        solid_layout: BindGroupLayoutDescriptor::new(
            "flanders_close",
            &BindGroupLayoutEntries::single(ShaderStages::VERTEX, uniform_buffer::<Places>(false)),
        ),
        places: UniformBuffer::default(),
        drawn: Vec::new(),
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
                entry_point: Some("vertex".into()),
                ..default()
            },
            depth_stencil: Some(depth(CompareFunction::Always)),
            multisample: MultisampleState {
                count: samples,
                ..default()
            },
            ..default()
        });
        blocker.pipelines.insert(samples, id);
    }
}

fn depth(compare: CompareFunction) -> DepthStencilState {
    DepthStencilState {
        format: CORE_3D_DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(compare),
        stencil: default(),
        bias: default(),
    }
}

/// Gives every shape close by its place and the pipeline that fits it.
fn prepare_close(
    close: Option<Res<Close>>,
    mut blocker: ResMut<Blocker>,
    views: Query<(&ExtractedView, &Msaa)>,
    meshes: Res<RenderAssets<RenderMesh>>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    let blocker = &mut *blocker;
    blocker.drawn.clear();
    let Some(close) = close.filter(|close| !close.shapes.is_empty()) else { return };
    let Some((view, msaa)) =
        views.iter().find(|(view, _)| Some(view.retained_view_entity.main_entity.id()) == close.camera)
    else {
        return;
    };
    let clip_from_world = view
        .clip_from_world
        .unwrap_or_else(|| view.clip_from_view * view.world_from_view.to_matrix().inverse());
    let mut places = Places { clip_from_world, ..default() };
    let mut corners = 0;
    for (at, (id, place, side)) in close.shapes.iter().enumerate() {
        let Some(mesh) = meshes.get(*id) else { continue };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList || corners + mesh.vertex_count > CORNERS {
            continue;
        }
        let pipeline = *blocker.solids.entry((msaa.samples(), *side, mesh.layout.clone())).or_insert_with(|| {
            let buffer = mesh.layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0)]).ok()?;
            (buffer.attributes[0].format == VertexFormat::Float32x3).then(|| {
                cache.queue_render_pipeline(RenderPipelineDescriptor {
                    label: Some("flanders_close".into()),
                    layout: vec![blocker.solid_layout.clone()],
                    vertex: VertexState {
                        shader: blocker.shader.clone(),
                        entry_point: Some("solid".into()),
                        buffers: vec![buffer],
                        ..default()
                    },
                    // (a larger depth is nearer)
                    depth_stencil: Some(depth(CompareFunction::GreaterEqual)),
                    primitive: PrimitiveState { cull_mode: *side, ..default() },
                    multisample: MultisampleState { count: msaa.samples(), ..default() },
                    ..default()
                })
            })
        });
        let Some(pipeline) = pipeline else { continue };
        corners += mesh.vertex_count;
        places.world_from_local[at] = *place;
        blocker.drawn.push((pipeline, *id, at as u32));
    }
    if !blocker.drawn.is_empty() {
        blocker.places.set(places);
        blocker.places.write_buffer(&device, &queue);
    }
}

fn block(
    view: ViewQuery<(
        &ViewDepthStencilTexture,
        &Msaa,
        Option<&MainPassResolutionOverride>,
        &ExtractedView,
    )>,
    (covered, close): (Option<Res<Covered>>, Option<Res<Close>>),
    blocker: Res<Blocker>,
    cache: Res<PipelineCache>,
    (meshes, allocator): (Res<RenderAssets<RenderMesh>>, Res<MeshAllocator>),
    mut context: RenderContext,
) {
    let (depth, msaa, scaled, view) = view.into_inner();
    let device = context.render_device().clone();
    let panels = covered.filter(|covered| !covered.0.is_empty()).and_then(|covered| {
        let pipeline = cache.get_render_pipeline(*blocker.pipelines.get(&msaa.samples())?)?;
        let bind = device.create_bind_group(
            "flanders_covered",
            &cache.get_bind_group_layout(&blocker.layout),
            &BindGroupEntries::single(blocker.areas.binding()?),
        );
        Some((pipeline, bind, covered.0.len() as u32 * 6))
    });
    let village = close.is_some_and(|close| close.camera == Some(view.retained_view_entity.main_entity.id()));
    let solids = (village && !blocker.drawn.is_empty()).then(|| blocker.places.binding()).flatten().map(|places| {
        device.create_bind_group(
            "flanders_close",
            &cache.get_bind_group_layout(&blocker.solid_layout),
            &BindGroupEntries::single(places),
        )
    });
    if panels.is_none() && solids.is_none() {
        return;
    }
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
    if let Some((pipeline, bind, corners)) = &panels {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &**bind, &[]);
        pass.draw(0..*corners, 0..1);
    }
    if let Some(bind) = &solids {
        for (pipeline, id, at) in &blocker.drawn {
            let (Some(pipeline), Some(mesh), Some(corners)) =
                (cache.get_render_pipeline(*pipeline), meshes.get(*id), allocator.mesh_vertex_slice(id))
            else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &**bind, &[]);
            pass.set_vertex_buffer(0, *corners.buffer.slice(..));
            match mesh.buffer_info {
                RenderMeshBufferInfo::Indexed { count, index_format } => {
                    let Some(index) = allocator.mesh_index_slice(id) else { continue };
                    pass.set_index_buffer(*index.buffer.slice(..), index_format);
                    let first = index.range.start;
                    pass.draw_indexed(first..first + count, corners.range.start as i32, *at..*at + 1);
                }
                RenderMeshBufferInfo::NonIndexed => pass.draw(corners.range.clone(), *at..*at + 1),
            }
        }
    }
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
        app.insert_resource(Quality::Ultra);
        app.update();
        assert!(app.world().resource::<Covered>().0.is_empty());
    }
}
