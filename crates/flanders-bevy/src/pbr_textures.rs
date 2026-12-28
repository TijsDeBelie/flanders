//! Photo-scanned PBR texture sets for Medium through Ultra.
//!
//! The browser paints its building textures at 256–512 pixels on a canvas.
//! When `tools/assets/bevy-textures.mjs` has put Poly Haven's CC0 sets in
//! `assets/textures`, the building maps use 1K, 2K and 4K according to the preset:
//! albedo, normal map and the packed occlusion/roughness/metal map, which feeds
//! both Bevy's occlusion and metallic-roughness slots. Each set is brought towards
//! the average colour of the painted texture it replaces, so the village keeps its
//! palette. It does not go all the way (`SetSpec::light` and `hue`): the photo's own
//! colours, such as grey mortar between red bricks, are what makes it look real.
//! Low keeps the painted textures, as the browser draws them.
//!
//! Source maps are read on demand and released as each processed map is prepared. The GPU gets the result,
//! block-compressed (texture_compression.rs) once a compressed copy exists on disk.

use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use bevy::{
    asset::{AssetEvent, LoadState, RenderAssetUsages},
    image::{CompressedImageFormats, ImageLoaderSettings, ImageSampler, ImageType},
    math::Affine2,
    pbr::ParallaxMappingMethod,
    prelude::*,
    render::render_resource::TextureFormat,
    tasks::{AsyncComputeTaskPool, Task},
};

use futures_lite::future::{block_on, poll_once};

use crate::{
    building_surfaces::BuildingMaterial,
    building_textures::Kind,
    graphics::Quality,
    scene::Graphics,
    texture_compression::{self, Target},
    wall_wear::{Wall, Wear},
};

/// How processed maps reach the GPU: block-compressed copies from `directory` when the GPU
/// reads BC formats, otherwise RGBA8.
struct Upload<'a> {
    directory: Option<&'a Path>,
    compressed: bool,
}

impl Upload<'_> {
    fn copy(&self, folder: &str, map: &str, size: u32, key: u64, target: Target) -> Option<PathBuf> {
        let directory = self.directory.filter(|_| self.compressed)?;
        Some(texture_compression::cache_path(
            &directory.join("textures").join(folder),
            map,
            size,
            (key, target),
        ))
    }

    /// Whether an earlier start made the copies of a building set at this size.
    fn is_made(&self, set: usize, size: u32) -> bool {
        let targets = [Target::Bc7, Target::Bc5, Target::Bc7];
        MAPS.into_iter().zip(targets).all(|(map, target)| {
            let key = building_key(self.directory, &SETS[set], map);
            self.copy(SETS[set].folder, map, size, key, target).is_some_and(|path| path.is_file())
        })
    }

    /// The copy of a building map that an earlier start made.
    fn ready(&self, folder: &str, map: &str, (size, colour): (u32, bool), key: u64, target: Target) -> Option<Image> {
        let path = self.copy(folder, map, size, key, target)?;
        let mut like = Image {
            sampler: repeated(),
            ..default()
        };
        let descriptor = &mut like.texture_descriptor;
        (descriptor.size.width, descriptor.size.height) = (size, size);
        descriptor.mip_level_count = size.ilog2() + 1;
        descriptor.format = if colour {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        };
        texture_compression::load(&path, &like, target)
    }

    /// Gives `image` (processed and mipmapped) its GPU form: the compressed copy if one was
    /// made before, else the image itself while a background thread makes that copy. The 4K maps are
    /// compressed at once.
    fn finish(
        &self,
        mut image: Image,
        folder: &str,
        map: &str,
        size: u32,
        key: u64,
        target: Target,
    ) -> Image {
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let Some(path) = self.copy(folder, map, size, key, target) else {
            return image;
        };
        if let Some(compressed) = texture_compression::load(&path, &image, target) {
            return compressed;
        }
        if size > SHOWN_FIRST {
            // (nobody waits for these, and as they are they would fill the memory of the graphics card)
            return match texture_compression::compress(&image, target) {
                Ok(compressed) => {
                    if let Err(error) = texture_compression::save(&path, &compressed) {
                        warn!("Could not keep the compressed {}: {error}", path.display());
                    }
                    compressed
                }
                Err(error) => {
                    warn!("Could not compress {}: {error}", path.display());
                    image
                }
            };
        }
        let source = image.clone();
        bevy::tasks::AsyncComputeTaskPool::get()
            .spawn(async move {
                match texture_compression::compress(&source, target) {
                    Ok(compressed) => {
                        if let Err(error) = texture_compression::save(&path, &compressed) {
                            warn!("Could not keep the compressed {}: {error}", path.display());
                        }
                    }
                    Err(error) => warn!("Could not compress {}: {error}", path.display()),
                }
            })
            .detach();
        image
    }
}

/// A stable key for what goes into a processed map: the source file and what is done to it.
fn source_key(directory: Option<&Path>, folder: &str, map: &str, recipe: impl std::hash::Hash) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (folder, map, recipe).hash(&mut hasher);
    if let Some(meta) = directory.and_then(|d| {
        std::fs::metadata(d.join("textures").join(folder).join(format!("{map}.jpg"))).ok()
    }) {
        meta.len().hash(&mut hasher);
    }
    hasher.finish()
}

fn bits(colour: Vec3) -> [u32; 3] {
    colour.to_array().map(f32::to_bits)
}

/// Goes up when the same photo and settings come out differently, so that copies made before are not used.
const RECIPE: u32 = 2;

/// A painted texture with a photo replacement: its name in the model library, the
/// folder of its photos, how many times the photo repeats over one painted tile, and whether
/// it must turn a quarter so planks and rows run the painted way.
struct SetSpec {
    name: &'static str,
    folder: &'static str,
    /// The average colour of the painted texture (sRGB).
    painted: [u8; 3],
    scale: f32,
    turn: bool,
    /// How far the photo goes towards the painted brightness and hue: 0 leaves it as it is, 1 gives it the painted average.
    light: f32,
    hue: f32,
    /// Below 1 the colours are duller than in the photo.
    vivid: f32,
    wear: Option<Wall>,
}

