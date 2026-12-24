//! The placement ghost. While a building is chosen, a see-through copy of it stands under the
//! pointer on a ring that follows the ground: green where it can be built, red where it cannot.
//! Red rings mark whatever is in the way, and a short note beside the pointer says why. Ground
//! brushes (paint, planting, levelling) show their reach as a ring too.

use bevy::{
    asset::RenderAssetUsages,
    gltf::Gltf,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use game_core::footprint_of;

use crate::{
    construction::ConstructionMenu,
    placement::{self, BRIDGE, ROAD, RoadPlan, Target},
    scene::{ModelLibrary, WorldScene},
    session::{Session, refusal},
};

const OK: Color = Color::srgba(0.36, 0.86, 0.42, 0.42);
const BAD: Color = Color::srgba(0.92, 0.25, 0.2, 0.42);
const OK_RING: [f32; 4] = [0.45, 0.95, 0.5, 0.95];
const BAD_RING: [f32; 4] = [1.0, 0.3, 0.24, 0.95];
const BRUSH_RING: [f32; 4] = [0.96, 0.86, 0.55, 0.9];
const OBSTACLE_RING: [f32; 4] = [1.0, 0.22, 0.16, 0.85];
const NODE_RING: [f32; 4] = [0.98, 0.93, 0.72, 0.8];
const REACH_RING: [f32; 4] = [0.96, 0.78, 0.36, 0.7];
const JOIN_RING: [f32; 4] = [1.0, 0.88, 0.54, 0.94];
const GROW_RING: [f32; 4] = [0.62, 1.0, 0.69, 0.94];
const NO_ROOM_RING: [f32; 4] = [1.0, 0.54, 0.35, 0.94];
const ROAD_LINE: [f32; 4] = [0.95, 0.87, 0.6, 0.75];
const ROAD_BAD: [f32; 4] = [1.0, 0.42, 0.3, 0.75];
const BUILDERS_YARD: u8 = 20;
/// How far from its hut a forester plants.
const FORESTER_REACH: f32 = 60.0;

pub struct GhostPlugin;

impl Plugin for GhostPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .init_resource::<GhostPreview>()
            .init_resource::<HeldPointer>()
            .add_systems(First, hold_pointer)
            .add_systems(Update, (preview, update_ghost, paint_ghost_parts).chain())
            .add_systems(Update, show_chosen);
    }
}

/// `--ghost KIND`: chooses that building at the start and holds the pointer at the middle of
/// the window, so a headless capture shows the ghost.
#[derive(Resource, Default)]
pub(crate) struct GhostPreview(pub Option<u8>);

/// `--pointer X Y`: holds the pointer at that share of the window, so a headless capture shows what
/// comes up there.
#[derive(Resource, Default)]
pub(crate) struct HeldPointer(pub Option<Vec2>);

fn hold_pointer(held: Res<HeldPointer>, mut window: Single<&mut Window>) {
    let Some(share) = held.0 else { return };
    let at = share * window.size();
    if window.cursor_position() != Some(at) {
        window.set_cursor_position(Some(at));
    }
}

fn preview(
    preview: Res<GhostPreview>,
    session: Option<NonSendMut<Session>>,
    mut window: Single<&mut Window>,
) {
    let (Some(kind), Some(mut session)) = (preview.0, session) else {
        return;
    };
    if !session.is_village() {
        return;
    }
    if session.placing().is_none() {
        session.choose_building(kind);
    }
    let centre = Vec2::new(window.width() * 0.4, window.height() * 0.55);
    if window.cursor_position() != Some(centre) {
        window.set_cursor_position(Some(centre));
    }
}

#[derive(Resource)]
struct GhostMaterials {
    model: Handle<StandardMaterial>,
}

/// The see-through copy of the chosen building.
#[derive(Component)]
struct GhostModel(u8);

#[derive(Component)]
struct GhostRings;

#[derive(Component)]
struct ChosenRings;

#[derive(Component)]
struct GhostNote;

