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
    scene::{ModelLibrary, WorldScene},
    session::{Session, refusal},
};

const OK: Color = Color::srgba(0.36, 0.86, 0.42, 0.42);
const BAD: Color = Color::srgba(0.92, 0.25, 0.2, 0.42);
const OK_RING: [f32; 4] = [0.45, 0.95, 0.5, 0.95];
const BAD_RING: [f32; 4] = [1.0, 0.3, 0.24, 0.95];
const BRUSH_RING: [f32; 4] = [0.96, 0.86, 0.55, 0.9];
const OBSTACLE_RING: [f32; 4] = [1.0, 0.22, 0.16, 0.85];

pub struct GhostPlugin;

impl Plugin for GhostPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .init_resource::<GhostPreview>()
            .add_systems(Update, (preview, update_ghost, paint_ghost_parts).chain())
            .add_systems(Update, show_wall_group);
    }
}

/// `--ghost KIND`: chooses that building at the start and holds the pointer at the middle of
/// the window, so a headless capture shows the ghost.
#[derive(Resource, Default)]
pub(crate) struct GhostPreview(pub Option<u8>);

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
struct WallGroupRings;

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
        WallGroupRings,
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

fn show_wall_group(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    photo: Res<crate::photo::Photo>,
    close: Res<crate::close_camera::CloseCamera>,
    mut meshes: ResMut<Assets<Mesh>>,
    rings: Single<(&Mesh3d, &mut Visibility), With<WallGroupRings>>,
    mut drawn: Local<Option<(u64, u32)>>,
) {
    let (mesh, mut visibility) = rings.into_inner();
    let selection = session.as_ref().and_then(|session| {
        (session.wall_group_selected() && !photo.on && !close.active())
            .then(|| session.inspect_building()).flatten().map(|(index, _)| (session, index))
    });
    let Some((session, index)) = selection else {
        visibility.set_if_neq(Visibility::Hidden);
        *drawn = None;
        return;
    };
    let revision = (session.revision(), index);
    if *drawn == Some(revision) {
        return;
    }
    let ground = scene.ground();
    let pieces = crate::walls::connected_run(session.world(), index);
    let outlines: Vec<_> = pieces.iter().map(|piece| {
        (Vec2::new(piece.x, piece.y) - ground.origin(), 2.0, BRUSH_RING)
    }).collect();
    if outlines.is_empty() {
        visibility.set_if_neq(Visibility::Hidden);
    } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
        *mesh = ring_mesh(&outlines, &|at| ground.height(at));
        visibility.set_if_neq(Visibility::Inherited);
    }
    *drawn = Some(revision);
}

/// One ring on the ground: centre and radius (village coordinates) and its colour. A ring of
/// full strength (alpha 0.95 or more) also fills its disc faintly; fainter rings are outlines.
pub(crate) type Ring = (Vec2, f32, [f32; 4]);

/// A flat ribbon for each ring, lifted a little off the ground at every step so it hugs slopes.
pub(crate) fn ring_mesh(rings: &[Ring], height: &dyn Fn(Vec2) -> Option<f32>) -> Mesh {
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
    brush: Option<i32>,
    code: i32,
    revision: u64,
    stroke: Option<Vec<i32>>,
    shape: crate::pen::Shape,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_ghost(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    window: Single<&Window>,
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
    let brush = session.as_ref().and_then(|session| session.brush_radius());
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
    if (placing.is_none() && brush.is_none()) || menu.captures_input() {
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
    let code = placing.map_or(0, |(kind, _)| world.can_place(kind, cell.x, cell.y));
    // A pen stroke under way: every piece it would lay.
    let free = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let pen_kind = placing.filter(|(kind, _)| crate::pen::spacing(*kind).is_some());
    let stroke = pen_kind
        .and_then(|(kind, rotation)| {
            let (corners, closed) = pen.outline(at, free)?;
            Some(crate::pen::pieces(kind, rotation, &corners, closed))
        })
        .filter(|pieces| !pieces.is_empty());
    let state = Shown {
        cell,
        kind: placing,
        brush,
        code,
        revision: session.revision(),
        stroke: stroke.clone(),
        shape: pen.shape,
    };
    node.left = Val::Px(cursor.x + 18.0);
    node.top = Val::Px(cursor.y + 16.0);
    if shown.as_ref() == Some(&state) {
        return;
    }
    let ground = scene.ground();
    let height = |point: Vec2| ground.height(point);
    let centre = cell.as_vec2();
    let mut ring_list: Vec<Ring> = Vec::new();
    match placing {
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
            let ok = code >= 0;
            ring_list.push((
                centre,
                footprint_of(kind, 0).max(0.8),
                if ok { OK_RING } else { BAD_RING },
            ));
            if !ok {
                let origin = ground.origin();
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
            let yaw = if matches!(kind, 24 | 38) {
                0.0
            } else {
                f32::from(rotation) * std::f32::consts::FRAC_PI_4
            };
            let position = Vec3::new(centre.x, height(centre).unwrap_or(0.0), centre.y);
            let transform =
                Transform::from_translation(position).with_rotation(Quat::from_rotation_y(yaw));
            let mut current = false;
            for (entity, model, mut model_transform) in &mut models {
                if model.0 == kind {
                    *model_transform = transform;
                    current = true;
                } else {
                    commands.entity(entity).despawn();
                }
            }
            if !current {
                spawn_model(
                    &mut commands,
                    kind,
                    transform,
                    library.as_deref().and_then(|library| gltfs.get(&library.0)),
                    &ghost_materials,
                    &mut meshes,
                );
            }
            text.0 = if ok && pen_kind.is_some() {
                format!("{}: {}", pen.shape.label(), pen.shape.hint())
            } else if ok {
                if matches!(kind, 24 | 38) {
                    "Click to build".into()
                } else {
                    "Click to build · R rotate · Esc cancel".into()
                }
            } else {
                refusal(kind, code).into()
            };
            *note_visibility = Visibility::Inherited;
        }
        None => {
            for (entity, ..) in &models {
                commands.entity(entity).despawn();
            }
            ring_list.push((centre, brush.unwrap_or(1) as f32, BRUSH_RING));
            *note_visibility = Visibility::Hidden;
        }
    }
    if let Some(mut mesh) = meshes.get_mut(&ring_mesh_handle.0) {
        *mesh = ring_mesh(&ring_list, &height);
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
    transform: Transform,
    models: Option<&Gltf>,
    materials: &GhostMaterials,
    meshes: &mut Assets<Mesh>,
) {
    let scene = models.and_then(|models| {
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
    let mut ghost = commands.spawn((GhostModel(kind), transform, Visibility::default()));
    match scene {
        Some(scene) => {
            ghost.insert(WorldAssetRoot(scene));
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