impl SetSpec {
    /// What the photo's linear colour is multiplied by, from the painted and the photographed average.
    fn gain(&self, painted: Vec3, photo: Vec3) -> Vec3 {
        let luminance = |colour: Vec3| colour.dot(Vec3::new(0.2126, 0.7152, 0.0722)).max(1e-4);
        let whole = painted / photo.max(Vec3::splat(1e-4));
        let light = luminance(painted) / luminance(photo);
        (whole / light).powf(self.hue) * light.powf(self.light)
    }
}

const SETS: &[SetSpec] = &[
    SetSpec {
        name: "stone",
        folder: "stone",
        painted: [150, 144, 133],
        scale: 0.45,
        turn: false,
        light: 0.8,
        hue: 0.3,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "darkstone",
        folder: "darkstone",
        painted: [106, 103, 99],
        scale: 0.4,
        turn: false,
        light: 0.85,
        hue: 0.5,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "brick",
        folder: "brick",
        painted: [151, 80, 61],
        scale: 0.4,
        turn: false,
        light: 0.6,
        hue: 0.2,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "cobble",
        folder: "cobble",
        painted: [105, 99, 90],
        scale: 1.0,
        turn: false,
        light: 0.8,
        hue: 0.4,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "wood",
        folder: "wood",
        painted: [119, 82, 54],
        scale: 0.67,
        turn: false,
        light: 0.9,
        hue: 0.55,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "darkwood",
        folder: "darkwood",
        painted: [75, 53, 38],
        scale: 0.85,
        turn: true,
        light: 1.0,
        hue: 0.6,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "thatch",
        folder: "thatch",
        painted: [166, 138, 86],
        scale: 0.5,
        turn: false,
        light: 0.85,
        hue: 0.68,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "tile",
        folder: "tile",
        painted: [168, 84, 55],
        scale: 0.5,
        turn: false,
        light: 0.45,
        hue: 0.0,
        vivid: 0.68,
        wear: None,
    },
    SetSpec {
        name: "slate",
        folder: "slate",
        painted: [81, 90, 105],
        scale: 0.3,
        turn: false,
        light: 0.9,
        hue: 0.55,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "plaster",
        folder: "plaster",
        painted: [234, 226, 206],
        scale: 0.5,
        turn: false,
        light: 0.4,
        hue: 0.7,
        vivid: 1.0,
        wear: Some(Wall::Plaster),
    },
    SetSpec {
        name: "mud",
        folder: "mud",
        painted: [171, 142, 102],
        scale: 0.5,
        turn: false,
        light: 0.68,
        hue: 0.7,
        vivid: 1.0,
        wear: Some(Wall::Mud),
    },
    SetSpec {
        name: "ashlar",
        folder: "mud",
        painted: [140, 129, 109],
        scale: 0.5,
        turn: false,
        light: 1.0,
        hue: 1.0,
        vivid: 1.0,
        wear: Some(Wall::Blocks),
    },
    SetSpec {
        name: "limestone",
        folder: "mud",
        painted: [140, 129, 109],
        scale: 0.5,
        turn: false,
        light: 1.0,
        hue: 1.0,
        vivid: 1.0,
        wear: Some(Wall::Dressed),
    },
    SetSpec {
        name: "gravel",
        folder: "ground-gravel",
        painted: [184, 170, 137],
        scale: 0.5,
        turn: false,
        light: 0.5,
        hue: 0.3,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: LAWN,
        folder: "ground-grass",
        painted: [111, 130, 65],
        scale: 0.5,
        turn: false,
        light: 0.8,
        hue: 0.8,
        vivid: 1.0,
        wear: None,
    },
    SetSpec {
        name: "soil",
        folder: "ground-earth",
        painted: [89, 74, 53],
        scale: 0.5,
        turn: false,
        light: 0.6,
        hue: 0.4,
        vivid: 1.0,
        wear: None,
    },
];

/// The yard of a castle and other level ground that belongs to a building has a plain colour in the models: the sets
/// it is shown with, and those colours. (It looked like a painted floor beside the real grass.)
const LAWN: &str = "lawn";
const YARDS: [(&str, [f32; 3]); 3] =
    [(LAWN, [0.158, 0.224, 0.052]), (LAWN, [0.184, 0.234, 0.062]), ("gravel", [0.427, 0.336, 0.224])];

/// The set for the level ground of a building, by the plain colour it has.
fn yard(base: &StandardMaterial) -> Option<usize> {
    let colour = base.base_color.to_linear().to_vec3();
    let (name, _) = YARDS.iter().find(|(_, plain)| colour.abs_diff_eq(Vec3::from(*plain), 0.002))?;
    SETS.iter().position(|spec| base.perceptual_roughness > 0.98 && spec.name == *name)
}

const MAPS: [&str; 3] = ["albedo", "normal", "arm"];

/// Where the game's assets are on disk.
#[derive(Resource, Clone)]
pub(crate) struct AssetDirectory(pub PathBuf);

/// The loaded photo sets and the material changes made with them.
#[derive(Resource, Default)]
pub(crate) struct PhotoSets {
    loading: Vec<usize>,
    /// Painted base-colour texture → set index, once the model library is known.
    painted: HashMap<AssetId<Image>, usize>,
    /// For each painted texture, by its name, a material that shows it and nothing else.
    plain: HashMap<String, Handle<bevy::gltf::GltfMaterial>>,
    /// Processed sets by (set, edge length).
    ready: HashMap<(usize, u32), [Handle<Image>; 3]>,
    building_jobs: Vec<(usize, u32, Task<Option<[Image; 3]>>)>,
    attempted: HashSet<(usize, u32)>,
    /// Whether an earlier start made the 4K maps, once that was looked up.
    large_made: Option<bool>,
    /// Whether the height pictures were asked for: only High and Ultra look at them.
    heights: bool,
    relief: HashMap<usize, Handle<Image>>,
    relief_ready: HashMap<usize, Handle<Image>>,
    /// The painted textures each changed material had before.
    originals: HashMap<AssetId<BuildingMaterial>, Original>,
    applied: Option<u32>,
    /// The ground's grass, earth and rock layers, each as albedo, normal and arm.
    ground: Option<[&'static str; crate::ground_material::GROUND_LAYERS]>,
    ground_heights: [Option<Handle<Image>>; crate::ground_material::GROUND_LAYERS],
    /// The ground layers stacked into arrays, by edge length.
    ground_ready: HashMap<u32, [Handle<Image>; 3]>,
    ground_applied: Option<Option<u32>>,
    ground_job: Option<(u32, Task<Option<[Image; 3]>>)>,
}

impl PhotoSets {
    /// Has the model library told its textures' names yet?
    pub(crate) fn names_known(&self) -> bool {
        !self.painted.is_empty()
    }

