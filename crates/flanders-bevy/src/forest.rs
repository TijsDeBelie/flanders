use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    thread::{self, JoinHandle},
};

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    camera::{
        primitives::{Aabb, MeshAabb},
        visibility::NoAutoAabb,
    },
    gltf::{Gltf, GltfMaterial, GltfMesh, GltfNode},
    light::NotShadowCaster,
    math::Vec3A,
    mesh::{Indices, MeshTag, MeshVertexAttribute, VertexAttributeValues},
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
    grass::{Clearance, Cleared},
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
    /// Where the player's village keeps the trees away now, once that is different from the start.
    live_clearance: Option<Clearance>,
    /// The same of the other villages.
    others: Vec<Arc<Clearance>>,
}

struct Tree {
    transform: Transform,
    tint: Vec3,
    seasonal_seed: f32,
    thinned: bool,
}

/// The tints of trees lie between these.
const TINTS: (f32, f32) = (0.6, 1.4);

/// A tree and the simpler one that takes its place farther off dissolve into each other in this time, in seconds. When it
/// began is told in parts of a second, and starts again after so many of them (as in `forest.wesl`).
const DISSOLVE: f32 = 0.6;
const MOMENTS: f32 = 16.0;
const ROUND: u32 = 127;
/// Farther than this between two pictures the camera did not fly there.
const JUMP: f32 = 60.0;

/// The part of a tag that tells that a tree has been coming or going since `now`.
fn dissolving(now: f32, going: bool) -> u32 {
    let moment = (now * MOMENTS) as u32 % ROUND + 1;
    (going as u32) << 30 | moment << 23
}

impl Tree {
    /// Its tint and season for `forest.wesl`, marked as a tree by itself.
    fn tag(&self) -> MeshTag {
        let part = |value: f32, most: f32| (value.clamp(0.0, 1.0) * most).round() as u32;
        let [red, green, blue] =
            self.tint.to_array().map(|tint| part((tint - TINTS.0) / (TINTS.1 - TINTS.0), 63.0));
        MeshTag::new(1 << 31 | part(self.seasonal_seed, 31.0) << 18 | blue << 12 | green << 6 | red)
    }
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
    #[cfg(test)]
    pub(crate) fn for_test(world: &World, ground: &Ground) -> Self {
        Self::new(world.map_seed(), Clearance::for_trees(world), clearance_versions(world), ground, ground)
    }

    fn clearance(&self) -> &Clearance {
        self.live_clearance.as_ref().unwrap_or(&self.initial_clearance)
    }

    /// Whether a tree at this place on the map has not been felled, and nothing was built there.
    fn stands(&self, point: Vec2) -> bool {
        !self.clearance().blocked(point) && !self.others.iter().any(|masks| masks.blocked(point))
    }

    /// Where the trees stand within `radius` of `centre` (scene coordinates), for the game
    /// that lives in the woods and for who walks there.
    pub(crate) fn trees_near(&self, centre: Vec2, radius: f32) -> Vec<Vec2> {
        let first = ((centre - radius) / TILE).floor().as_ivec2();
        let last = ((centre + radius) / TILE).floor().as_ivec2();
        (first.x..=last.x)
            .flat_map(|x| self.tiles.range((x, first.y, 0)..=(x, last.y, usize::MAX)))
            .flat_map(|(_, trees)| trees)
            .map(|tree| tree.transform.translation.xz())
            .filter(|&at| at.distance_squared(centre) < radius * radius && self.stands(at + self.origin))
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
            live_clearance: None,
            others: Vec::new(),
        }
    }
}

fn clearance_versions(world: &World) -> (u32, u32, u32) {
    (
        world.map_version(),
        world.terrain_version(),
        // (a wild place that is found clears its ground of trees)
        world.building_count() * 64 + world.neutrals_flat().len() as u32 / 4 % 64,
    )
}

fn tree_seed(point: Vec2) -> f32 {
    let value = point.dot(Vec2::new(12.9898, 78.233)).sin() * 43_758.547;
    value - value.floor()
}

pub struct ForestPlugin;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct TreeSeasons {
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
    fn vertex_shader() -> ShaderRef {
        "embedded://flanders_bevy/forest.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/forest.wesl".into()
    }

