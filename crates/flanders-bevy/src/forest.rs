use std::{
    collections::BTreeMap,
    thread::{self, JoinHandle},
};

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    gltf::{Gltf, GltfMaterial, GltfMesh, GltfNode},
    mesh::{Indices, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, PrimitiveTopology},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use game_core::{World, trees_in};

use crate::{
    atmosphere::SceneMotion,
    grass::Clearance,
    scene::{Graphics, ModelLibrary, WorldScene},
    session::Session,
    terrain::Ground,
};

const TILE: f32 = 60.0;
const MAP_EDGE: f32 = 1170.0;
const MAX_DISTANCE: f32 = 1300.0;

#[derive(Resource)]
pub(crate) struct Forest {
    tiles: BTreeMap<(i32, i32, usize), Vec<Tree>>,
    origin: Vec2,
    initial_clearance: Clearance,
    initial_versions: (u32, u32, u32),
}

struct Tree {
    transform: Transform,
    tint: Vec3,
    seasonal_seed: f32,
    thinned: bool,
}

#[derive(Resource)]
pub(crate) struct PendingForest(Option<JoinHandle<Forest>>);

impl PendingForest {
    pub(crate) fn new(world: &World, ground: &Ground, distant: &Ground) -> Self {
        let seed = world.map_seed();
        let masks = Clearance::for_trees(world);
        let versions = clearance_versions(world);
        let (ground, distant) = (ground.clone(), distant.clone());
        Self(Some(thread::spawn(move || {
            Forest::new(seed, masks, versions, &ground, &distant)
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
    /// Where the trees stand within `radius` of `centre` (scene coordinates), for the game
    /// that lives in the woods.
    pub(crate) fn trees_near(&self, centre: Vec2, radius: f32) -> Vec<Vec2> {
        self.tiles
            .values()
            .flatten()
            .map(|tree| tree.transform.translation.xz())
            .filter(|at| at.distance_squared(centre) < radius * radius)
            .collect()
    }

    fn new(
        seed: u64,
        masks: Clearance,
        versions: (u32, u32, u32),
        ground: &Ground,
        distant: &Ground,
    ) -> Self {
        let origin = ground.origin();
        let low = (origin - Vec2::splat(MAX_DISTANCE)).max(Vec2::splat(-MAP_EDGE));
        let high = (origin + Vec2::splat(MAX_DISTANCE)).min(Vec2::splat(MAP_EDGE));
        let mut tiles: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for sample in trees_in(seed, low.x, low.y, high.x, high.y).chunks_exact(5) {
            let point = Vec2::new(sample[0], sample[1]);
            if point.abs().max_element() > MAP_EDGE {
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
                seasonal_seed: tree_seed((point * 0.25).floor()),
                thinned: (angle * 5.1).fract() >= 0.5,
            });
        }
        Self {
            tiles,
            origin,
            initial_clearance: masks,
            initial_versions: versions,
        }
    }
}

fn clearance_versions(world: &World) -> (u32, u32, u32) {
    (
        world.map_version(),
        world.terrain_version(),
        world.building_count(),
    )
}

fn tree_seed(point: Vec2) -> f32 {
    let value = point.dot(Vec2::new(12.9898, 78.233)).sin() * 43_758.547;
    value - value.floor()
}

pub struct ForestPlugin;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct TreeSeasons {
    #[uniform(100)]
    factors: Vec4,
    #[uniform(101)]
    sun: Vec4,
    #[uniform(102)]
    daylight: Vec4,
    #[uniform(103)]
    sky: Vec4,
    #[uniform(104)]
    origin: Vec4,
    #[storage(105, read_only)]
    climate: Handle<ShaderBuffer>,
}

impl MaterialExtension for TreeSeasons {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/forest.wesl".into()
    }
}

type TreeMaterial = ExtendedMaterial<StandardMaterial, TreeSeasons>;

impl Plugin for ForestPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "forest.wesl");
        app.add_plugins(MaterialPlugin::<TreeMaterial>::default())
            .add_systems(
                Update,
                (collect_forest, draw_forest)
                    .chain()
                    .after(crate::terrain::refresh_foundations)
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
    seasons: Option<Vec2>,
    lighting: Option<(f32, f32)>,
    clearance_versions: Option<(u32, u32, u32)>,
    live_clearance: Option<Clearance>,
    planted: PlantedView,
    physical: Option<bool>,
}

struct Prototype {
    mesh: Handle<Mesh>,
    /// The same tree with rounded crown normals, for the physical sky of High and Ultra.
    soft: Handle<Mesh>,
    material: Handle<TreeMaterial>,
    level: usize,
}

struct TileView {
    entity: Entity,
    level: (usize, bool),
    drawn: Vec<usize>,
}

#[derive(Default)]
struct PlantedView {
    versions: Option<(u32, u32, u32)>,
    positions: Vec<f32>,
    next_refresh: u64,
    entity: Option<Entity>,
}

impl PlantedView {
    fn refresh(
        &mut self,
        world: &World,
        ground: &Ground,
        model: &Prototype,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        let tick = world.tick();
        let versions = clearance_versions(world);
        if self.versions == Some(versions) && tick < self.next_refresh {
            return;
        }
        let planted = world.planted_flat();
        if self.positions == planted
            && self
                .versions
                .is_some_and(|previous| previous.1 == versions.1)
            && tick < self.next_refresh
        {
            self.versions = Some(versions);
            return;
        }
        if planted.is_empty() {
            if let Some(entity) = self.entity.take() {
                commands.entity(entity).despawn();
            }
            self.versions = Some(versions);
            self.positions.clear();
            self.next_refresh = u64::MAX;
            return;
        }
        let Some(source) = meshes.get(&model.mesh) else {
            return;
        };
        let origin = ground.origin();
        let mut growing = false;
        let trees: Vec<_> = planted
            .chunks_exact(3)
            .map(|row| {
                let point = Vec2::new(row[0], row[1]);
                let local = point - origin;
                let progress =
                    ((tick as f32 - row[2]) / game_core::TREE_GROW_TICKS as f32).clamp(0.0, 1.0);
                growing |= progress < 1.0;
                let scale =
                    (0.18 + 0.82 * progress.powf(0.8)) * (0.85 + 0.3 * tree_seed(point)) * 0.9;
                let height = ground
                    .height(local)
                    .unwrap_or_else(|| world.height_at(point.x, point.y));
                Tree {
                    transform: Transform::from_xyz(local.x, height, local.y)
                        .with_rotation(Quat::from_rotation_y(
                            (point.x * 7.3 + point.y * 3.1) % 6.28,
                        ))
                        .with_scale(Vec3::splat(scale)),
                    tint: Vec3::ONE,
                    seasonal_seed: tree_seed((point * 0.25).floor()),
                    thinned: false,
                }
            })
            .collect();
        let Some(mesh) = batch_mesh(source, trees.iter()) else {
            return;
        };
        let mesh = Mesh3d(meshes.add(mesh));
        if let Some(entity) = self.entity {
            commands.entity(entity).insert(mesh);
        } else {
            self.entity = Some(
                commands
                    .spawn((
                        mesh,
                        MeshMaterial3d(model.material.clone()),
                        Transform::IDENTITY,
                        bevy::light::NotShadowCaster,
                    ))
                    .id(),
            );
        }
        self.versions = Some(versions);
        self.positions = planted;
        self.next_refresh = if growing {
            tick.saturating_add(12)
        } else {
            u64::MAX
        };
    }
}

fn draw_forest(
    mut commands: Commands,
    library: Option<Res<ModelLibrary>>,
    forest: Option<Res<Forest>>,
    (graphics, quality): (Res<Graphics>, Res<crate::graphics::Quality>),
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    fixed: Res<Time<Fixed>>,
    camera: Single<&Transform, With<Camera3d>>,
    gltf: Res<Assets<Gltf>>,
    gltf_nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    gltf_materials: Res<Assets<GltfMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
    mut views: Local<ForestViews>,
    (motion, physical): (Res<SceneMotion>, Res<crate::graphics::PhysicalSky>),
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
                let soft = meshes
                    .get(&primitive.mesh)
                    .and_then(rounded_crowns)
                    .map_or_else(|| primitive.mesh.clone(), |mesh| meshes.add(mesh));
                levels.push(Prototype {
                    level,
                    soft,
                    mesh: primitive.mesh.clone(),
                    material: materials.add(TreeMaterial {
                        base: StandardMaterial {
                            base_color_texture: texture,
                            perceptual_roughness: 1.0,
                            reflectance: 0.18,
                            ..default()
                        },
                        extension: TreeSeasons {
                            factors: Vec4::new(
                                0.0,
                                0.0,
                                (kind != 0) as u8 as f32,
                                (level != 0) as u8 as f32,
                            ),
                            sun: Vec4::ZERO,
                            daylight: Vec4::ZERO,
                            sky: Vec4::ZERO,
                            origin: forest.origin.extend(0.0).extend(0.0),
                            climate: motion.buffer.clone(),
                        },
                    }),
                });
            }
            prototypes.push(levels.try_into().ok().unwrap());
        }
        views.prototypes = prototypes.try_into().ok();
    }
    if views.physical != Some(physical.0) {
        // High and Ultra light every tree with Bevy's lights, let leaves pass light and let
        // nearer trees cast shadows; the tiles are drawn again with the matching meshes.
        if let Some(prototypes) = views.prototypes.as_ref() {
            for prototype in prototypes.iter().flatten() {
                if let Some(mut material) = materials.get_mut(&prototype.material) {
                    material.extension.factors.w =
                        (prototype.level != 0 && !physical.0) as u8 as f32;
                    material.base.diffuse_transmission = if physical.0 { 0.32 } else { 0.0 };
                    material.extension.origin.z = physical.0 as u8 as f32;
                }
            }
        }
        for view in std::mem::take(&mut views.tiles).into_values() {
            commands.entity(view.entity).despawn();
        }
        views.camera = None;
        views.physical = Some(physical.0);
    }
    let seasons = session.as_ref().map_or(Vec2::ZERO, |session| {
        let tick = session.world().tick();
        Vec2::new(
            crate::atmosphere::autumn(tick),
            crate::atmosphere::snow(tick),
        )
    });
    let Some(prototypes) = views.prototypes.as_ref() else {
        return;
    };
    let (phase, rain) = session.as_ref().map_or((0.5, 0.0), |session| {
        let tick = session.world().tick();
        let fraction = if session.is_running() {
            fixed.overstep_fraction()
        } else {
            0.0
        };
        (
            crate::atmosphere::day_phase(tick, fraction),
            crate::atmosphere::rain(tick),
        )
    });
    let light_changed = views.lighting.is_none_or(|(last, last_rain)| {
        (phase - last).abs() >= 0.0008 || (rain - last_rain).abs() >= 0.01
    });
    if views.seasons != Some(seasons) || light_changed {
        let sun = crate::atmosphere::sun_at(phase);
        let pi = std::f32::consts::PI;
        let daylight = sun.daylight
            * ((2.7 - 0.8 * sun.warm).lerp(0.55, sun.night) * (1.0 - 0.72 * rain) / pi);
        let ground = Color::srgb_u8(0x4a, 0x55, 0x30).to_linear();
        let sky = sun
            .sky
            .lerp(Vec3::new(ground.red, ground.green, ground.blue), 0.25)
            * (0.42_f32.lerp(0.24, sun.night) * (1.0 - 0.15 * rain) / pi);
        for prototype in prototypes.iter().flatten() {
            if let Some(mut material) = materials.get_mut(&prototype.material) {
                material.extension.factors.x = seasons.x;
                material.extension.factors.y = seasons.y;
                material.extension.sun = sun.ray.extend(0.0);
                material.extension.daylight = daylight.extend(0.0);
                material.extension.sky = sky.extend(0.0);
            }
        }
        views.seasons = Some(seasons);
        views.lighting = Some((phase, rain));
    }
    let active_versions = session
        .as_ref()
        .map(|session| clearance_versions(session.world()));
    let clearance_changed = active_versions != views.clearance_versions;
    if clearance_changed {
        views.live_clearance = session
            .as_ref()
            .filter(|_| active_versions != Some(forest.initial_versions))
            .map(|session| Clearance::for_trees(session.world()));
        views.clearance_versions = active_versions;
    }
    let views = &mut *views;
    if let Some(session) = session.as_ref() {
        let model = &views
            .prototypes
            .as_ref()
            .expect("three species were loaded")[1][1];
        views.planted.refresh(
            session.world(),
            scene.ground(),
            model,
            &mut commands,
            &mut meshes,
        );
    }
    let at = camera.translation;
    if !clearance_changed
        && !quality.is_changed()
        && views
            .camera
            .is_some_and(|previous| previous.distance_squared(at) < 12.0_f32.powi(2))
    {
        return;
    }
    views.camera = Some(at);
    let prototypes = views
        .prototypes
        .as_ref()
        .expect("three species were loaded");
    let clearance = views
        .live_clearance
        .as_ref()
        .unwrap_or(&forest.initial_clearance);
    let detail = quality.for_renderer(&graphics).forest_detail();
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
        } else if distance < detail * if old == Some(0) { 112.0 } else { 82.0 } {
            0
        } else if distance < detail * if old == Some(2) { 245.0 } else { 300.0 } {
            1
        } else {
            2
        };
        let thin = graphics.software && at.xz().distance_squared(centre) >= 120.0 * 120.0;
        let existing = views.tiles.get(key);
        let same_level = existing.is_some_and(|view| view.level == (level, thin));
        if same_level && !clearance_changed {
            continue;
        }
        let drawn: Vec<_> = trees
            .iter()
            .enumerate()
            .filter_map(|(id, tree)| {
                let point = tree.transform.translation.xz() + forest.origin;
                ((!thin || !tree.thinned) && !clearance.blocked(point)).then_some(id)
            })
            .collect();
        if drawn.is_empty() {
            if let Some(view) = views.tiles.remove(key) {
                commands.entity(view.entity).despawn();
            }
            continue;
        }
        if same_level && existing.is_some_and(|view| view.drawn == drawn) {
            continue;
        }
        let prototype = &prototypes[kind][level];
        let source = if physical.0 {
            &prototype.soft
        } else {
            &prototype.mesh
        };
        let Some(mesh) = meshes
            .get(source)
            .and_then(|mesh| batch_mesh(mesh, drawn.iter().map(|&id| &trees[id])))
        else {
            continue;
        };
        let bundle = (
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(prototype.material.clone()),
        );
        let entity = if let Some(view) = views.tiles.get_mut(key) {
            commands.entity(view.entity).insert(bundle);
            view.level = (level, thin);
            view.drawn = drawn;
            view.entity
        } else {
            let entity = commands.spawn((bundle, Transform::IDENTITY)).id();
            views.tiles.insert(
                *key,
                TileView {
                    entity,
                    level: (level, thin),
                    drawn,
                },
            );
            entity
        };
        // A tile can cross a detail boundary while its entity is still alive.
        if physical.0 && level < 2 {
            commands
                .entity(entity)
                .remove::<bevy::light::NotShadowCaster>();
        } else {
            commands.entity(entity).insert(bevy::light::NotShadowCaster);
        }
    }
}