    /// A material of the buildings with this painted texture (`limestone`, `slate`), for what is built in code.
    pub(crate) fn source(&self, name: &str) -> Option<Handle<bevy::gltf::GltfMaterial>> {
        self.plain.get(name).cloned()
    }

    /// Is this the material of the clay roof tiles, painted or photographed?
    pub(crate) fn is_roof_tile(
        &self,
        id: AssetId<BuildingMaterial>,
        material: &BuildingMaterial,
    ) -> bool {
        let set = self.originals.get(&id).map(|original| original.set).or_else(|| {
            let texture = material.base.base_color_texture.as_ref()?;
            self.painted.get(&texture.id()).copied()
        });
        set.is_some_and(|set| SETS[set].name == "tile")
    }
    pub(crate) fn ready_for(&self, quality: Quality) -> bool {
        let buildings_ready = self.loading.is_empty()
            || self.painted.is_empty()
            || self.applied == building_size(quality)
            || self.applied == Some(SHOWN_FIRST) && building_size(quality) > self.applied;
        let ground_ready =
            self.ground.is_none() || self.ground_applied == Some(ground_size(quality));
        buildings_ready && ground_ready
    }

    pub(crate) fn fraction_prepared(&self, quality: Quality) -> f32 {
        if self.ready_for(quality) {
            return 1.0;
        }
        let size = building_size(quality);
        let buildings =
            if self.loading.is_empty() || self.painted.is_empty() || self.applied == size {
                1.0
            } else {
                let complete = self
                    .attempted
                    .iter()
                    .filter(|(_, edge)| Some(*edge) == size)
                    .count();
                complete as f32 / self.loading.len() as f32
            };
        let ground = self.ground.is_none() || self.ground_applied == Some(ground_size(quality));
        (0.7 * buildings + if ground { 0.3 } else { 0.0 }).min(0.99)
    }

    pub(crate) fn relief_images<'a>(&self, images: &'a Assets<Image>) -> Option<[&'a Image; 3]> {
        Some([
            images.get(self.ground_heights[0].as_ref()?)?,
            images.get(self.ground_heights[1].as_ref()?)?,
            images.get(self.ground_heights[2].as_ref()?)?,
        ])
    }
}

#[derive(Clone)]
struct Original {
    set: usize,
    normal: Option<Handle<Image>>,
    /// None for a yard, which has a plain colour.
    base: Option<Handle<Image>>,
    colour: Color,
    uv: Affine2,
    anisotropy: f32,
}

pub(crate) struct PbrTexturesPlugin;

impl Plugin for PbrTexturesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhotoSets>()
            // At start, or on the title screen once the game's art is known to be complete.
            .add_systems(
                Update,
                load_sets.run_if(resource_exists_and_changed::<AssetDirectory>),
            )
            .add_systems(PostUpdate, ((read_heights, find_painted, apply).chain(), apply_ground));
    }
}

/// Reads how deep the stones, tiles and grass are when a preset shows it, and lets go of it when none does.
fn read_heights(
    server: Res<AssetServer>,
    directory: Option<Res<AssetDirectory>>,
    (quality, graphics, options): (Res<Quality>, Res<Graphics>, Res<crate::renderer_options::RendererOptions>),
    mut sets: ResMut<PhotoSets>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(directory) = directory else { return };
    let wanted = !graphics.software
        && options.resolve(*quality, &graphics, crate::renderer_options::Group::Textures).enhanced();
    if sets.heights != wanted && !sets.loading.is_empty() {
        let sets = &mut *sets;
        sets.heights = wanted;
        sets.relief.clear();
        sets.ground_heights = default();
        if !wanted {
            return;
        }
        let height = |name: &str| {
            let path = format!("textures/{name}/height.jpg");
            directory.0.join(&path).is_file().then(|| {
                server
                    .load_builder()
                    .with_settings(|settings: &mut ImageLoaderSettings| {
                        settings.is_srgb = false;
                        settings.asset_usage = RenderAssetUsages::MAIN_WORLD;
                    })
                    .load(path)
            })
        };
        for &set in &sets.loading {
            let deep = ["stone", "darkstone", "brick", "cobble", "tile", "slate", "thatch"].contains(&SETS[set].name);
            if deep && let Some(map) = height(SETS[set].folder) {
                sets.relief.insert(set, map);
            }
        }
        if sets.ground.is_some() {
            for (kept, name) in sets.ground_heights.iter_mut().zip(crate::ground_material::PHOTO_LAYERS).take(3) {
                *kept = height(name);
            }
        }
    }
    // A height is one number: the picture has it three times, and a fourth that says nothing.
    for map in sets.ground_heights.iter().flatten() {
        if images.get(map).is_some_and(|map| map.texture_descriptor.format == TextureFormat::Rgba8Unorm)
            && let Some(mut map) = images.get_mut(map)
        {
            map.data = map.data.take().map(|data| data.into_iter().step_by(4).collect());
            map.texture_descriptor.format = TextureFormat::R8Unorm;
        }
    }
}