fn setup(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let model = materials.add(StandardMaterial {
        base_color: OK,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.8,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.insert_resource(GhostMaterials { model });
    let ring_material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        depth_bias: 40.0,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        GhostRings,
        // A placeholder ring (hidden until used): an empty mesh would warn every frame.
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(ring_material.clone()),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        ChosenRings,
        Mesh3d(meshes.add(ring_mesh(&[(Vec2::ZERO, 1.0, [0.0; 4])], &|_| None))),
        MeshMaterial3d(ring_material),
        NotShadowCaster,
        Transform::default(),
        Visibility::Hidden,
    ));
    commands.spawn((
        GhostNote,
        Text::new(""),
        TextFont::from_font_size(14.0),
        TextColor(Color::srgb_u8(238, 224, 193)),
        BackgroundColor(Color::srgba_u8(46, 37, 26, 225)),
        Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(Val::Px(3.0)),
            ..default()
        },
        GlobalZIndex(5),
        Visibility::Hidden,
    ));
}

/// What is marked on the ground as chosen.
#[derive(PartialEq, Clone, Default)]
struct Chosen {
    group: Vec<crate::session::BuildingKey>,
    building: Option<crate::session::BuildingKey>,
    ruin: Option<crate::session::RuinKey>,
    place: Option<Vec2>,
    planting: Option<Vec2>,
    /// The pointer is on the Upgrade button.
    upgrading: bool,
}

/// Rings round what is chosen: a building with how far it reaches, several buildings, a ruin or
/// a wild place (main.ts `selRing` and `covRefocus`).
fn show_chosen(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    photo: Res<crate::photo::Photo>,
    close: Res<crate::close_camera::CloseCamera>,
    upgrade: Res<crate::construction::UpgradePointed>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Single<(&Mesh3d, &mut Visibility), With<ChosenRings>>,
    mut drawn: Local<Option<(u64, Chosen)>>,
) {
    let (mesh, mut visibility) = rings.into_inner();
    let session = session.filter(|_| !photo.on && !close.active());
    let chosen = session.as_ref().map(|session| Chosen {
        group: session.group().to_vec(),
        building: session.selected(),
        ruin: session.selected_ruin(),
        place: session.selected_place().map(|place| place.at),
        planting: session.picking_zone(),
        upgrading: upgrade.0,
    });
    let (Some(session), Some(chosen)) = (session, chosen.filter(|chosen| *chosen != default()))
    else {
        visibility.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    };
    let now = (session.revision(), chosen);
    if drawn.as_ref() == Some(&now) {
        return;
    }
    let ground = scene.ground();
    let outlines: Vec<Ring> = chosen_rings(&session, &now.1)
        .into_iter()
        .map(|(at, radius, colour)| (at - ground.origin(), radius, colour))
        .collect();
    if outlines.is_empty() {
        visibility.set_if_neq(Visibility::Hidden);
    } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = ring_mesh(&outlines, &|at| ground.height(at));
        visibility.set_if_neq(Visibility::Inherited);
    }
    *drawn = Some(now);
}

/// The outline of the bigger building while the pointer is on the Upgrade button: green when
/// there is room, else with the neighbours in the way marked red (main.ts `showUpgradeOutline`).
fn grown(session: &Session) -> Vec<Ring> {
    let Some((index, tier)) = session.inspect_building() else {
        return Vec::new();
    };
    let world = session.world();
    let flat = world.buildings_flat();
    let ring = |index: u32, tier: Option<u8>, colour| {
        let row = &flat[index as usize * 10..];
        let radius = game_core::footprint(row[0] as u8, tier.unwrap_or(row[1] as u8)) + 1.1;
        (Vec2::new(row[2], row[3]), radius, colour)
    };
    let kind = flat[index as usize * 10] as u8;
    let bigger = tier < game_core::max_tier(kind)
        && game_core::footprint(kind, tier + 1) > game_core::footprint(kind, tier) + 0.01;
    if !bigger {
        return Vec::new();
    }
    let blockers = world.upgrade_blockers(index);
    let colour = if blockers.is_empty() { GROW_RING } else { NO_ROOM_RING };
    let mut rings = vec![ring(index, Some(tier + 1), colour)];
    rings.extend(blockers.into_iter().map(|other| ring(other, None, OBSTACLE_RING)));
    rings
}

