//! Photo-scanned PBR texture sets for Medium through Ultra.
//!
//! The browser paints its building textures at 256–512 pixels on a canvas.
//! When `web/tools/bevy-textures.mjs` has put Poly Haven's CC0 sets in
//! `assets/textures`, the building maps use 512px, 2K and 4K according to the preset:
//! albedo, normal map and the packed occlusion/roughness/metal map, which feeds
//! both Bevy's occlusion and metallic-roughness slots. Each set is recoloured
//! to the average colour of the painted texture it replaces, so the village
//! keeps its palette and gains the detail of real stone, brick and thatch.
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
    tasks::{AsyncComputeTaskPool, Task},
};

use futures_lite::future::{block_on, poll_once};

use crate::{
    building_surfaces::BuildingMaterial,
    building_textures::Kind,
    graphics::Quality,
    scene::Graphics,
    texture_compression::{self, Target},
};

/// How processed maps reach the GPU: block-compressed copies from `directory` when the GPU
/// reads BC formats, otherwise RGBA8.
struct Upload<'a> {
    directory: Option<&'a Path>,
    compressed: bool,
}

impl Upload<'_> {
    /// Gives `image` (processed and mipmapped) its GPU form: the compressed copy if one was
    /// made before, else the image itself while a background thread makes that copy.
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
        let Some(directory) = self.directory.filter(|_| self.compressed) else {
            return image;
        };
        let path = texture_compression::cache_path(
            &directory.join("textures").join(folder),
            map,
            size,
            (key, target),
        );
        if let Some(compressed) = texture_compression::load(&path, &image, target) {
            return compressed;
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

/// A stable key for what goes into a processed map: the source file and the recolouring.
fn source_key(directory: Option<&Path>, folder: &str, map: &str, gain: Vec3) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (folder, map, gain.to_array().map(f32::to_bits)).hash(&mut hasher);
    if let Some(meta) = directory.and_then(|d| {
        std::fs::metadata(d.join("textures").join(folder).join(format!("{map}.jpg"))).ok()
    }) {
        meta.len().hash(&mut hasher);
    }
    hasher.finish()
}

/// A painted texture with a photo replacement: its name in the model library, the
/// set's folder, how many times the photo repeats over one painted tile, and whether
/// it must turn a quarter so planks and rows run the painted way.
struct SetSpec {
    name: &'static str,
    scale: f32,
    turn: bool,
}

const SETS: &[SetSpec] = &[
    SetSpec {
        name: "stone",
        scale: 0.45,
        turn: false,
    },
    SetSpec {
        name: "darkstone",
        scale: 0.4,
        turn: false,
    },
    SetSpec {
        name: "brick",
        scale: 0.4,
        turn: false,
    },
    SetSpec {
        name: "cobble",
        scale: 1.0,
        turn: false,
    },
    SetSpec {
        name: "wood",
        scale: 0.67,
        turn: false,
    },
    SetSpec {
        name: "darkwood",
        scale: 0.85,
        turn: true,
    },
    SetSpec {
        name: "thatch",
        scale: 0.5,
        turn: false,
    },
    SetSpec {
        name: "tile",
        scale: 0.5,
        turn: false,
    },
    SetSpec {
        name: "slate",
        scale: 0.3,
        turn: false,
    },
    SetSpec {
        name: "plaster",
        scale: 0.5,
        turn: false,
    },
    SetSpec {
        name: "mud",
        scale: 0.5,
        turn: false,
    },
];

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
    /// Processed sets by (set, edge length).
    ready: HashMap<(usize, u32), [Handle<Image>; 3]>,
    building_job: Option<(usize, u32, Task<Option<[Image; 3]>>)>,
    attempted: HashSet<(usize, u32)>,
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
    pub(crate) fn ready_for(&self, quality: Quality) -> bool {
        let buildings_ready = self.loading.is_empty()
            || self.painted.is_empty()
            || self.applied == building_size(quality);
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
    base: Handle<Image>,
    uv: Affine2,
    anisotropy: f32,
}

pub(crate) struct PbrTexturesPlugin;

impl Plugin for PbrTexturesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PhotoSets>()
            .add_systems(Startup, load_sets)
            .add_systems(PostUpdate, ((find_painted, apply).chain(), apply_ground));
    }
}