fn load_sets(
    directory: Option<Res<AssetDirectory>>,
    graphics: Res<Graphics>,
    mut sets: ResMut<PhotoSets>,
) {
    let Some(directory) = directory else { return };
    if graphics.software {
        return;
    }
    let available = |name: &str| {
        let folder = directory.0.join("textures").join(name);
        MAPS.iter()
            .all(|map| folder.join(format!("{map}.jpg")).is_file())
    };
    for (index, spec) in SETS.iter().enumerate() {
        if available(spec.folder) {
            sets.loading.push(index);
        }
    }
    let names = crate::ground_material::PHOTO_LAYERS;
    let ground = names.map(available);
    if ground[..3].iter().all(|found| *found) {
        let fallback = [0, 1, 2, 1, 1, 2, 1];
        sets.ground = Some(std::array::from_fn(|i| {
            names[if ground[i] { i } else { fallback[i] }]
        }));
    }
    if !sets.loading.is_empty() {
        info!("Found {} photo texture sets", sets.loading.len());
    }
}

/// Names the model library's textures from its glTF header, and so finds the painted
/// textures that have a photo set.
fn find_painted(
    library: Option<Res<crate::scene::ModelLibrary>>,
    native: Option<Res<crate::scene::NativeBuildingLibrary>>,
    // The same files while the title screen is still up, before the village uses them.
    early: Option<Res<crate::opening::EarlyModels>>,
    directory: Option<Res<AssetDirectory>>,
    gltfs: Res<Assets<Gltf>>,
    materials: Res<Assets<bevy::gltf::GltfMaterial>>,
    mut sets: ResMut<PhotoSets>,
    mut done: Local<HashSet<AssetId<Gltf>>>,
) {
    if sets.loading.is_empty() {
        return;
    }
    let Some(directory) = directory else { return };
    for (library, path) in [
        (
            library
                .as_ref()
                .map(|library| &library.0)
                .or(early.as_ref().and_then(|early| early.models.as_ref())),
            crate::scene::MODEL_LIBRARY,
        ),
        (
            native
                .as_ref()
                .map(|library| &library.0)
                .or(early.as_ref().and_then(|early| early.buildings.as_ref())),
            crate::scene::NATIVE_BUILDINGS,
        ),
    ] {
        let Some(library) = library else { continue };
        let Some(asset) = gltfs.get(library) else {
            continue;
        };
        if !done.insert(library.id()) {
            continue;
        }
        name_painted(
            asset,
            &directory.0.join(path),
            &materials,
            &mut sets,
        );
    }
}

fn name_painted(
    gltf: &Gltf,
    path: &Path,
    materials: &Assets<bevy::gltf::GltfMaterial>,
    sets: &mut PhotoSets,
) {
    let names = match texture_names(path) {
        Ok(names) => names,
        Err(error) => {
            warn!("Could not read the model library's texture names: {error}");
            return;
        }
    };
    for handle in &gltf.materials {
        let Some(material) = materials.get(handle) else {
            continue;
        };
        let Some(texture) = &material.base_color_texture else {
            continue;
        };
        let Some(index) = texture
            .path()
            .and_then(|path| path.label().map(str::to_owned))
            .and_then(|label| label.strip_prefix("Texture")?.parse::<usize>().ok())
        else {
            continue;
        };
        let Some(name) = names.get(index) else {
            continue;
        };
        if let Some(set) = SETS.iter().position(|spec| spec.name == name) {
            sets.painted.insert(texture.id(), set);
        }
        if material.base_color.to_linear().to_vec3().min_element() > 0.99 {
            sets.plain.entry(name.clone()).or_insert_with(|| handle.clone());
        }
    }
}

/// The materials of a file of models that have a painted texture and no colour of their own, by the texture's name.
pub(crate) fn painted_sources(gltf: &Gltf, path: &Path, materials: &Assets<bevy::gltf::GltfMaterial>) -> HashMap<String, Handle<bevy::gltf::GltfMaterial>> {
    let mut sets = PhotoSets::default();
    name_painted(gltf, path, materials, &mut sets);
    sets.plain
}