    fn enable_prepass() -> bool {
        // The main vertex shader bends real trees and rotates camera-facing impostors.
        // The standard prepass would write the original geometry and atlas coordinates.
        // Those silhouettes occlude the visible trees and ground in screen-space lighting.
        false
    }
}

pub(crate) type TreeMaterial = ExtendedMaterial<StandardMaterial, TreeSeasons>;

impl Plugin for ForestPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "forest.wesl");
        app.add_plugins(MaterialPlugin::<TreeMaterial>::default())
            .add_systems(Startup, load_tree_art)
            .add_systems(
                Update,
                (collect_forest, draw_forest, show_trees)
                    .chain()
                    .after(crate::terrain::refresh_foundations)
                    .before(crate::camera::sample_benchmark),
            );
    }
}

#[derive(Resource)]
struct TreeArtwork(Option<Handle<Gltf>>);

fn load_tree_art(
    mut commands: Commands,
    directory: Res<crate::pbr_textures::AssetDirectory>,
    server: Res<AssetServer>,
) {
    let path = "vegetation/trees.glb";
    commands.insert_resource(TreeArtwork(
        directory.0.join(path).is_file().then(|| server.load(path)),
    ));
}

#[derive(Default)]
struct ForestViews {
    checked_library: bool,
    prototypes: Option<[[Prototype; 3]; 3]>,
    native: BTreeMap<(usize, usize, bool), Prototype>,
    checked_native: bool,
    models: HashMap<AssetId<Mesh>, Model>,
    tiles: BTreeMap<(i32, i32, usize), TileView>,
    camera: Option<Vec3>,
    seasons: Option<Vec2>,
    lighting: Option<(f32, f32)>,
    clearance_versions: Option<(u32, u32, u32)>,
    gallery_centre: Option<Vec2>,
    /// The clearings of the other villages that were last drawn (`OtherClearings::version`).
    others: Option<u32>,
    planted: PlantedView,
    style: Option<(bool, bool, bool)>,
    /// The trees that are dissolving, until when, and what they are after it: their tag, or gone.
    dissolving: Vec<(f32, Entity, Option<u32>)>,
}

struct Prototype {
    mesh: Handle<Mesh>,
    /// The same tree with rounded crown normals, for the physical sky of High and Ultra.
    soft: Handle<Mesh>,
    material: Handle<TreeMaterial>,
    level: usize,
}

/// One tree that all trees of its sort are drawn with. A copy of it for every tree, as the far ones have, was some
/// 20 MB for a single tile near the camera: flying over the woods the game stood still for a moment every time.
#[derive(Clone)]
struct Model {
    mesh: Handle<Mesh>,
    bounds: Aabb,
}

impl Model {
    fn of(source: &Handle<Mesh>, models: &mut HashMap<AssetId<Mesh>, Self>, meshes: &mut Assets<Mesh>) -> Option<Self> {
        if let Some(model) = models.get(&source.id()) {
            return Some(model.clone());
        }
        let plain = Tree { transform: Transform::IDENTITY, tint: Vec3::ONE, seasonal_seed: 0.0, thinned: false };
        let mesh = batch_mesh(meshes.get(source)?, std::iter::once(&plain), false)?;
        let mut bounds = mesh.get_aabb()?;
        // (the wind bends it out of its own room)
        bounds.half_extents += Vec3A::ONE;
        let model = Self { mesh: meshes.add(mesh), bounds };
        models.insert(source.id(), model.clone());
        Some(model)
    }

    fn tree(&self, material: &Handle<TreeMaterial>, tree: &Tree) -> impl Bundle + use<> {
        let shape = (Mesh3d(self.mesh.clone()), MeshMaterial3d(material.clone()), self.bounds, NoAutoAabb);
        (shape, tree.transform, tree.tag())
    }
}

struct TileView {
    /// The trees one by one, or all of them in one piece.
    trees: Vec<Entity>,
    /// They are drawn one by one.
    alone: bool,
    level: (usize, bool),
    drawn: Vec<usize>,
}

impl TileView {
    fn leave(self, commands: &mut Commands) {
        for tree in self.trees {
            commands.entity(tree).despawn();
        }
    }