/// The road anchors a new building would get (render/anchorghost.ts): each of its nodes, the road
/// it would join there, and the door that a stub of road leads from. Scene coordinates.
fn anchors(
    world: &game_core::World,
    kind: u8,
    cell: IVec2,
    rotation: u8,
) -> Vec<(Vec2, Option<Vec2>, Option<Vec2>)> {
    let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let at = cell.as_vec2();
    let place = at + origin;
    let flat = world.node_preview(kind, 0, place.x, place.y, rotation & 7);
    let nodes: Vec<Vec2> =
        flat.chunks_exact(2).map(|node| Vec2::new(node[0], node[1]) - origin).collect();
    let door = (nodes.len() == 1 && kind != 23).then(|| {
        let door = game_core::doors::door_info(kind, 0);
        let turn = Vec2::from_angle(-f32::from(rotation & 7) * std::f32::consts::FRAC_PI_4);
        at + turn.rotate(Vec2::new(door[0], door[1]))
    });
    nodes
        .into_iter()
        .map(|node| {
            let near = node.round().as_ivec2();
            let snap = world.road_snap(near.x, near.y);
            let joins = (snap.len() == 4).then(|| Vec2::new(snap[0], snap[1]));
            (node, joins, door.filter(|door| door.distance(node) > 0.3))
        })
        .collect()
}

/// The rings of `chosen`, in map coordinates.
fn chosen_rings(session: &Session, chosen: &Chosen) -> Vec<Ring> {
    let world = session.world();
    let flat = world.buildings_flat();
    let round = |index: u32| {
        let row = &flat[index as usize * 10..];
        let radius = game_core::footprint(row[0] as u8, row[1] as u8) + 1.1;
        (Vec2::new(row[2], row[3]), radius, BRUSH_RING)
    };
    let mut rings: Vec<Ring> = Vec::new();
    if !chosen.group.is_empty() {
        rings.extend(session.group_indices().into_iter().map(round));
    } else if let Some((index, tier)) = chosen.building.and_then(|_| session.inspect_building()) {
        let ring = round(index);
        rings.push(ring);
        let kind = flat[index as usize * 10] as u8;
        for (radius, effect) in crate::reach::radii(world, index, kind, tier) {
            rings.push((ring.0, radius, crate::reach::colour(effect)));
        }
    } else if let Some(key) = chosen.ruin {
        let ruins = world.ruins_flat();
        let radius = ruins
            .chunks_exact(6)
            .find(|ruin| crate::session::RuinKey::of(ruin) == key)
            .map(|ruin| ruin[2] + 1.1);
        rings.extend(radius.map(|radius| (key.at, radius, BRUSH_RING)));
    } else if let Some(place) = session.selected_place() {
        let radius = crate::wild_art::PLACE_RADIUS[usize::from(place.kind.min(6))];
        rings.push((place.at, radius, BRUSH_RING));
    }
    if let Some(at) = chosen.planting {
        rings.push((at, FORESTER_REACH, REACH_RING));
    }
    if chosen.upgrading {
        rings.extend(grown(session));
    }
    rings
}

/// One ring on the ground: centre and radius (village coordinates) and its colour. A ring of
/// full strength (alpha 0.95 or more) also fills its disc faintly; fainter rings are outlines.
pub(crate) type Ring = (Vec2, f32, [f32; 4]);

/// A flat ribbon for each ring, lifted a little off the ground at every step so it hugs slopes.
pub(crate) fn ring_mesh(rings: &[Ring], height: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
    outline_mesh(rings, &[], height)
}

/// A flat band along a line on the ground: its points, width and colour.
type Line = (Vec<Vec2>, f32, [f32; 4]);

/// Whether the ground is levelled under this kind, so its ghost stands at the pad's height
/// (main.ts `NOPAD` are the kinds that follow the ground).
fn on_a_pad(kind: u8) -> bool {
    !matches!(kind, 2 | 21 | 22 | 24 | 32 | 33 | 34 | 37 | 38)
}