/// The `name` of each texture in a binary glTF file, by index.
fn texture_names(path: &Path) -> Result<Vec<String>, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let mut header = [0u8; 20];
    file.read_exact(&mut header)
        .map_err(|error| error.to_string())?;
    if &header[..4] != b"glTF" || &header[16..20] != b"JSON" {
        return Err("not a binary glTF file".into());
    }
    let length = u32::from_le_bytes(header[12..16].try_into().expect("four bytes")) as usize;
    let mut json = vec![0; length];
    file.read_exact(&mut json)
        .map_err(|error| error.to_string())?;
    let document: serde_json::Value =
        serde_json::from_slice(&json).map_err(|error| error.to_string())?;
    Ok(document["textures"]
        .as_array()
        .map(|textures| {
            textures
                .iter()
                .map(|texture| texture["name"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default())
}

fn ground_size(quality: Quality) -> Option<u32> {
    match quality {
        Quality::Low => None,
        Quality::Medium => Some(512),
        Quality::High => Some(1024),
        Quality::Ultra => Some(2048),
    }
}

/// Making the 4K maps of Ultra takes a minute the first time: until they are there the village stands in these.
const SHOWN_FIRST: u32 = 2048;

fn building_size(quality: Quality) -> Option<u32> {
    match quality {
        Quality::Low => None,
        Quality::Medium => Some(1024),
        Quality::High => Some(2048),
        Quality::Ultra => Some(4096),
    }
}

#[allow(clippy::too_many_arguments)]
fn apply(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    server: Res<AssetServer>,
    mut sets: ResMut<PhotoSets>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<BuildingMaterial>>,
    mut added: MessageReader<AssetEvent<BuildingMaterial>>,
    mut pending: Local<bool>,
    directory: Option<Res<AssetDirectory>>,
    formats: Option<Res<bevy::image::CompressedImageFormatSupport>>,
) {
    let new_materials = added
        .read()
        .any(|event| matches!(event, AssetEvent::Added { .. }));
    *pending |= new_materials;
    let wanted = building_size(options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Textures,
    ));
    let upload = Upload {
        directory: directory.as_ref().map(|d| d.0.as_path()),
        compressed: formats.is_some_and(|f| f.0.contains(CompressedImageFormats::BC)),
    };
    let wanted = match wanted {
        Some(size) if size > SHOWN_FIRST && sets.applied != wanted && sets.applied != Some(SHOWN_FIRST) => {
            let sets = &mut *sets;
            let made = *sets.large_made.get_or_insert_with(|| sets.loading.iter().all(|set| upload.is_made(*set, size)));
            Some(if made { size } else { SHOWN_FIRST })
        }
        _ => wanted,
    };
    if sets.building_jobs.iter().any(|job| Some(job.1) != wanted) {
        sets.building_jobs.clear();
    }
    if sets.painted.is_empty()
        || (!*pending && !quality.is_changed() && !options.is_changed() && sets.applied == wanted)
    {
        return;
    }
    let relief_steps = match options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Textures,
    ) {
        Quality::High => Some(8),
        Quality::Ultra => Some(24),
        _ => None,
    };
    if relief_steps.is_some()
        && sets
            .relief
            .values()
            .any(|handle| !loaded(&server, std::slice::from_ref(handle)))
    {
        return;
    }
    if let Some(size) = wanted {
        if !prepare_buildings(&mut sets, &mut images, size, &upload) {
            *pending = true;
            return;
        }
        if relief_steps.is_some() {
            process_relief(&mut sets, &mut images);
        }
    }
    *pending = false;
    let sets = &mut *sets;
    let all: Vec<_> = materials.iter().map(|(id, _)| id).collect();
    for id in all {
        let Some(mut material) = materials.get_mut(id) else {
            continue;
        };
        let original = match sets.originals.get(&id) {
            Some(original) => original.clone(),
            None => {
                let painted = material.base.base_color_texture.as_ref();
                let set = painted.map_or_else(|| yard(&material.base), |texture| sets.painted.get(&texture.id()).copied());
                let Some(set) = set else { continue };
                let original = Original {
                    set,
                    normal: material.base.normal_map_texture.clone(),
                    base: painted.cloned(),
                    colour: material.base.base_color,
                    uv: material.base.uv_transform,
                    anisotropy: material.base.anisotropy_strength,
                };
                sets.originals.insert(id, original.clone());
                original
            }
        };
        let photo = wanted.and_then(|size| sets.ready.get(&(original.set, size)));
        let mut base = material.base.clone();
        if original.base.is_none() {
            base.base_color = if photo.is_some() { Color::WHITE } else { original.colour };
        }
        match photo {
            Some([albedo, normal, arm]) => {
                let spec = &SETS[original.set];
                let turn = if spec.turn {
                    Affine2::from_angle(std::f32::consts::FRAC_PI_2)
                } else {
                    Affine2::IDENTITY
                };
                base.base_color_texture = Some(albedo.clone());
                base.normal_map_texture = Some(normal.clone());
                base.metallic_roughness_texture = Some(arm.clone());
                base.occlusion_texture = Some(arm.clone());
                base.uv_transform =
                    original.uv * Affine2::from_scale(Vec2::splat(spec.scale)) * turn;
                if let Some(max_steps) = relief_steps {
                    base.depth_map = sets.relief_ready.get(&original.set).cloned();
                    base.parallax_mapping_method = ParallaxMappingMethod::Relief { max_steps };
                    base.parallax_depth_scale = 0.037;
                    base.max_parallax_layer_count = 8.0;
                } else {
                    base.depth_map = None;
                    base.anisotropy_strength = original.anisotropy;
                }
            }
            None => {
                base.base_color_texture = original.base.clone();
                base.normal_map_texture = original.normal.clone();
                base.metallic_roughness_texture = None;
                base.occlusion_texture = None;
                base.uv_transform = original.uv;
                base.depth_map = None;
                base.anisotropy_strength = original.anisotropy;
            }
        }
        // A material that is changed goes to the graphics card again.
        if surface(&base) != surface(&material.base) {
            material.base = base;
        }
    }
    sets.applied = wanted;
    // Once the materials have the new handles, free textures from the previous preset.
    sets.ready.retain(|(_, size), _| Some(*size) == wanted);
    sets.attempted.retain(|(_, size)| Some(*size) == wanted);
    if relief_steps.is_none() {
        sets.relief_ready.clear();
    }
}

/// All that `apply` sets.
fn surface(material: &StandardMaterial) -> impl PartialEq + use<> {
    let relief = match material.parallax_mapping_method {
        ParallaxMappingMethod::Occlusion => 0,
        ParallaxMappingMethod::Relief { max_steps } => max_steps + 1,
    };
    (
        [
            &material.base_color_texture,
            &material.normal_map_texture,
            &material.metallic_roughness_texture,
            &material.occlusion_texture,
            &material.depth_map,
        ]
        .map(|texture| texture.as_ref().map(Handle::id)),
        material.uv_transform,
        (material.anisotropy_strength, material.base_color),
        (relief, material.parallax_depth_scale, material.max_parallax_layer_count),
    )
}

fn process_relief(sets: &mut PhotoSets, images: &mut Assets<Image>) {
    for (&set, handle) in &sets.relief {
        if sets.relief_ready.contains_key(&set) {
            continue;
        }
        let Some(mut depth) = images.get(handle).cloned() else {
            continue;
        };
        if !crate::building_textures::mipmapped_at(&mut depth, Kind::Data, 512) {
            continue;
        }
        if let Some(data) = depth.data.as_mut() {
            for rgba in data.chunks_exact_mut(4) {
                rgba[0] = 255 - rgba[0];
            }
        }
        depth.sampler = ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
            address_mode_u: bevy::image::ImageAddressMode::Repeat,
            address_mode_v: bevy::image::ImageAddressMode::Repeat,
            ..bevy::image::ImageSamplerDescriptor::nearest()
        });
        depth.asset_usage = RenderAssetUsages::RENDER_WORLD;
        sets.relief_ready.insert(set, images.add(depth));
    }
    let ready = &sets.relief_ready;
    sets.relief.retain(|set, _| !ready.contains_key(set));
}

fn loaded(server: &AssetServer, handles: &[Handle<Image>]) -> bool {
    handles.iter().all(|handle| {
        !matches!(
            server.load_state(handle),
            LoadState::Loading | LoadState::NotLoaded
        )
    })
}