    /// Each piece and its tag: a tree by itself has one of its own.
    fn tags<'a>(&'a self, trees: &'a [Tree]) -> impl Iterator<Item = (Entity, u32)> + 'a {
        let alone = self.alone;
        self.trees.iter().enumerate().map(move |(i, &tree)| (tree, if alone { trees[self.drawn[i]].tag().value } else { 0 }))
    }
}

#[derive(Default)]
struct PlantedView {
    versions: Option<(u32, u32, u32)>,
    roadside: u32,
    positions: Vec<f32>,
    next_refresh: u64,
    model: Option<AssetId<Mesh>>,
    trees: Vec<Entity>,
}

impl PlantedView {
    fn refresh(
        &mut self,
        world: &World,
        ground: &Ground,
        roadside: &crate::roadside::Roadside,
        prototype: &Prototype,
        commands: &mut Commands,
        (models, meshes): (&mut HashMap<AssetId<Mesh>, Model>, &mut Assets<Mesh>),
    ) {
        let tick = world.tick();
        let versions = clearance_versions(world);
        if self.versions == Some(versions)
            && self.roadside == roadside.planted
            && tick < self.next_refresh
        {
            return;
        }
        let mut planted = world.planted_flat();
        // the trees along the roads came fully grown
        for at in roadside.all_trees() {
            planted.extend([at.x, at.y, -(game_core::TREE_GROW_TICKS as f32)]);
        }
        self.roadside = roadside.planted;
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
            for tree in self.trees.drain(..) {
                commands.entity(tree).despawn();
            }
            self.versions = Some(versions);
            self.positions.clear();
            self.next_refresh = u64::MAX;
            return;
        }
        let Some(model) = Model::of(&prototype.mesh, models, meshes) else {
            return;
        };
        let origin = ground.origin();
        let mut growing = false;
        let trees = planted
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
            });
        // While they grow only their size changes.
        let same_model = self.model.replace(model.mesh.id()) == Some(model.mesh.id());
        let mut standing = std::mem::take(&mut self.trees).into_iter();
        for tree in trees {
            self.trees.push(match standing.next() {
                Some(entity) if same_model => commands.entity(entity).insert((tree.transform, tree.tag())).id(),
                Some(entity) => commands.entity(entity).insert(model.tree(&prototype.material, &tree)).id(),
                None => commands.spawn((model.tree(&prototype.material, &tree), NotShadowCaster)).id(),
            });
        }
        for felled in standing {
            commands.entity(felled).despawn();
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

/// Hides the forests while the player has switched trees off.
fn show_trees(
    prefs: Res<crate::settings::Prefs>,
    mut trees: Query<&mut Visibility, With<MeshMaterial3d<TreeMaterial>>>,
    mut hidden: Local<bool>,
) {
    if prefs.trees && !*hidden {
        return;
    }
    *hidden = !prefs.trees;
    let wanted = if prefs.trees {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut trees {
        visibility.set_if_neq(wanted);
    }
}

fn draw_forest(
    mut commands: Commands,
    library: Option<Res<ModelLibrary>>,
    forest: Option<ResMut<Forest>>,
    (graphics, quality, options): (
        Res<Graphics>,
        Res<crate::graphics::Quality>,
        Res<crate::renderer_options::RendererOptions>,
    ),
    scene: Res<WorldScene>,
    session: Option<NonSend<Session>>,
    (fixed, roadside, others): (
        Res<Time<Fixed>>,
        Res<crate::roadside::Roadside>,
        Res<crate::scene::lands::OtherClearings>,
    ),
    camera: Single<&Transform, With<Camera3d>>,
    gltf: Res<Assets<Gltf>>,
    gltf_nodes: Res<Assets<GltfNode>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    gltf_materials: Res<Assets<GltfMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TreeMaterial>>,
    mut views: Local<ForestViews>,
    (time, motion, physical, artwork, server, gallery): (
        Res<Time>,
        Res<SceneMotion>,
        Res<crate::graphics::PhysicalSky>,
        Res<TreeArtwork>,
        Res<AssetServer>,
        Option<Res<crate::landmarks::LandmarkShot>>,
    ),
) {
    let Some(library) = library else { return };
    let Some(mut forest) = forest else { return };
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
    if !views.checked_native
        && let Some(handle) = artwork.0.as_ref()
        && server.is_loaded_with_dependencies(handle)
        && let Some(asset) = gltf.get(handle)
    {
        views.checked_native = true;
        for kind in 0..6 {
            for level in 0..4 {
                for winter in [false, true] {
                    if winter && kind < 2 {
                        continue;
                    }
                    let suffix = if winter { "-winter" } else { "" };
                    let name = format!("native-tree-{kind}-{level}{suffix}");
                    let source = asset
                        .named_nodes
                        .get(name.as_str())
                        .and_then(|node| gltf_nodes.get(node))
                        .and_then(|node| node.mesh.as_ref())
                        .and_then(|mesh| gltf_meshes.get(mesh))
                        .and_then(|mesh| mesh.primitives.first());
                    let Some(source) = source else { continue };
                    let card = level == 3;
                    let texture = source.material.as_ref().and_then(|material| {
                        gltf_materials.get(material)?.base_color_texture.clone()
                    });
                    if card && texture.is_none() {
                        continue;
                    }
                    // The simpler tree had not half the leaves of the one it takes the place of: the woods grew thin
                    // some way off, and full again when one came nearer.
                    let fuller = (level == 2 && !winter).then(|| meshes.get(&source.mesh).and_then(fuller_crown)).flatten();
                    let handle = fuller.map_or_else(|| source.mesh.clone(), |mesh| meshes.add(mesh));
                    let material = materials.add(TreeMaterial {
                        base: StandardMaterial {
                            base_color_texture: texture,
                            alpha_mode: if card {
                                AlphaMode::Mask(0.35)
                            } else {
                                AlphaMode::Opaque
                            },
                            cull_mode: None,
                            perceptual_roughness: 0.88,
                            reflectance: 0.16,
                            ..default()
                        },
                        extension: TreeSeasons {
                            factors: Vec4::new(0.0, 0.0, (kind >= 2) as u8 as f32, 0.0),
                            sun: Vec4::ZERO,
                            daylight: Vec4::ZERO,
                            sky: Vec4::ZERO,
                            origin: Vec4::new(
                                forest.origin.x,
                                forest.origin.y,
                                0.0,
                                if card { 2.0 } else { 1.0 },
                            ),
                            climate: motion.buffer.clone(),
                        },
                    });
                    views.native.insert(
                        (kind, level, winter),
                        Prototype {
                            mesh: handle.clone(),
                            soft: handle,
                            material,
                            level,
                        },
                    );
                }
            }
        }
        info!(
            "Loaded {} native tree and impostor templates",
            views.native.len()
        );
        views.lighting = None;
    }
    let quality_now = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Vegetation,
    );
    let native = quality_now != crate::graphics::Quality::Low && !views.native.is_empty();
    let winter = session
        .as_ref()
        .is_some_and(|session| session.world().season() == 3);
    let style = (physical.0, native, native && winter);
    if views.style != Some(style) {
        // High and Ultra light every tree with Bevy's lights, let leaves pass light and let
        // nearer trees cast shadows; the tiles are drawn again with the matching meshes.
        if let Some(prototypes) = views.prototypes.as_ref() {
            for prototype in prototypes.iter().flatten().chain(views.native.values()) {
                if let Some(mut material) = materials.get_mut(&prototype.material) {
                    // (only Low's nearest trees take the lamps' light too: the finer ones were white with it at High)
                    let painted = !physical.0 && (native || prototype.level != 0);
                    material.extension.factors.w = painted as u8 as f32;
                    material.base.diffuse_transmission = if physical.0 { 0.32 } else { 0.0 };
                    material.extension.origin.z = physical.0 as u8 as f32;
                }
            }
        }
        for view in std::mem::take(&mut views.tiles).into_values() {
            view.leave(&mut commands);
        }
        views.camera = None;
        views.planted.versions = None;
        views.style = Some(style);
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
        let spring = session.as_ref().map_or(0.0, |session| {
            let day = (session.world().tick() % 9600) as f32 / 240.0;
            crate::atmosphere::smooth(0.1, 2.0, day)
                * (1.0 - crate::atmosphere::smooth(3.0, 6.0, day))
        });
        for prototype in prototypes.iter().flatten().chain(views.native.values()) {
            if let Some(mut material) = materials.get_mut(&prototype.material) {
                material.extension.factors.x = seasons.x;
                material.extension.factors.y = seasons.y;
                material.extension.sun = sun.ray.extend(spring);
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
    // Only the tiles where something was cleared are made again: a house more is no reason to look at every tree.
    let mut cleared = match views.others {
        Some(version) if version == others.version => Cleared::default(),
        Some(version) if version + 1 == others.version => others.changed.clone(),
        _ => Cleared::All,
    };
    if views.others.replace(others.version) != Some(others.version) {
        forest.others.clone_from(&others.trees);
    }
    if active_versions != views.clearance_versions {
        let old = forest.live_clearance.take();
        forest.live_clearance = session
            .as_ref()
            .filter(|_| active_versions != Some(forest.initial_versions))
            .map(|session| Clearance::for_trees(session.world()));
        views.clearance_versions = active_versions;
        cleared.add(forest.clearance().since(old.as_ref().unwrap_or(&forest.initial_clearance)));
    }
    let forest = &*forest;
    let views = &mut *views;
    if let Some(session) = session.as_ref() {
        let original = &views
            .prototypes
            .as_ref()
            .expect("three species were loaded")[1][1];
        let model = if native {
            views.native.get(&(3, 1, winter)).unwrap_or(original)
        } else {
            original
        };
        views.planted.refresh(
            session.world(),
            scene.ground(),
            &roadside,
            model,
            &mut commands,
            (&mut views.models, &mut meshes),
        );
    }
    let now = time.elapsed_secs_wrapped();
    views.dissolving.retain(|&(until, tree, after)| {
        // (the clock of the graphics card starts again after an hour)
        let over = now >= until || until - now > 60.0;
        if over && let Ok(mut tree) = commands.get_entity(tree) {
            match after {
                Some(tag) => {
                    tree.try_insert(MeshTag::new(tag));
                }
                None => tree.try_despawn(),
            }
        }
        !over
    });
    let at = camera.translation;
    let gallery_centre = gallery.as_ref().map(|view| view.centre.xz());
    if gallery_centre != views.gallery_centre {
        cleared = Cleared::All;
    }
    views.gallery_centre = gallery_centre;
    if cleared.none()
        && !quality.is_changed()
        && !options.is_changed()
        && views
            .camera
            .is_some_and(|previous| previous.distance_squared(at) < 12.0_f32.powi(2))
    {
        return;
    }
    let gallery_view = gallery.as_ref().map(|view| {
        let (eye, target, _) = view.camera_pose();
        (view.centre.xz(), eye.xz(), target.xz() - eye.xz())
    });
    let flown = views.camera.replace(at).is_some_and(|last| last.distance(at) < JUMP) && gallery.is_none();
    let prototypes = views
        .prototypes
        .as_ref()
        .expect("three species were loaded");
    let detail = options
        .resolve(
            *quality,
            &graphics,
            crate::renderer_options::Group::Vegetation,
        )
        .forest_detail();
    for (key, trees) in &forest.tiles {
        let (x, z, kind) = *key;
        let species = native_species(x, z, kind);
        let bare = species >= 2 && winter;
        let centre = (Vec2::new(x as f32, z as f32) + Vec2::splat(0.5)) * TILE;
        let distance = at.distance(Vec3::new(
            centre.x,
            trees[0].transform.translation.y,
            centre.y,
        ));
        if distance > MAX_DISTANCE {
            if let Some(view) = views.tiles.remove(key) {
                view.leave(&mut commands);
            }
            continue;
        }
        let old = views.tiles.get(key).map(|view| view.level.0);
        let level = if native {
            // The full meshes are for street views, the cards for the large strategy view.
            if distance < detail * if old == Some(0) { 58.0 } else { 43.0 }
                && quality_now != crate::graphics::Quality::Medium
            {
                0
            } else if distance < detail * if old == Some(1) { 111.0 } else { 92.0 } {
                1
            } else if distance < detail * if old == Some(2) { 225.0 } else { 195.0 }
                || !views.native.contains_key(&(species, 3, bare))
            {
                2
            } else {
                3
            }
        } else if graphics.software {
            if distance < 70.0 { 1 } else { 2 }
        } else if distance < detail * if old == Some(0) { 112.0 } else { 82.0 } {
            0
        } else if distance < detail * if old.is_some_and(|old| old > 1) { 245.0 } else { 300.0 } {
            1
        } else if views.native.contains_key(&(species, 3, false)) {
            // (all trees up to the horizon with their real shape took a quarter of a gigabyte on the graphics card)
            3
        } else {
            2
        };
        let thin = graphics.software && at.xz().distance_squared(centre) >= 120.0 * 120.0;
        let existing = views.tiles.get(key);
        let same_level = existing.is_some_and(|view| view.level == (level, thin));
        let corner = Vec2::new(x as f32, z as f32) * TILE + forest.origin;
        if same_level && !cleared.within(corner, corner + Vec2::splat(TILE)) {
            continue;
        }
        let drawn: Vec<_> = trees
            .iter()
            .enumerate()
            .filter_map(|(id, tree)| {
                let point = tree.transform.translation.xz() + forest.origin;
                ((!thin || !tree.thinned)
                    && forest.stands(point)
                    && gallery_view.is_none_or(|(centre, eye, axis)| {
                        let local = point - forest.origin;
                        let along =
                            ((local - eye).dot(axis) / axis.length_squared()).clamp(0.0, 1.0);
                        centre.distance_squared(local) > 8.0_f32.powi(2)
                            && (eye + along * axis).distance_squared(local) > 4.0_f32.powi(2)
                    }))
                .then_some(id)
            })
            .collect();
        if drawn.is_empty() {
            if let Some(view) = views.tiles.remove(key) {
                view.leave(&mut commands);
            }
            continue;
        }
        if same_level && existing.is_some_and(|view| view.drawn == drawn) {
            continue;
        }
        let original = &prototypes[kind][level.min(2)];
        let prototype = if native || level == 3 {
            views
                .native
                .get(&(species, level, bare && native))
                .unwrap_or(original)
        } else {
            original
        };
        let source = if physical.0 {
            &prototype.soft
        } else {
            &prototype.mesh
        };
        let standing = drawn.iter().map(|&id| &trees[id]);
        // Far away there are thousands, of a few corners each: those are one piece for a whole tile.
        let alone = level < if native { 3 } else { 2 };
        let entities: Vec<Entity> = if alone {
            let Some(model) = Model::of(source, &mut views.models, &mut meshes) else {
                continue;
            };
            standing.map(|tree| commands.spawn(model.tree(&prototype.material, tree)).id()).collect()
        } else {
            let Some(mesh) = meshes.get(source).and_then(|mesh| batch_mesh(mesh, standing, prototype.level == 3)) else {
                continue;
            };
            let piece = (Mesh3d(meshes.add(mesh)), MeshMaterial3d(prototype.material.clone()), Transform::IDENTITY);
            vec![commands.spawn(piece).id()]
        };
        if !(physical.0 && level < 2) {
            for &tree in &entities {
                commands.entity(tree).insert(NotShadowCaster);
            }
        }
        let view = TileView { trees: entities, alone, level: (level, thin), drawn };
        let dissolve = flown && existing.is_some() && !same_level;
        if dissolve {
            for (tree, tag) in view.tags(trees) {
                commands.entity(tree).insert(MeshTag::new(tag | dissolving(now, false)));
                views.dissolving.push((now + DISSOLVE, tree, Some(tag)));
            }
        }
        match views.tiles.insert(*key, view) {
            Some(old) if dissolve => {
                for (tree, tag) in old.tags(trees) {
                    commands.entity(tree).insert(MeshTag::new(tag | dissolving(now, true)));
                    views.dissolving.push((now + DISSOLVE, tree, None));
                }
            }
            Some(old) => old.leave(&mut commands),
            None => {}
        }
    }
}

fn native_species(x: i32, z: i32, kind: usize) -> usize {
    let seed = tree_seed(Vec2::new(x as f32 + 13.0, z as f32 - 51.0));
    if kind == 0 {
        (seed > 0.5) as usize
    } else {
        2 + (seed * 4.0) as usize
    }
}

/// The same tree with every leaf once more, turned round the trunk.
fn fuller_crown(source: &Mesh) -> Option<Mesh> {
    let triple = |name: MeshVertexAttribute| match source.attribute(name) {
        Some(VertexAttributeValues::Float32x3(values)) => Some(values.clone()),
        _ => None,
    };
    let (mut positions, mut normals) = (triple(Mesh::ATTRIBUTE_POSITION)?, triple(Mesh::ATTRIBUTE_NORMAL)?);
    let Some(VertexAttributeValues::Float32x4(colors)) = source.attribute(Mesh::ATTRIBUTE_COLOR) else { return None };
    let mut colors = colors.clone();
    let mut indices: Vec<u32> = source.indices()?.iter().map(|i| i as u32).collect();
    let turn = Quat::from_rotation_y(2.1);
    let leaf = |i: u32| colors[i as usize][1] > colors[i as usize][0] * 1.12;
    let leaves: Vec<u32> = indices.chunks_exact(3).filter(|corners| corners.iter().all(|&i| leaf(i))).flatten().copied().collect();
    let mut copies = HashMap::<u32, u32>::new();
    for old in leaves {
        let new = *copies.entry(old).or_insert_with(|| {
            let i = old as usize;
            let at = turn * Vec3::from_array(positions[i]) * Vec3::new(0.94, 0.985, 0.94);
            positions.push(at.to_array());
            normals.push((turn * Vec3::from_array(normals[i])).to_array());
            colors.push(colors[i]);
            positions.len() as u32 - 1
        });
        indices.push(new);
    }
    let uv = match source.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(uv)) => {
            let mut all = uv.clone();
            let mut added: Vec<(u32, u32)> = copies.into_iter().map(|(old, new)| (new, old)).collect();
            added.sort_unstable();
            all.extend(added.into_iter().map(|(_, old)| uv[old as usize]));
            Some(all)
        }
        _ => None,
    };
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices));
    if let Some(uv) = uv {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    }
    Some(mesh)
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

fn batch_mesh<'a>(
    source: &Mesh,
    trees: impl Iterator<Item = &'a Tree>,
    impostor: bool,
) -> Option<Mesh> {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        source.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let Some(VertexAttributeValues::Float32x3(normals)) = source.attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return None;
    };
    let colors = match source.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(colors)) => Some(colors.as_slice()),
        _ if impostor => None,
        _ => return None,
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
    let mut batch_wind: Vec<[f32; 2]> = Vec::new();
    let mut batch_indices = Vec::new();
    let vertical_centre = if impostor {
        let min = positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let max = positions
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max);
        (min + max) * 0.5
    } else {
        0.0
    };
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
        batch_colors.extend(positions.iter().enumerate().map(|(index, _)| {
            let color = colors.map_or(Vec3::ONE, |colors| {
                Vec4::from_array(colors[index]).truncate()
            });
            let tint = color * tree.tint;
            let extra = if impostor {
                t.translation.y + vertical_centre * t.scale.y
            } else {
                tree.seasonal_seed
            };
            tint.extend(extra).to_array()
        }));
        if impostor {
            batch_wind.extend(std::iter::repeat_n(
                t.translation.xz().to_array(),
                positions.len(),
            ));
        } else if let Some(colors) = colors {
            batch_wind.extend(positions.iter().zip(colors).map(|(position, color)| {
                [
                    position[1].max(0.0) * t.scale.y,
                    (color[1] > color[0] * 1.12) as u8 as f32,
                ]
            }));
        }
        // Bevy's PBR shaders expect the first set when a mesh supplies a second.
        match uv {
            Some(uv) => batch_uv.extend(uv),
            None => batch_uv.extend(std::iter::repeat_n([0.0; 2], positions.len())),
        }
        batch_indices.extend(indices.iter().map(|index| offset + index as u32));
    }
    let batch_indices = if batch.len() <= usize::from(u16::MAX) {
        Indices::U16(batch_indices.into_iter().map(|index| index as u16).collect())
    } else {
        Indices::U32(batch_indices)
    };
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, batch)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, batch_normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, batch_colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, batch_uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, batch_wind)
        .with_inserted_indices(batch_indices),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sapling() -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [0.0, 2.0, 1.0]])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 3])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.2, 0.6, 0.1, 1.0]; 3])
            .with_inserted_indices(Indices::U32(vec![0, 1, 2]))
    }

    #[test]
    fn the_tag_of_a_tree_holds_its_tint_and_season() {
        for (tint, season) in [(Vec3::ONE, 0.0), (Vec3::new(0.82, 1.21, 0.69), 0.4), (Vec3::new(1.22, 0.86, 1.16), 0.999)] {
            let tag = Tree { transform: Transform::IDENTITY, tint, seasonal_seed: season, thinned: false }.tag().value;
            assert_eq!(tag >> 31, 1, "a tree by itself");
            // as `forest.wesl` reads it
            let part = |shift: u32| 0.6 + 0.8 * ((tag >> shift) & 63) as f32 / 63.0;
            assert!((Vec3::new(part(0), part(6), part(12)) - tint).abs().max_element() < 0.0065, "{tint}");
            assert!((((tag >> 18) & 31) as f32 / 31.0 - season).abs() < 0.017);
            // (it stands still: there is room beside it for one that dissolves)
            assert_eq!(tag >> 23 & 255, 0);
            for (now, going) in [(0.0, false), (3.7, true), (3599.9, false)] {
                let both = tag | dissolving(now, going);
                assert_eq!((both >> 31, both & 0x7f_ffff), (1, tag & 0x7f_ffff));
                assert_eq!((both >> 30 & 1 == 1, (both >> 23 & 127) - 1), (going, (now * MOMENTS) as u32 % ROUND));
            }
        }
        assert!(include_str!("forest.wesl").contains("color.rgb * (0.6 + 0.8 * tint)"));
    }

    #[test]
    fn a_fuller_crown_has_every_leaf_twice_and_one_trunk() {
        let brown = [0.4, 0.3, 0.2, 1.0];
        let green = [0.2, 0.6, 0.1, 1.0];
        let tree = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [0.1, 2.0, 0.0], [0.0, 2.0, 0.1], [1.0, 3.0, 0.0], [1.4, 3.2, 0.0], [1.0, 3.2, 0.4]])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 6])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![brown, brown, brown, green, green, green])
            .with_inserted_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));
        let fuller = fuller_crown(&tree).unwrap();
        assert_eq!(fuller.indices().unwrap().iter().collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        let positions = fuller.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
        assert_eq!(positions.len(), 9);
        let (old, new) = (Vec3::from_array(positions[3]), Vec3::from_array(positions[6]));
        assert!(old.distance(new) > 1.0 && (old.xz().length() * 0.94 - new.xz().length()).abs() < 1e-4);
    }

    #[test]
    fn the_trees_near_a_spot_are_found_by_their_tile() {
        let mut tiles: BTreeMap<_, Vec<Tree>> = BTreeMap::new();
        for step in 0..900 {
            let at = Vec2::new((step % 30) as f32 * 17.0 - 250.0, (step / 30) as f32 * 17.0 - 250.0);
            let tile = (at / TILE).floor().as_ivec2();
            tiles.entry((tile.x, tile.y, step as usize % 3)).or_default().push(Tree {
                transform: Transform::from_xyz(at.x, 1.0, at.y),
                tint: Vec3::ONE,
                seasonal_seed: 0.0,
                thinned: false,
            });
        }
        let all: Vec<Vec2> = tiles.values().flatten().map(|tree| tree.transform.translation.xz()).collect();
        let forest = Forest { tiles, origin: Vec2::ZERO, initial_clearance: Clearance::default(), initial_versions: (0, 0, 0), live_clearance: None, others: vec![] };
        for (centre, radius) in [(Vec2::ZERO, 36.0), (Vec2::new(-190.0, 70.0), 130.0), (Vec2::new(900.0, 0.0), 50.0)] {
            let near = all.iter().filter(|at| at.distance_squared(centre) < radius * radius).count();
            assert_eq!(forest.trees_near(centre, radius).len(), near);
        }
    }

    #[test]
    fn all_trees_of_a_sort_share_one_mesh() {
        let mut meshes = Assets::<Mesh>::default();
        let source = meshes.add(sapling());
        let mut models = HashMap::new();
        let model = Model::of(&source, &mut models, &mut meshes).unwrap();
        let again = Model::of(&source, &mut models, &mut meshes).unwrap();
        assert_eq!((model.mesh.id(), meshes.len()), (again.mesh.id(), 2));
        let mesh = meshes.get(&model.mesh).unwrap();
        assert_eq!(mesh.count_vertices(), 3);
        // the wind needs to know how high a leaf is, and that it is one
        let Some(VertexAttributeValues::Float32x2(wind)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { panic!("no wind") };
        assert_eq!(wind[1], [2.0, 1.0]);
        assert!(model.bounds.max().y > 2.5, "there is room to bend");
    }
}