fn outline_mesh(rings: &[Ring], lines: &[Line], height: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
    const STEPS: usize = 72;
    let mut positions = Vec::new();
    let mut colours = Vec::new();
    let mut indices = Vec::new();
    for &(centre, radius, colour) in rings {
        let width = (radius * 0.1).clamp(0.3, 0.8);
        let fallback = height(centre).unwrap_or(0.0);
        let start = positions.len() as u32;
        for step in 0..=STEPS {
            let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
            let direction = Vec2::from_angle(angle);
            for offset in [-0.5, 0.5] {
                let point = centre + direction * (radius + offset * width);
                let y = height(point).unwrap_or(fallback) + 0.14;
                positions.push([point.x, y, point.y]);
                colours.push(colour);
            }
        }
        for step in 0..STEPS as u32 {
            let a = start + step * 2;
            indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
        }
        // The footprint itself, filled faintly, so the spot reads from far off as in the browser.
        if colour[3] >= 0.95 {
            let middle = positions.len() as u32;
            positions.push([centre.x, fallback + 0.12, centre.y]);
            colours.push([colour[0], colour[1], colour[2], 0.3]);
            for step in 0..=STEPS {
                let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
                let point = centre + Vec2::from_angle(angle) * (radius - width * 0.5);
                let y = height(point).unwrap_or(fallback) + 0.12;
                positions.push([point.x, y, point.y]);
                colours.push([colour[0], colour[1], colour[2], 0.18]);
            }
            for step in 0..STEPS as u32 {
                indices.extend([middle, middle + 2 + step, middle + 1 + step]);
            }
        }
    }
    for (points, width, colour) in lines {
        let start = positions.len() as u32;
        for (index, &at) in points.iter().enumerate() {
            let before = points[index.saturating_sub(1)];
            let after = points[(index + 1).min(points.len() - 1)];
            let side = (after - before).normalize_or(Vec2::X).perp() * *width * 0.5;
            for point in [at - side, at + side] {
                let y = height(point).or_else(|| height(at)).unwrap_or(0.0) + 0.12;
                positions.push([point.x, y, point.y]);
                colours.push(*colour);
            }
        }
        for step in 0..points.len().saturating_sub(1) as u32 {
            let a = start + step * 2;
            indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
    .with_inserted_indices(Indices::U32(indices))
}

#[derive(PartialEq)]
struct Shown {
    cell: IVec2,
    kind: Option<(u8, u8)>,
    target: Option<Target>,
    height: Option<i32>,
    brush: Option<(i32, String, bool)>,
    revision: u64,
    stroke: Option<Vec<i32>>,
    road: Option<RoadPlan>,
    shape: crate::pen::Shape,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_ghost(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    (window, ui_scale): (Single<&Window>, Res<UiScale>),
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    scene: Res<WorldScene>,
    menu: Res<ConstructionMenu>,
    library: Option<Res<ModelLibrary>>,
    gltfs: Res<Assets<Gltf>>,
    ghost_materials: Res<GhostMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut models: Query<(Entity, &GhostModel, &mut Transform)>,
    rings: Single<(&Mesh3d, &mut Visibility), (With<GhostRings>, Without<GhostModel>)>,
    note: Single<
        (&mut Text, &mut Node, &mut Visibility),
        (With<GhostNote>, Without<GhostRings>, Without<GhostModel>),
    >,
    (pen, keys): (Res<crate::pen::Pen>, Res<ButtonInput<KeyCode>>),
    mut shown: Local<Option<Shown>>,
) {
    let (ring_mesh_handle, mut ring_visibility) = rings.into_inner();
    let (mut text, mut node, mut note_visibility) = note.into_inner();
    let placing = session.as_ref().and_then(|session| session.placing());
    let brushing = session
        .as_ref()
        .is_some_and(|session| session.brush_radius().is_some());
    let cursor = window.cursor_position();
    let at = cursor.and_then(|cursor| {
        let ray = camera.0.viewport_to_world(camera.1, cursor).ok()?;
        scene.ground().pick(ray)
    });
    let (Some(session), Some(at), Some(cursor)) = (session, at, cursor) else {
        hide(
            &mut commands,
            &models,
            &mut ring_visibility,
            &mut note_visibility,
        );
        *shown = None;
        return;
    };
    if (placing.is_none() && !brushing) || menu.captures_input() {
        hide(
            &mut commands,
            &models,
            &mut ring_visibility,
            &mut note_visibility,
        );
        *shown = None;
        return;
    }
    let cell = (at + 0.5).floor().as_ivec2();
    let world = session.world();
    let brush = session.brush_radius().map(|radius| {
        let (text, ok) = session.brush_note(at).unwrap_or_default();
        (radius, text, ok)
    });
    // A pen stroke under way: every piece it would lay.
    let free = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let pen_kind = placing.filter(|(kind, _)| crate::pen::spacing(*kind).is_some());
    let stroke = pen_kind
        .and_then(|(kind, rotation)| {
            let (corners, closed) = pen.outline(at, free)?;
            Some(crate::pen::pieces(kind, rotation, &corners, closed))
        })
        .filter(|pieces| !pieces.is_empty());
    // The road the clicks so far and the pointer would make.
    let road = placing.filter(|(kind, _)| *kind == ROAD).map(|_| {
        let (point, joined) = placement::road_point(world, at);
        let mut corners = pen.path.clone();
        corners.push(point);
        placement::road_plan(world, &corners, [pen.joined || corners.len() == 1 && joined, joined])
    });
    let target = if stroke.is_some() || road.is_some() {
        None
    } else {
        session.placement(at)
    };
    let state = Shown {
        cell,
        kind: placing,
        target,
        height: session.earthwork_height(),
        brush: brush.clone(),
        revision: session.revision(),
        stroke: stroke.clone(),
        road: road.clone(),
        shape: pen.shape,
    };
    node.left = Val::Px(cursor.x / ui_scale.0 + 18.0);
    node.top = Val::Px(cursor.y / ui_scale.0 + 16.0);
    if shown.as_ref() == Some(&state) {
        return;
    }
    let ground = scene.ground();
    let height = |point: Vec2| ground.height(point);
    let mut ring_list: Vec<Ring> = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    // While a road is drawn, the nodes it can join stand out.
    if road.is_some() {
        let origin = ground.origin();
        ring_list.extend(
            world
                .road_nodes_flat()
                .chunks_exact(4)
                .map(|node| Vec2::new(node[0], node[1]) - origin)
                .filter(|node| node.distance(at) < 90.0)
                .map(|node| (node, 0.8, NODE_RING)),
        );
    }
    match placing {
        Some(_) if let Some(road) = &road => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            let blocked = road.blocked();
            ring_list.extend(road.posts.iter().map(|&(post, free)| {
                (post, 0.7, if free { OK_RING } else { BAD_RING })
            }));
            let good = blocked == 0 && road.enough;
            lines.push((road.line.clone(), 1.1, if good { ROAD_LINE } else { ROAD_BAD }));
            text.0 = if pen.path.is_empty() {
                "Click the points of the road. It joins building nodes and other roads; lay it to the castle · Esc cancels"
                    .into()
            } else {
                let mut words = format!("{} points, {} wood", road.posts.len(), road.wood);
                if !road.enough {
                    words += " (not enough wood)";
                }
                if blocked > 0 {
                    words += &format!(" · {blocked} of the points cannot be laid");
                }
                words + " · double-click or Enter builds, Backspace takes the last point back"
            };
            *note_visibility = Visibility::Inherited;
        }
        Some((kind, _)) if let Some(pieces) = &stroke => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            let codes = world.place_batch_check(pieces);
            let radius = footprint_of(kind, 0).clamp(0.8, 3.0);
            let mut good = 0;
            for (piece, code) in pieces.chunks_exact(4).zip(&codes) {
                good += usize::from(*code == 0);
                ring_list.push((
                    Vec2::new(piece[1] as f32, piece[2] as f32),
                    radius,
                    if *code == 0 { OK_RING } else { BAD_RING },
                ));
            }
            let action = if pen.shape == crate::pen::Shape::Path {
                "double-click or Enter to build"
            } else {
                "release to build"
            };
            text.0 = format!(
                "{good} of {} pieces can be laid · {action} · Alt = any angle",
                codes.len()
            );
            *note_visibility = Visibility::Inherited;
        }
        Some((kind, rotation)) => {
            let target = target.unwrap_or(Target {
                cell,
                rotation,
                code: -3,
                replaces: None,
                crossing: None,
            });
            let (cell, code) = (target.cell, target.code);
            let origin = ground.origin();
            let centre = cell.as_vec2();
            let ok = code >= 0;
            let ring = if ok { OK_RING } else { BAD_RING };
            if let Some(crossing) = target.crossing {
                let half = Vec2::from_angle(crossing.angle) * crossing.length * 0.5;
                let middle = crossing.centre - origin;
                ring_list.extend([middle - half, middle + half].map(|end| (end, 1.4, ring)));
            } else if kind != BRIDGE {
                ring_list.push((centre, footprint_of(kind, 0).max(0.8), ring));
            }
            for (radius, effect) in crate::reach::of_kind(kind, 0) {
                ring_list.push((centre, radius, crate::reach::colour(effect)));
            }
            let nodes = target.crossing.is_none().then(|| anchors(world, kind, cell, target.rotation));
            for (node, joins, door) in nodes.into_iter().flatten() {
                ring_list.push((node, 0.78, [ring[0], ring[1], ring[2], 0.94]));
                ring_list.extend(joins.map(|at| (at, 1.32, JOIN_RING)));
                if let Some(door) = door {
                    lines.push((vec![door, node], 0.34, ring));
                }
            }
            if kind == BUILDERS_YARD {
                ring_list.push((centre, 70.0, REACH_RING));
            }
            if matches!(code, -3 | -17) && target.replaces.is_none() {
                for mark in world
                    .placement_obstructions(kind, cell.x, cell.y)
                    .chunks_exact(3)
                {
                    ring_list.push((Vec2::new(mark[0], mark[1]) - origin, mark[2], OBSTACLE_RING));
                }
            }
            if let Some(mut material) = materials.get_mut(&ghost_materials.model) {
                material.base_color = if ok { OK } else { BAD };
            }
            let transform = match target.crossing {
                // A plain deck from bank to bank, as long as the bridge would be.
                Some(crossing) => {
                    let half = Vec2::from_angle(crossing.angle) * crossing.length * 0.5;
                    let middle = crossing.centre - origin;
                    let bank = |end: Vec2| height(end).unwrap_or(0.0);
                    let level = (bank(middle - half) + bank(middle + half)) * 0.5;
                    Transform::from_xyz(middle.x, level + 0.1, middle.y)
                        .with_rotation(Quat::from_rotation_y(-crossing.angle))
                        .with_scale(Vec3::new(crossing.length, 1.0, 1.0))
                }
                None => {
                    let yaw = if kind == 24 {
                        0.0
                    } else {
                        f32::from(target.rotation) * std::f32::consts::FRAC_PI_4
                    };
                    let on = centre + origin;
                    let level = if matches!(kind, 23 | 29 | 35 | 41) || on_a_pad(kind) {
                        world.placement_height(kind, on.x, on.y, target.rotation)
                    } else {
                        height(centre).unwrap_or(0.0)
                    };
                    Transform::from_xyz(centre.x, level, centre.y)
                        .with_rotation(Quat::from_rotation_y(yaw))
                }
            };
            if kind == BRIDGE && target.crossing.is_none() {
                for (entity, ..) in &models {
                    commands.entity(entity).despawn();
                }
                text.0 = refusal(kind, code).into();
                *note_visibility = Visibility::Inherited;
                *ring_visibility = Visibility::Hidden;
                *shown = Some(state);
                return;
            }
            // (its race, jetty or piles are fitted to the place as those of the real one will be)
            let floor = transform.translation;
            let on = floor.xz() + origin;
            let place = [on.x, on.y, floor.y];
            let site = crate::moving_parts::Site {
                kind,
                at: floor.xz(),
                yaw: transform.rotation.to_euler(EulerRot::YXZ).0,
                floor: floor.y,
                clearance: crate::moving_parts::clearance(world, kind, place, target.rotation),
            };
            let mut current = false;
            for (entity, model, mut model_transform) in &mut models {
                if model.0 == kind {
                    *model_transform = transform;
                    commands.entity(entity).insert(site);
                    current = true;
                } else {
                    commands.entity(entity).despawn();
                }
            }
            if !current {
                spawn_model(
                    &mut commands,
                    kind,
                    (transform, site),
                    library.as_deref().and_then(|library| gltfs.get(&library.0)),
                    &ghost_materials,
                    &mut meshes,
                );
            }
            text.0 = if ok && pen_kind.is_some() {
                let shape = format!("{}: {}", pen.shape.label(), pen.shape.hint());
                if kind == 24 || placement::is_earthwork(kind) {
                    format!("{} · {shape}", placement::hint(kind, state.height, &target))
                } else {
                    shape
                }
            } else if ok {
                placement::hint(kind, state.height, &target)
            } else {
                refusal(kind, code).into()
            };
            *note_visibility = Visibility::Inherited;
        }
        None => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            let (radius, words, ok) = brush.unwrap_or_default();
            let ring = if ok { BRUSH_RING } else { BAD_RING };
            ring_list.push((cell.as_vec2(), radius.max(1) as f32, ring));
            text.0 = words;
            *note_visibility = Visibility::Inherited;
        }
    }
    if let Some(mut mesh) = meshes.get_mut(&ring_mesh_handle.0) {
        *mesh = outline_mesh(&ring_list, &lines, &height);
    }
    *ring_visibility = Visibility::Inherited;
    *shown = Some(state);
}