/// Puts the photo ground layers on the terrain for Medium, High and Ultra.
fn apply_ground(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    blank: Res<crate::ground_material::BlankLayers>,
    mut sets: ResMut<PhotoSets>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<crate::ground_material::GroundMaterial>>,
    mut added: MessageReader<AssetEvent<crate::ground_material::GroundMaterial>>,
    directory: Option<Res<AssetDirectory>>,
    formats: Option<Res<bevy::image::CompressedImageFormatSupport>>,
) {
    let new = added
        .read()
        .any(|event| matches!(event, AssetEvent::Added { .. }));
    let Some(layers) = sets.ground else {
        return;
    };
    let effective = options.resolve(
        *quality,
        &graphics,
        crate::renderer_options::Group::Textures,
    );
    let wanted = ground_size(effective);
    if sets
        .ground_job
        .as_ref()
        .is_some_and(|job| Some(job.0) != wanted)
    {
        sets.ground_job = None;
    }
    if !new && !quality.is_changed() && !options.is_changed() && sets.ground_applied == Some(wanted)
    {
        return;
    }
    let photos = match wanted {
        Some(size) => {
            if !sets.ground_ready.contains_key(&size) {
                if let Some((_, task)) = &mut sets.ground_job {
                    let Some(result) = block_on(poll_once(task)) else {
                        return;
                    };
                    sets.ground_job = None;
                    match result {
                        Some(arrays) => {
                            sets.ground_ready
                                .insert(size, arrays.map(|image| images.add(image)));
                        }
                        None => {
                            warn!("The photo ground layers could not be prepared");
                            sets.ground = None;
                            return;
                        }
                    }
                } else {
                    let root = directory.as_ref().map(|directory| directory.0.clone());
                    let compressed =
                        formats.is_some_and(|f| f.0.contains(CompressedImageFormats::BC));
                    sets.ground_job = Some((
                        size,
                        AsyncComputeTaskPool::get().spawn(async move {
                            let time = std::time::Instant::now();
                            let result = ground_arrays(
                                &layers,
                                size,
                                &Upload {
                                    directory: root.as_deref(),
                                    compressed,
                                },
                            );
                            info!(
                                "Prepared {size}px terrain arrays in {:.0} ms",
                                time.elapsed().as_secs_f64() * 1000.0
                            );
                            result
                        }),
                    ));
                    return;
                }
            }
            sets.ground_ready.get(&size).cloned()
        }
        None => None,
    };
    for (_, material) in materials.iter_mut() {
        material.extension.set_photos(
            photos.clone(),
            &blank,
            matches!(effective, Quality::High | Quality::Ultra),
        );
    }
    sets.ground_applied = Some(wanted);
    sets.ground_ready.retain(|size, _| Some(*size) == wanted);
}

/// Stacks the ground layers of each map into a mipmapped array texture.
/// Balances the scans around a common brightness and retains some of their colour.
fn ground_arrays(
    layers: &[&str; crate::ground_material::GROUND_LAYERS],
    size: u32,
    upload: &Upload,
) -> Option<[Image; 3]> {
    let kinds = [Kind::Colour, Kind::Normal, Kind::Data];
    let mut arrays = Vec::new();
    for (map, kind) in kinds.into_iter().enumerate() {
        let mut stacked: Option<Image> = None;
        let mut key = Vec::new();
        for layer in layers {
            let mut image = read_scan(upload.directory?, layer, MAPS[map])?;
            let mut gain = Vec3::ONE;
            if map == 2 {
                let path = upload
                    .directory?
                    .join("textures")
                    .join(layer)
                    .join("height.jpg");
                let height = path
                    .is_file()
                    .then(|| read_scan(upload.directory?, layer, "height"))
                    .flatten();
                pack_height(&mut image, height.as_ref());
                key.push(source_key(upload.directory, layer, "height", bits(Vec3::ONE)));
            }
            if !crate::building_textures::mipmapped_at(&mut image, kind, size) {
                return None;
            }
            if map == 0 {
                let mean = mean_linear(&image)?;
                let luminance = mean.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                let balance = mean.lerp(Vec3::splat(luminance), 0.24);
                gain = Vec3::splat(0.214) / balance.max(Vec3::splat(1e-4));
                recolour(&mut image, gain);
            }
            key.push(source_key(upload.directory, layer, MAPS[map], bits(gain)));
            match &mut stacked {
                None => stacked = Some(image),
                Some(array) => {
                    let same = array.texture_descriptor.size.width
                        == image.texture_descriptor.size.width
                        && array.texture_descriptor.size.height
                            == image.texture_descriptor.size.height
                        && array.texture_descriptor.mip_level_count
                            == image.texture_descriptor.mip_level_count
                        && array.texture_descriptor.format == image.texture_descriptor.format;
                    if !same {
                        return None;
                    }
                    // Layer-major order: each layer's whole mip chain follows the last.
                    array.data.as_mut()?.extend_from_slice(image.data.as_ref()?);
                    array.texture_descriptor.size.depth_or_array_layers += 1;
                }
            }
        }
        let mut array = stacked?;
        array.texture_view_descriptor =
            Some(bevy::render::render_resource::TextureViewDescriptor {
                dimension: Some(bevy::render::render_resource::TextureViewDimension::D2Array),
                ..default()
            });
        let mut sampler = bevy::image::ImageSamplerDescriptor {
            address_mode_u: bevy::image::ImageAddressMode::Repeat,
            address_mode_v: bevy::image::ImageAddressMode::Repeat,
            ..bevy::image::ImageSamplerDescriptor::linear()
        };
        sampler.set_anisotropic_filter(16);
        array.sampler = ImageSampler::Descriptor(sampler);
        // The ground shader reads all three normal channels, so its normals stay four-channel.
        let array = upload.finish(
            array,
            crate::ground_material::PHOTO_LAYERS[0],
            &format!("ground-{}", MAPS[map]),
            size,
            {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                key.hash(&mut hasher);
                hasher.finish()
            },
            Target::Bc7,
        );
        arrays.push(array);
    }
    arrays.try_into().ok()
}