fn load_sets(
    server: Res<AssetServer>,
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
    for (index, spec) in SETS.iter().enumerate() {
        if available(spec.name) {
            sets.loading.push(index);
            if matches!(
                spec.name,
                "stone" | "darkstone" | "brick" | "cobble" | "tile" | "slate" | "thatch"
            ) && let Some(map) = height(spec.name)
            {
                sets.relief.insert(index, map);
            }
        }
    }
    let names = crate::ground_material::PHOTO_LAYERS;
    let ground = names.map(available);
    if ground[..3].iter().all(|found| *found) {
        let fallback = [0, 1, 2, 1, 1, 2, 1];
        sets.ground = Some(std::array::from_fn(|i| {
            names[if ground[i] { i } else { fallback[i] }]
        }));
        for (i, name) in names.into_iter().take(3).enumerate() {
            sets.ground_heights[i] = height(name);
        }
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
            library.as_ref().map(|library| &library.0),
            crate::scene::MODEL_LIBRARY,
        ),
        (
            native.as_ref().map(|library| &library.0),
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
            &mut sets.painted,
        );
    }
}

fn name_painted(
    gltf: &Gltf,
    path: &Path,
    materials: &Assets<bevy::gltf::GltfMaterial>,
    painted: &mut HashMap<AssetId<Image>, usize>,
) {
    let names = match texture_names(path) {
        Ok(names) => names,
        Err(error) => {
            warn!("Could not read the model library's texture names: {error}");
            return;
        }
    };
    for handle in &gltf.materials {
        let Some(texture) = materials
            .get(handle)
            .and_then(|material| material.base_color_texture.as_ref())
        else {
            continue;
        };
        let Some(index) = texture
            .path()
            .and_then(|path| path.label().map(str::to_owned))
            .and_then(|label| label.strip_prefix("Texture")?.parse::<usize>().ok())
        else {
            continue;
        };
        if let Some(set) = names
            .get(index)
            .and_then(|name| SETS.iter().position(|spec| spec.name == name))
        {
            painted.insert(texture.id(), set);
        }
    }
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

fn building_size(quality: Quality) -> Option<u32> {
    match quality {
        Quality::Low => None,
        Quality::Medium => Some(512),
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
    if sets
        .building_job
        .as_ref()
        .is_some_and(|job| Some(job.1) != wanted)
    {
        sets.building_job = None;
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
        let upload = Upload {
            directory: directory.as_ref().map(|d| d.0.as_path()),
            compressed: formats.is_some_and(|f| f.0.contains(CompressedImageFormats::BC)),
        };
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
    for (id, material) in materials.iter_mut() {
        let original = match sets.originals.get(&id) {
            Some(original) => original.clone(),
            None => {
                let Some(set) = material
                    .base
                    .base_color_texture
                    .as_ref()
                    .and_then(|texture| sets.painted.get(&texture.id()))
                else {
                    continue;
                };
                let original = Original {
                    set: *set,
                    normal: material.base.normal_map_texture.clone(),
                    base: material
                        .base
                        .base_color_texture
                        .clone()
                        .expect("checked above"),
                    uv: material.base.uv_transform,
                    anisotropy: material.base.anisotropy_strength,
                };
                sets.originals.insert(id, original.clone());
                original
            }
        };
        let photo = wanted.and_then(|size| sets.ready.get(&(original.set, size)));
        let base = &mut material.base;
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
                if matches!(spec.name, "wood" | "darkwood") && relief_steps.is_some() {
                    base.anisotropy_strength = 0.26;
                }
                if let Some(max_steps) = relief_steps {
                    base.depth_map = sets.relief_ready.get(&original.set).cloned();
                    base.parallax_mapping_method = ParallaxMappingMethod::Relief { max_steps };
                    base.parallax_depth_scale = 0.037;
                    base.max_parallax_layer_count = 12.0;
                } else {
                    base.depth_map = None;
                    base.anisotropy_strength = original.anisotropy;
                }
            }
            None => {
                base.base_color_texture = Some(original.base.clone());
                base.normal_map_texture = original.normal.clone();
                base.metallic_roughness_texture = None;
                base.occlusion_texture = None;
                base.uv_transform = original.uv;
                base.depth_map = None;
                base.anisotropy_strength = original.anisotropy;
            }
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
                key.push(source_key(upload.directory, layer, "height", Vec3::ONE));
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
            key.push(source_key(upload.directory, layer, MAPS[map], gain));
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
    if let Some((set, _, task)) = &mut sets.building_job {
        let Some(result) = block_on(poll_once(task)) else {
            return false;
        };
        if let Some(maps) = result {
            sets.ready
                .insert((*set, size), maps.map(|image| images.add(image)));
        }
        sets.attempted.insert((*set, size));
        sets.building_job = None;
    }
    for &set in &sets.loading {
        if sets.attempted.contains(&(set, size)) {
            continue;
        }
        let painted = sets.painted.iter().find_map(|(id, index)| {
            (*index == set)
                .then(|| images.get(*id))
                .flatten()
                .and_then(mean_linear)
        });
        let root = upload.directory.map(Path::to_path_buf);
        let compressed = upload.compressed;
        sets.building_job = Some((
            set,
            size,
            AsyncComputeTaskPool::get().spawn(async move {
                prepare_building(
                    set,
                    painted,
                    size,
                    &Upload {
                        directory: root.as_deref(),
                        compressed,
                    },
                )
            }),
        ));
        return false;
    }
    true
}

fn prepare_building(
    set: usize,
    painted: Option<Vec3>,
    size: u32,
    upload: &Upload,
) -> Option<[Image; 3]> {
    let time = std::time::Instant::now();
    let name = SETS[set].name;
    let mut result = Vec::with_capacity(3);
    for (i, ((map, kind), target)) in MAPS
        .into_iter()
        .zip([Kind::Colour, Kind::Normal, Kind::Data])
        .zip([Target::Bc7, Target::Bc5, Target::Bc7])
        .enumerate()
    {
        let mut image = read_scan(upload.directory?, name, map)?;
        if !crate::building_textures::mipmapped_at(&mut image, kind, size) {
            warn!("The {name} photo texture set has an unexpected format");
            return None;
        }
        let mut gain = Vec3::ONE;
        if i == 0
            && let (Some(target), Some(photo)) = (painted, mean_linear(&image))
        {
            gain = target / photo.max(Vec3::splat(1e-4));
            recolour(&mut image, gain);
        }
        let mut sampler = bevy::image::ImageSamplerDescriptor {
            address_mode_u: bevy::image::ImageAddressMode::Repeat,
            address_mode_v: bevy::image::ImageAddressMode::Repeat,
            ..bevy::image::ImageSamplerDescriptor::linear()
        };
        sampler.set_anisotropic_filter(16);
        image.sampler = ImageSampler::Descriptor(sampler);
        let key = source_key(upload.directory, name, map, gain);
        result.push(upload.finish(image, name, map, size, key, target));
    }
    info!(
        "Prepared {size}px {name} maps in {:.0} ms",
        time.elapsed().as_secs_f64() * 1000.0
    );
    result.try_into().ok()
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

#[cfg(test)]
mod tests {
    use super::*;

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
        sets.attempted.insert((0, 512));
        assert_eq!(sets.fraction_prepared(quality), 0.35);
        sets.attempted.insert((1, 512));
        sets.ground_applied = Some(Some(512));
        assert!(sets.fraction_prepared(quality) < 1.0);
        sets.applied = Some(512);
        assert_eq!(sets.fraction_prepared(quality), 1.0);
    }

    #[test]
    fn colour_conversions_round_trip() {
        for code in [0u8, 1, 12, 100, 187, 255] {
            assert_eq!(linear_to_srgb(srgb_to_linear(code)), code);
        }
    }

    #[test]
    fn every_set_has_a_painted_counterpart() {
        let painted = include_str!("../../../web/src/render/painted.ts");
        for spec in SETS {
            assert!(
                painted.contains(&format!("finish(p, '{}'", spec.name)),
                "{} is not a painted texture",
                spec.name
            );
        }
        let tool = include_str!("../../../web/tools/bevy-textures.mjs");
        for spec in SETS {
            assert!(
                tool.contains(&format!("  {}: '", spec.name)),
                "{}",
                spec.name
            );
        }
    }
}
