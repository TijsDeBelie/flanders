use std::{
    collections::BTreeMap,
    thread::{self, JoinHandle},
};

use bevy::{
    asset::RenderAssetUsages,
    gltf::{Gltf, GltfMaterial, GltfMesh, GltfNode},
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
    render::render_resource::PrimitiveTopology,
};
use game_core::{World, trees_in};

use crate::{
    grass::Clearance,
    scene::{Graphics, ModelLibrary},
    terrain::Ground,
};

const TILE: f32 = 60.0;
const MAP_EDGE: f32 = 1170.0;
const MAX_DISTANCE: f32 = 1300.0;

#[derive(Resource)]
pub(crate) struct Forest {
    tiles: BTreeMap<(i32, i32, usize), Vec<Tree>>,
}

struct Tree {
    transform: Transform,
    tint: Vec3,
    thinned: bool,
}

#[derive(Resource)]
pub(crate) struct PendingForest(Option<JoinHandle<Forest>>);

impl PendingForest {
    pub(crate) fn new(world: &World, ground: &Ground, distant: &Ground) -> Self {
        let seed = world.map_seed();
        let masks = Clearance::for_trees(world);
        let (ground, distant) = (ground.clone(), distant.clone());
        Self(Some(thread::spawn(move || {
            Forest::new(seed, &masks, &ground, &distant)
        })))
    }
}

fn collect_forest(mut commands: Commands, pending: Option<ResMut<PendingForest>>) {
    let Some(mut pending) = pending else { return };
    if !pending.0.as_ref().is_some_and(|job| job.is_finished()) {
        return;
    }
    match pending.0.take().expect("forest job finished").join() {
        Ok(forest) => {
            commands.insert_resource(forest);
        }
        Err(_) => warn!("Could not generate the native forest"),
    }
    commands.remove_resource::<PendingForest>();
}

impl Forest {
    fn new(seed: u64, masks: &Clearance, ground: &Ground, distant: &Ground) -> Self {
        let origin = ground.origin();
        let low = (origin - Vec2::splat(MAX_DISTANCE)).max(Vec2::splat(-MAP_EDGE));
        let high = (origin + Vec2::splat(MAX_DISTANCE)).min(Vec2::splat(MAP_EDGE));
        let mut tiles: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for sample in trees_in(seed, low.x, low.y, high.x, high.y).chunks_exact(5) {
            let point = Vec2::new(sample[0], sample[1]);
            if point.abs().max_element() > MAP_EDGE || masks.blocked(point) {
                continue;
            }
            let local = point - origin;
            let Some(height) = ground.height(local).or_else(|| distant.height(local)) else {
                continue;
            };
            if height < 0.55 {
                continue;
            }
            let kind = sample[2] as usize;
            let (size, angle) = (sample[3], sample[4]);
            let width = if kind == 0 { size * 1.1 } else { size };
            let crown = size * (1.0 + (angle * 3.7).fract() * 0.25);
            let shade = 0.88 + (angle * 7.3).fract() * 0.26;
            let hue = (point.x * 0.13) % 0.12;
            let at = (local / TILE).floor().as_ivec2();
            tiles.entry((at.x, at.y, kind)).or_default().push(Tree {
                transform: Transform::from_xyz(local.x, height - 0.1, local.y)
                    .with_rotation(Quat::from_rotation_y(angle))
                    .with_scale(Vec3::new(width, crown, width)),
                tint: shade * Vec3::new(1.0 + hue * 0.6, 1.0 + hue * 0.2, 0.9 + hue),
                thinned: (angle * 5.1).fract() >= 0.5,
            });
        }
        Self { tiles }
    }
}

pub struct ForestPlugin;

impl Plugin for ForestPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (collect_forest, draw_forest)
                .chain()
                .before(crate::camera::sample_benchmark),
        );
    }
}

#[derive(Default)]
struct ForestViews {
    checked_library: bool,
    prototypes: Option<[[Prototype; 3]; 3]>,
    tiles: BTreeMap<(i32, i32, usize), TileView>,
    camera: Option<Vec3>,
}