/// Height travels in the otherwise unused alpha channel of the ground ORM array.
/// Older texture packs get a neutral height and still render normally.
fn pack_height(arm: &mut Image, height: Option<&Image>) {
    let height = height
        .filter(|height| height.texture_descriptor.size == arm.texture_descriptor.size)
        .and_then(|height| height.data.as_deref());
    if let Some(data) = arm.data.as_mut() {
        for (index, texel) in data.chunks_exact_mut(4).enumerate() {
            texel[3] = height
                .and_then(|height| height.get(index * 4))
                .copied()
                .unwrap_or(128);
        }
    }
}

/// Recolours, scales and mipmaps each loaded set for one edge length.
fn prepare_buildings(
    sets: &mut PhotoSets,
    images: &mut Assets<Image>,
    size: u32,
    upload: &Upload,
) -> bool {
    let PhotoSets { building_jobs, ready, attempted, .. } = sets;
    building_jobs.retain_mut(|(set, _, task)| {
        let Some(result) = block_on(poll_once(task)) else {
            return true;
        };
        if let Some(maps) = result {
            ready.insert((*set, size), maps.map(|image| images.add(image)));
        }
        attempted.insert((*set, size));
        false
    });
    // Several sets at once, each on its own thread; the 4K maps of Ultra take half a gigabyte a set on the way.
    let pool = AsyncComputeTaskPool::get();
    let together = pool.thread_num().clamp(1, if size > 2048 { 2 } else { 4 });
    for &set in &sets.loading {
        if sets.building_jobs.len() >= together {
            break;
        }
        if sets.attempted.contains(&(set, size)) || sets.building_jobs.iter().any(|job| job.0 == set) {
            continue;
        }
        let root = upload.directory.map(Path::to_path_buf);
        let compressed = upload.compressed;
        sets.building_jobs.push((
            set,
            size,
            pool.spawn(async move {
                prepare_building(
                    set,
                    size,
                    &Upload {
                        directory: root.as_deref(),
                        compressed,
                    },
                )
            }),
        ));
    }
    sets.building_jobs.is_empty()
}

fn building_key(directory: Option<&Path>, spec: &SetSpec, map: &str) -> u64 {
    let tones = [spec.light, spec.hue, spec.vivid].map(f32::to_bits);
    source_key(directory, spec.folder, map, (RECIPE, spec.painted, tones, spec.wear))
}

fn prepare_building(
    set: usize,
    size: u32,
    upload: &Upload,
) -> Option<[Image; 3]> {
    let time = std::time::Instant::now();
    let spec = &SETS[set];
    let (name, folder) = (spec.name, spec.folder);
    let mut wear = None;
    let mut result = Vec::with_capacity(3);
    for (i, ((map, kind), target)) in MAPS
        .into_iter()
        .zip([Kind::Colour, Kind::Normal, Kind::Data])
        .zip([Target::Bc7, Target::Bc5, Target::Bc7])
        .enumerate()
    {
        let key = building_key(upload.directory, spec, map);
        // A copy made before saves reading and shrinking the photo.
        if let Some(ready) = upload.ready(folder, map, (size, i == 0), key, target) {
            result.push(ready);
            continue;
        }
        let mut image = read_scan(upload.directory?, folder, map)?;
        if !crate::building_textures::mipmapped_at(&mut image, kind, size) {
            warn!("The {name} photo texture set has an unexpected format");
            return None;
        }
        if i == 0
            && let Some(photo) = mean_linear(&image)
        {
            let painted = Vec3::from_array(spec.painted.map(srgb_to_linear));
            tone(&mut image, spec.gain(painted, photo), spec.vivid);
        }
        if let Some(wall) = spec.wear {
            let descriptor = &mut image.texture_descriptor;
            let side = descriptor.size.width as usize;
            if descriptor.size.width != descriptor.size.height {
                warn!("The {name} photo texture set is not square");
                return None;
            }
            descriptor.mip_level_count = 1;
            let data = image.data.as_mut()?;
            data.truncate(side * side * 4);
            let wear = wear.get_or_insert_with(|| Wear::new(wall, side));
            match kind {
                Kind::Colour => wear.colour(data, side, srgb_to_linear, linear_to_srgb),
                Kind::Normal => wear.normal(data, side),
                _ => wear.shade(data, side),
            }
            crate::building_textures::mipmapped_at(&mut image, kind, size);
        }
        image.sampler = repeated();
        result.push(upload.finish(image, folder, map, size, key, target));
    }
    info!(
        "Prepared {size}px {name} maps in {:.0} ms",
        time.elapsed().as_secs_f64() * 1000.0
    );
    result.try_into().ok()
}

fn repeated() -> ImageSampler {
    let mut sampler = bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        address_mode_v: bevy::image::ImageAddressMode::Repeat,
        ..bevy::image::ImageSamplerDescriptor::linear()
    };
    sampler.set_anisotropic_filter(16);
    ImageSampler::Descriptor(sampler)
}

fn read_scan(root: &Path, name: &str, map: &str) -> Option<Image> {
    let path = root.join("textures").join(name).join(format!("{map}.jpg"));
    let decoded = std::fs::read(&path)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            Image::from_buffer(
                &bytes,
                ImageType::Extension("jpg"),
                CompressedImageFormats::NONE,
                map == "albedo",
                ImageSampler::Default,
                RenderAssetUsages::MAIN_WORLD,
            )
            .map_err(|error| error.to_string())
        });
    decoded
        .map_err(|error| warn!("Could not read {}: {error}", path.display()))
        .ok()
}