fn hide(
    commands: &mut Commands,
    models: &Query<(Entity, &GhostModel, &mut Transform)>,
    rings: &mut Visibility,
    note: &mut Visibility,
) {
    for (entity, ..) in models {
        commands.entity(entity).despawn();
    }
    *rings = Visibility::Hidden;
    *note = Visibility::Hidden;
}

fn spawn_model(
    commands: &mut Commands,
    kind: u8,
    place: (Transform, crate::moving_parts::Site),
    models: Option<&Gltf>,
    materials: &GhostMaterials,
    meshes: &mut Assets<Mesh>,
) {
    let scene = models.filter(|_| kind != BRIDGE).and_then(|models| {
        let prefix = format!("building-{kind}-0-");
        models
            .named_scenes
            .get(format!("{prefix}0-0-0").as_str())
            .or_else(|| {
                models
                    .named_scenes
                    .iter()
                    .filter(|(name, _)| name.starts_with(&prefix) && !name.ends_with("-lod"))
                    .min_by_key(|(name, _)| name.len())
                    .map(|(_, scene)| scene)
            })
            .cloned()
    });
    let mut ghost = commands.spawn((GhostModel(kind), place, Visibility::default()));
    match scene {
        Some(scene) => {
            ghost.insert(WorldAssetRoot(scene));
        }
        None if kind == BRIDGE => {
            ghost.with_child((
                Mesh3d(meshes.add(Cuboid::new(1.0, 0.3, 3.0))),
                MeshMaterial3d(materials.model.clone()),
                NotShadowCaster,
            ));
        }
        None => {
            let width = footprint_of(kind, 0) * 1.45;
            ghost.with_child((
                Mesh3d(meshes.add(Cuboid::new(width, 2.4, width))),
                MeshMaterial3d(materials.model.clone()),
                Transform::from_xyz(0.0, 1.2, 0.0),
                NotShadowCaster,
            ));
        }
    }
}

/// Gives every mesh that the ghost's model spawns the see-through material, and no shadow.
fn paint_ghost_parts(
    mut commands: Commands,
    added: Query<Entity, Added<Mesh3d>>,
    parents: Query<&ChildOf>,
    ghosts: Query<(), With<GhostModel>>,
    materials: Res<GhostMaterials>,
) {
    for entity in &added {
        if parents
            .iter_ancestors(entity)
            .any(|ancestor| ghosts.contains(ancestor))
        {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(materials.model.clone()), NotShadowCaster));
        }
    }
}