struct Prototype {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

struct TileView {
    entity: Entity,
    level: (usize, bool),
}

fn draw_forest(
    mut commands: Commands,
    library: Option<Res<ModelLibrary>>,
    forest: Option<Res<Forest>>,
    graphics: Res<Graphics>,
    camera: Single<&Transform, With<Camera3d>>,
    gltf: Res<Assets<Gltf>>,
    gltf_nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    gltf_materials: Res<Assets<GltfMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut views: Local<ForestViews>,
) {
    let Some(library) = library else { return };
    let Some(forest) = forest else { return };
    if !views.checked_library {
        let Some(asset) = gltf.get(&library.0) else {
            return;
        };
        views.checked_library = true;
        let mut prototypes = Vec::new();
        for kind in 0..3 {
            let mut levels = Vec::new();
            for level in 0..3 {
                let name = format!("tree-{kind}-{level}");
                let Some(mesh) = asset
                    .named_nodes
                    .get(name.as_str())
                    .and_then(|id| gltf_nodes.get(id))
                    .and_then(|node| node.mesh.as_ref())
                    .and_then(|id| gltf_meshes.get(id))
                else {
                    return;
                };
                let primitive = &mesh.primitives[0];
                let texture = primitive
                    .material
                    .as_ref()
                    .and_then(|id| gltf_materials.get(id))
                    .and_then(|material| material.base_color_texture.clone());
                levels.push(Prototype {
                    mesh: primitive.mesh.clone(),
                    material: materials.add(StandardMaterial {
                        base_color_texture: texture,
                        perceptual_roughness: 1.0,
                        reflectance: 0.18,
                        ..default()
                    }),
                });
            }
            prototypes.push(levels.try_into().ok().unwrap());
        }
        views.prototypes = prototypes.try_into().ok();
    }
    if views.prototypes.is_none() {
        return;
    }
    let at = camera.translation;
    if views
        .camera
        .is_some_and(|previous| previous.distance_squared(at) < 12.0_f32.powi(2))
    {
        return;
    }
    views.camera = Some(at);
    let views = &mut *views;
    let prototypes = views
        .prototypes
        .as_ref()
        .expect("three species were loaded");
    for (key, trees) in &forest.tiles {
        let (x, z, kind) = *key;
        let centre = (Vec2::new(x as f32, z as f32) + Vec2::splat(0.5)) * TILE;
        let distance = at.distance(Vec3::new(
            centre.x,
            trees[0].transform.translation.y,
            centre.y,
        ));
        if distance > MAX_DISTANCE {
            if let Some(view) = views.tiles.remove(key) {
                commands.entity(view.entity).despawn();
            }
            continue;
        }
        let old = views.tiles.get(key).map(|view| view.level.0);
        let level = if graphics.software {
            if distance < 70.0 { 1 } else { 2 }
        } else if distance < if old == Some(0) { 112.0 } else { 82.0 } {
            0
        } else if distance < if old == Some(2) { 245.0 } else { 300.0 } {
            1
        } else {
            2
        };
        let thin = graphics.software && distance >= 120.0;
        if thin && trees.iter().all(|tree| tree.thinned) {
            if let Some(view) = views.tiles.remove(key) {
                commands.entity(view.entity).despawn();
            }
            continue;
        }
        if views
            .tiles
            .get(key)
            .is_some_and(|view| view.level == (level, thin))
        {
            continue;
        }
        let prototype = &prototypes[kind][level];
        let Some(mesh) = meshes
            .get(&prototype.mesh)
            .and_then(|mesh| batch_mesh(mesh, trees, thin))
        else {
            continue;
        };
        let bundle = (
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(prototype.material.clone()),
        );
        if let Some(view) = views.tiles.get_mut(key) {
            commands.entity(view.entity).insert(bundle);
            view.level = (level, thin);
        } else {
            let entity = commands
                .spawn((bundle, Transform::IDENTITY, bevy::light::NotShadowCaster))
                .id();
            views.tiles.insert(
                *key,
                TileView {
                    entity,
                    level: (level, thin),
                },
            );
        }
    }
}

fn batch_mesh(source: &Mesh, trees: &[Tree], thin: bool) -> Option<Mesh> {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        source.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = source.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return None;
    };
    let Some(VertexAttributeValues::Float32x4(colors)) = source.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        return None;
    };
    let uv = match source.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(uv)) => Some(uv),
        _ => None,
    };
    let indices = source.indices()?;
    let mut batch = Vec::new();
    let mut batch_normals = Vec::new();
    let mut batch_colors = Vec::new();
    let mut batch_uv: Vec<[f32; 2]> = Vec::new();
    let mut batch_indices = Vec::new();
    for tree in trees.iter().filter(|tree| !thin || !tree.thinned) {
        let offset = batch.len() as u32;
        let t = tree.transform;
        batch.extend(
            positions
                .iter()
                .map(|pos| t.transform_point(Vec3::from_array(*pos)).to_array()),
        );
        batch_normals.extend(normals.iter().map(|normal| {
            (t.rotation * (Vec3::from_array(*normal) / t.scale))
                .normalize()
                .to_array()
        }));
        batch_colors.extend(
            colors
                .iter()
                .map(|color| (Vec4::from_array(*color) * tree.tint.extend(1.0)).to_array()),
        );
        if let Some(uv) = uv {
            batch_uv.extend(uv);
        }
        batch_indices.extend(indices.iter().map(|index| offset + index as u32));
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, batch)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, batch_normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, batch_colors)
    .with_inserted_indices(Indices::U32(batch_indices));
    if uv.is_some() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, batch_uv);
    }
    Some(mesh)
}