fn srgb_to_linear(code: u8) -> f32 {
    let value = f32::from(code) / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(value: f32) -> u8 {
    let value = value.clamp(0.0, 1.0);
    let code = if value <= 0.003_130_8 {
        12.92 * value
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (code * 255.0).round() as u8
}

/// Average linear colour of the base level of an RGBA8 sRGB image.
pub(crate) fn mean_linear(image: &Image) -> Option<Vec3> {
    let size = image.texture_descriptor.size;
    let texels = (size.width * size.height) as usize;
    let data = image.data.as_ref()?.get(..texels * 4)?;
    if texels == 0 {
        return None;
    }
    let table: [f32; 256] = std::array::from_fn(|code| srgb_to_linear(code as u8));
    let sum = data.chunks_exact(4).fold(Vec3::ZERO, |sum, texel| {
        sum + Vec3::new(
            table[texel[0] as usize],
            table[texel[1] as usize],
            table[texel[2] as usize],
        )
    });
    Some(sum / texels as f32)
}

/// Multiplies an sRGB image's linear colour by `gain`.
pub(crate) fn recolour(image: &mut Image, gain: Vec3) {
    let gain = gain.clamp(Vec3::splat(0.2), Vec3::splat(5.0));
    let tables: [[u8; 256]; 3] = std::array::from_fn(|channel| {
        std::array::from_fn(|code| linear_to_srgb(srgb_to_linear(code as u8) * gain[channel]))
    });
    if let Some(data) = image.data.as_mut() {
        for texel in data.chunks_exact_mut(4) {
            for channel in 0..3 {
                texel[channel] = tables[channel][texel[channel] as usize];
            }
        }
    }
}

/// Leaves only the pattern of an sRGB image, in grey that is `mean` bright on average (linear), so that a
/// dye alone gives it its colour.
pub(crate) fn undye(image: &mut Image, mean: f32) {
    let Some(colour) = mean_linear(image) else { return };
    // (each channel counts for as much as it is bright: a yellow cloth has nothing in its blue)
    let share = colour / colour.element_sum().max(1e-5);
    let gain = mean / colour.dot(share).max(1e-5);
    let linear: [f32; 256] = std::array::from_fn(|code| srgb_to_linear(code as u8));
    if let Some(data) = image.data.as_mut() {
        for texel in data.chunks_exact_mut(4) {
            let here = Vec3::from_array(std::array::from_fn(|channel| linear[texel[channel] as usize]));
            texel[..3].fill(linear_to_srgb(here.dot(share) * gain));
        }
    }
}

/// Multiplies the linear colour by `gain` and brings it closer to grey where `vivid` is below 1.
fn tone(image: &mut Image, gain: Vec3, vivid: f32) {
    recolour(image, gain);
    if vivid == 1.0 {
        return;
    }
    let linear: [f32; 256] = std::array::from_fn(|code| srgb_to_linear(code as u8));
    if let Some(data) = image.data.as_mut() {
        for texel in data.chunks_exact_mut(4) {
            let colour = Vec3::from_array(std::array::from_fn(|channel| linear[texel[channel] as usize]));
            let grey = Vec3::splat(colour.dot(Vec3::new(0.2126, 0.7152, 0.0722)));
            for (channel, value) in grey.lerp(colour, vivid).to_array().into_iter().enumerate() {
                texel[channel] = linear_to_srgb(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_goes_part_of_the_way_to_the_painted_colour() {
        let brick = SETS.iter().find(|spec| spec.name == "brick").expect("a brick set");
        let (painted, photo) = (Vec3::new(0.31, 0.08, 0.047), Vec3::new(0.39, 0.3, 0.21));
        let gain = brick.gain(painted, photo);
        // Darker and redder than the photo, but the mortar stays closer to grey than to the painted red.
        assert!(gain.max_element() < 1.0 && gain.x > gain.y);
        assert!(gain.x / gain.y < 1.4, "{gain}");
        let whole = SetSpec { light: 1.0, hue: 1.0, ..*brick };
        assert!((whole.gain(painted, photo) * photo - painted).length() < 1e-4);
    }

    #[test]
    fn loading_progress_waits_for_the_materials_to_be_applied() {
        let mut sets = PhotoSets {
            loading: vec![0, 1],
            painted: [(AssetId::default(), 0)].into(),
            ground: Some(crate::ground_material::PHOTO_LAYERS),
            ..default()
        };
        let quality = Quality::Medium;
        assert_eq!(sets.fraction_prepared(quality), 0.0);
        sets.attempted.insert((0, 1024));
        assert_eq!(sets.fraction_prepared(quality), 0.35);
        sets.attempted.insert((1, 1024));
        sets.ground_applied = Some(Some(512));
        assert!(sets.fraction_prepared(quality) < 1.0);
        sets.applied = Some(1024);
        assert_eq!(sets.fraction_prepared(quality), 1.0);
    }

    #[test]
    fn the_yard_of_a_castle_is_grass_and_gravel() {
        let of = |colour: [f32; 3], roughness| {
            let base_color = Color::linear_rgb(colour[0], colour[1], colour[2]);
            yard(&StandardMaterial { base_color, perceptual_roughness: roughness, ..default() }).map(|set| SETS[set].name)
        };
        assert_eq!(of([0.158_38, 0.223_65, 0.052_37], 1.0), Some(LAWN));
        assert_eq!(of([0.426_93, 0.336_42, 0.223_65], 1.0), Some("gravel"));
        assert_eq!(of([0.032, 0.09, 0.025], 1.0), None, "a hedge");
        assert_eq!(of([0.158_38, 0.223_65, 0.052_37], 0.6), None);
    }

    #[test]
    fn colour_conversions_round_trip() {
        for code in [0u8, 1, 12, 100, 187, 255] {
            assert_eq!(linear_to_srgb(srgb_to_linear(code)), code);
        }
    }

    #[test]
    fn every_set_has_a_painted_counterpart() {
        let painted = include_str!("../../../tools/assets/src/render/painted.ts");
        let buildings = include_str!("../../../tools/assets/src/render/buildings.ts");
        let tool = include_str!("../../../tools/assets/bevy-textures.mjs");
        for spec in SETS {
            assert!(
                spec.name == LAWN
                    || painted.contains(&format!("finish(p, '{}'", spec.name))
                    || buildings.contains(&format!("named('{}'", spec.name)),
                "{} is not a painted texture",
                spec.name
            );
            assert!(
                [format!("  {}: '", spec.folder), format!("  '{}': '", spec.folder)]
                    .iter()
                    .any(|line| tool.contains(line)),
                "{}",
                spec.folder
            );
        }
    }
}