/// Rounds the normals of a low-poly tree's crowns: each foliage vertex leans its
/// faceted normal toward the direction out from the middle of its clump, so a
/// crown shades like a mass of leaves rather than a cut gem. Trunks keep theirs.
fn rounded_crowns(source: &Mesh) -> Option<Mesh> {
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
    let indices: Vec<usize> = source.indices()?.iter().collect();
    let foliage = |i: usize| colors[i][1] > colors[i][0] + 0.02;
    // Weld vertices by position so flat-shaded faces join their neighbours, then
    // gather the foliage triangles into clumps.
    let mut parent: Vec<usize> = (0..positions.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut welded: BTreeMap<[i32; 3], usize> = BTreeMap::new();
    for (i, p) in positions.iter().enumerate() {
        let key = p.map(|v| (v * 1000.0).round() as i32);
        let first = *welded.entry(key).or_insert(i);
        let (a, b) = (find(&mut parent, first), find(&mut parent, i));
        parent[a] = b;
    }
    for triangle in indices.chunks_exact(3) {
        if triangle.iter().all(|&i| foliage(i)) {
            let a = find(&mut parent, triangle[0]);
            for &i in &triangle[1..] {
                let b = find(&mut parent, i);
                parent[b] = a;
            }
        }
    }
    let mut sums: BTreeMap<usize, (Vec3, f32)> = BTreeMap::new();
    for (i, p) in positions.iter().enumerate() {
        if foliage(i) {
            let root = find(&mut parent, i);
            let entry = sums.entry(root).or_default();
            entry.0 += Vec3::from_array(*p);
            entry.1 += 1.0;
        }
    }
    let rounded: Vec<[f32; 3]> = positions
        .iter()
        .zip(normals)
        .enumerate()
        .map(|(i, (p, n))| {
            let flat = Vec3::from_array(*n);
            if !foliage(i) {
                return *n;
            }
            let (sum, count) = sums[&find(&mut parent, i)];
            let outward = (Vec3::from_array(*p) - sum / count) * Vec3::new(1.0, 0.8, 1.0);
            let Some(outward) = outward.try_normalize() else {
                return *n;
            };
            (flat * 0.3 + outward * 0.7).normalize_or(flat).to_array()
        })
        .collect();
    let mut mesh = source.clone();
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, rounded);
    Some(mesh)
}

fn batch_mesh<'a>(source: &Mesh, trees: impl Iterator<Item = &'a Tree>) -> Option<Mesh> {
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
    for tree in trees {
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
        batch_colors.extend(colors.iter().map(|color| {
            let tint = Vec4::from_array(*color).truncate() * tree.tint;
            tint.extend(tree.seasonal_seed).to_array()
        }));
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
