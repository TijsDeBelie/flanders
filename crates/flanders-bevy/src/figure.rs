//! Articulated people, as the browser's `Crowd` (render/crowd.ts): a figure is a root entity with
//! a joint hierarchy under it (pelvis and thighs, shins; torso, head and hat; upper arms,
//! forearms, the tool in the right hand and a shield on the left; a horse under a rider). Every
//! frame the villagers and the soldiers hand the plugin a list of [`Draw`]s; each is shown by
//! one pooled figure, whose joints are turned by the same gait and poses as the browser's, so feet
//! never slide and fast walkers take longer strides. Bevy batches the parts that share a mesh and
//! a material into one draw.
//!
//! Clothes, hose, leather and iron have their own surfaces. Low and Medium weave a small cloth
//! texture into the clothes, as the browser's 'linen'. High and Ultra use Poly Haven's CC0
//! photo-scanned linen, wool, leather and metal (`tools/assets/bevy-textures.mjs` puts them in
//! `assets/textures/figure-*`): albedo, normal and occlusion/roughness/metal maps. Each albedo is
//! turned to a neutral grey on average first, so it adds the weave and wear while each person
//! keeps the colours they wear.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    light::NotShadowCaster,
    math::Affine2,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};

use crate::{
    building_textures::{Kind, mipmapped_at},
    character_art::{self, Actor, CharacterArt, Fabric, MotionMaterial},
    graphics::Quality,
    pbr_textures::{AssetDirectory, undye},
    scene::Graphics,
};

const TORSO_ROUND: f32 = 1.0;
const WOOD: u32 = 0x6b4a2e;
const IRON: u32 = 0xaab0b8;
const DARK: u32 = 0x3a3a40;
const LEATHER: u32 = 0x5a3b22;
const HORSE_COAT: u32 = 0x896044;
const HORSE_HIP: f32 = 0.83;
/// Where a horse's legs hang from its body (x, z), and each gait's phase per leg.
const HORSE_LEGS: [(f32, f32); 4] = [(0.16, 0.45), (-0.16, 0.45), (0.16, -0.45), (-0.16, -0.45)];
const GALLOP: [f32; 4] = [0.0, 0.25, 2.3, 2.55];
const TROT: [f32; 4] = [0.0, std::f32::consts::PI, std::f32::consts::PI, 0.0];
const WALK: [f32; 4] = [
    0.0,
    std::f32::consts::PI,
    std::f32::consts::FRAC_PI_2,
    std::f32::consts::PI * 1.5,
];

pub(crate) mod hat {
    pub const STRAW: u8 = 0;
    pub const HOOD: u8 = 1;
    pub const CAP: u8 = 2;
    pub const HELM: u8 = 3;
    pub const KETTLE: u8 = 4;
    pub const GREAT: u8 = 5;
    pub const COIF: u8 = 6;
    pub const BANDIT: u8 = 7;
}

pub(crate) mod tool {
    pub const AXE: u8 = 1;
    pub const PICK: u8 = 2;
    pub const HAMMER: u8 = 3;
    pub const FORK: u8 = 4;
    pub const SPEAR: u8 = 5;
    pub const BOW: u8 = 6;
    pub const SWORD: u8 = 7;
    pub const STAFF: u8 = 8;
    pub const BUCKET: u8 = 10;
    pub const CLUB: u8 = 11;
    pub const HOE: u8 = 12;
    pub const CROSSBOW: u8 = 13;
    pub const SACK: u8 = 14;
    pub const LOG: u8 = 15;
    pub const BASKET: u8 = 16;
    pub const LANCE: u8 = 17;
    /// What is left of one.
    pub const STUMP: u8 = 18;

    pub fn carried(tool: u8) -> bool {
        matches!(tool, BUCKET | SACK | LOG | BASKET)
    }
}

/// What each hat is made of (straw, hood, feathered cap, helmet, kettle hat, great helm, coif,
/// skullcap).
const HAT_SURFACES: [Surface; 8] = [
    Surface::Plain,
    Surface::Wool,
    Surface::Wool,
    Surface::Iron,
    Surface::Iron,
    Surface::Iron,
    Surface::Linen,
    Surface::Wool,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pose {
    #[default]
    Idle,
    Walk,
    Work,
    Fight,
    /// Seated, as the soldiers in a boat.
    Sit,
    /// Riding with a lance: upright, or level for the charge (`Draw::swing`, from 0 to 1).
    Joust,
    /// Both arms in the air.
    Cheer,
    /// Flat on the back, the feet at the place itself: the very ill and the dead.
    Lie,
}

/// One person to show this frame, in scene coordinates.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Draw {
    pub at: Vec3,
    pub yaw: f32,
    pub pose: Pose,
    /// Walking: the gait angle (advances with the distance walked); otherwise a clock in seconds.
    pub phase: f32,
    pub speed: f32,
    pub look: Look,
    pub scale: f32,
    /// 0..1 of a swing still to come (a blow struck, a bucket thrown), or none. How level a lance is held.
    pub swing: Option<f32>,
}

/// What a person wears and carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Look {
    pub body: u32,
    pub legs: u32,
    pub skin: u32,
    pub hat: Option<u8>,
    /// 0 for empty hands.
    pub tool: u8,
    pub dress: bool,
    /// Mail or plate: the body and arms are iron.
    pub armor: bool,
    /// A shield on the left arm: round (0) or kite (1), and its colour.
    pub shield: Option<(u8, u32)>,
    /// Riding a horse.
    pub mounted: bool,
    /// Only the horse (with `mounted`): a pack or cart horse led by nobody on its back.
    pub riderless: bool,
    /// The horse's coat, or 0 for the usual bay.
    pub coat: u32,
    /// Blood on the clothes: none, spattered or soaked (only in the blood and gore mode, as what follows).
    pub blood: u8,
    /// Stoops and coughs.
    pub ill: bool,
    /// Sores on the skin.
    pub sores: bool,
    /// Dead for a while.
    pub rot: bool,
}

/// How hard somebody who is ill coughs now, from 0 to 1; `phase` is that of the idle figure.
pub(crate) fn coughing(phase: f32) -> f32 {
    let since = phase.rem_euclid(COUGH_EVERY);
    if since < 1.1 { (since * 2.7 * std::f32::consts::PI).sin().abs() * (1.0 - since / 1.6) } else { 0.0 }
}

/// Seconds from one fit of coughing to the next.
pub(crate) const COUGH_EVERY: f32 = 6.5;

/// The people to draw this frame, filled by whoever moves them (villagers.rs and the soldiers
/// in session.rs).
#[derive(Resource, Default)]
pub(crate) struct Crowd {
    pub people: Vec<Draw>,
}

/// The systems that fill the crowd each frame run in this set; the figures are posed after it.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FillCrowd;

pub(crate) struct FigurePlugin;

impl Plugin for FigurePlugin {
    fn build(&self, app: &mut App) {
        character_art::register(app);
        app.init_resource::<Crowd>()
            .init_resource::<FigureTextures>()
            .init_resource::<CharacterArt>()
            .add_systems(Startup, (prepare, load_photos, character_art::load))
            .add_systems(Update, character_art::prepare)
            .add_systems(First, |mut crowd: ResMut<Crowd>| crowd.people.clear())
            .add_systems(
                PostUpdate,
                (texture_figures, pose)
                    .chain()
                    .before(bevy::app::AnimationSystems)
                    .before(TransformSystems::Propagate),
            )
            .add_systems(
                PostUpdate,
                fit_feet
                    .after(bevy::app::AnimationSystems)
                    .before(TransformSystems::Propagate),
            );
    }
}

// ---- surfaces ---------------------------------------------------------------------------------

/// What a part is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Surface {
    /// Skin, straw and wood: vertex colours only.
    Plain,
    Linen,
    Wool,
    Leather,
    Iron,
    /// With this on it; whether there is iron under it.
    Stained(Stain, bool),
}

/// What has got onto the clothes or the skin (the blood and gore mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Stain {
    Spattered,
    Soaked,
    Sores,
    Rot,
}

impl Surface {
    /// Iron, whatever is on it.
    fn metal(self) -> bool {
        matches!(self, Surface::Iron | Surface::Stained(_, true))
    }

    /// Its photo set (High and Ultra), in the order of `PHOTO_SETS`.
    fn photo(self) -> Option<usize> {
        match self {
            Surface::Plain | Surface::Stained(..) => None,
            Surface::Linen => Some(0),
            Surface::Wool => Some(1),
            Surface::Leather => Some(2),
            Surface::Iron => Some(3),
        }
    }
    /// How many times its texture repeats over a metre of the figure.
    fn repeats(self) -> f32 {
        match self {
            Surface::Plain => 1.0,
            Surface::Stained(..) => 1.3,
            Surface::Linen => 2.2,
            Surface::Wool => 1.6,
            Surface::Leather => 1.2,
            Surface::Iron => 1.0,
        }
    }
}

pub(crate) const PHOTO_SETS: [&str; 4] = [
    "figure-linen",
    "figure-wool",
    "figure-leather",
    "figure-iron",
];

const PHOTO_MAPS: [&str; 3] = ["albedo", "normal", "arm"];

/// The average brightness (linear) the textures are brought to; the colours are raised by as
/// much, so a textured part keeps its colour on average.
const MEAN: f32 = 0.6;

#[derive(Resource, Default)]
struct FigureTextures {
    /// A small woven texture for the clothes on Low and Medium.
    weave: Option<Handle<Image>>,
    /// Whether the photo sets (albedo, normal, arm) are on disk.
    found: bool,
    /// The photos on their way from the disk: read once a preset wants them, and let go of once they have its size
    /// (all twelve are 190 MB).
    sources: Option<Vec<[Handle<Image>; 3]>>,
    /// The photos being brought to a size on another thread.
    making: Option<(u32, Task<Option<Vec<[Image; 3]>>>)>,
    /// The processed photo sets by edge length.
    ready: HashMap<u32, Vec<[Handle<Image>; 3]>>,
    /// What the materials use now: the edge length of the photo sets, or none for the weave.
    applied: Option<Option<u32>>,
}

fn load_photos(
    directory: Option<Res<AssetDirectory>>,
    graphics: Res<Graphics>,
    mut textures: ResMut<FigureTextures>,
    mut images: ResMut<Assets<Image>>,
) {
    textures.weave = Some(images.add(weave()));
    let Some(directory) = directory else { return };
    if graphics.software {
        return;
    }
    let found = PHOTO_SETS.iter().all(|set| {
        PHOTO_MAPS.iter().all(|map| {
            directory
                .0
                .join("textures")
                .join(set)
                .join(format!("{map}.jpg"))
                .is_file()
        })
    });
    textures.found = found;
}

fn read_photos(server: &AssetServer) -> Vec<[Handle<Image>; 3]> {
    PHOTO_SETS
        .iter()
        .map(|set| {
            PHOTO_MAPS.map(|map| {
                let srgb = map == "albedo";
                server
                    .load_builder()
                    .with_settings(move |settings: &mut ImageLoaderSettings| {
                        settings.is_srgb = srgb;
                        settings.asset_usage = RenderAssetUsages::MAIN_WORLD;
                    })
                    .load(format!("textures/{set}/{map}.jpg"))
            })
        })
        .collect()
}

/// Brings the photos to `size`, with their colours at the same average.
fn sized_photos(photos: Vec<[Image; 3]>, size: u32) -> Option<Vec<[Image; 3]>> {
    photos
        .into_iter()
        .map(|[mut albedo, mut normal, mut arm]| {
            undye(&mut albedo, MEAN);
            for (image, kind) in [
                (&mut albedo, Kind::Colour),
                (&mut normal, Kind::Normal),
                (&mut arm, Kind::Data),
            ] {
                if !mipmapped_at(image, kind, size) {
                    return None;
                }
                repeating(image);
                image.asset_usage = RenderAssetUsages::RENDER_WORLD;
            }
            Some([albedo, normal, arm])
        })
        .collect()
}

fn repeating(image: &mut Image) {
    let mut sampler = ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    };
    sampler.set_anisotropic_filter(16);
    image.sampler = ImageSampler::Descriptor(sampler);
}

/// A plain weave of coarse thread, 64 pixels square (eight threads each way), its brightness
/// `MEAN` on average.
fn weave() -> Image {
    const SIZE: usize = 64;
    let mut values = vec![0.0f32; SIZE * SIZE];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (cx, cy) = (x / 8, y / 8);
            let (fx, fy) = ((x % 8) as f32 + 0.5, (y % 8) as f32 + 0.5);
            // which thread is on top here: warp and weft take turns
            let warp = (cx + cy) % 2 == 0;
            let across = if warp { fx } else { fy } / 8.0;
            let along = if warp { fy } else { fx } / 8.0;
            let thread = (std::f32::consts::PI * across).sin();
            let dip = 0.82 + 0.18 * (std::f32::consts::PI * along).sin();
            let noise = ((x as f32 * 12.9898 + y as f32 * 78.233).sin() * 43758.547).fract() * 0.08;
            values[y * SIZE + x] = 0.35 + 0.55 * thread * dip + noise;
        }
    }
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    let data: Vec<u8> = values
        .iter()
        .flat_map(|v| {
            let c = Color::LinearRgba(LinearRgba::gray((v * MEAN / mean).min(1.0))).to_srgba();
            let g = (c.red * 255.0).round() as u8;
            [g, g, g, 255]
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    mipmapped_at(&mut image, Kind::Colour, SIZE as u32);
    repeating(&mut image);
    image
}

/// The edge length of the photo sets for a preset, or none for the woven look.
fn photo_size(quality: Quality, graphics: &Graphics) -> Option<u32> {
    match quality {
        _ if graphics.software => None,
        Quality::High => Some(512),
        Quality::Ultra => Some(1024),
        Quality::Low | Quality::Medium => None,
    }
}

/// The textures a material is made with now.
#[derive(Clone, Default)]
struct InUse {
    weave: Option<Handle<Image>>,
    photos: Option<Vec<[Handle<Image>; 3]>>,
}

fn material(hex: u32, surface: Surface, textures: &InUse) -> StandardMaterial {
    let colour = rgb(hex).to_linear();
    let mut m = StandardMaterial {
        base_color: Color::LinearRgba(colour),
        perceptual_roughness: 0.85,
        metallic: 0.05,
        reflectance: 0.3,
        uv_transform: Affine2::from_scale(Vec2::splat(surface.repeats())),
        ..default()
    };
    if surface == Surface::Iron {
        m.metallic = 0.6;
        m.perceptual_roughness = 0.45;
        m.reflectance = 0.5;
    }
    if surface == Surface::Leather {
        m.perceptual_roughness = 0.7;
    }
    let raised = |c: LinearRgba| {
        Color::LinearRgba(LinearRgba::rgb(c.red / MEAN, c.green / MEAN, c.blue / MEAN))
    };
    if let (Some(set), Some(photos)) = (surface.photo(), textures.photos.as_ref()) {
        let [albedo, normal, arm] = photos[set].clone();
        m.base_color = raised(colour);
        m.base_color_texture = Some(albedo);
        m.normal_map_texture = Some(normal);
        m.metallic_roughness_texture = Some(arm.clone());
        m.occlusion_texture = Some(arm);
        m.perceptual_roughness = 1.0;
        m.metallic = if surface == Surface::Iron { 1.0 } else { 0.0 };
    } else if matches!(surface, Surface::Linen | Surface::Wool)
        && let Some(weave) = &textures.weave
    {
        m.base_color = raised(colour);
        m.base_color_texture = Some(weave.clone());
        if surface == Surface::Wool {
            m.uv_transform = Affine2::from_scale(Vec2::splat(surface.repeats() * 2.5));
        } else {
            m.uv_transform = Affine2::from_scale(Vec2::splat(surface.repeats() * 3.0));
        }
    }
    m
}

/// Brings the photo sets to the preset's size when they are loaded, and gives every figure
/// material the textures of the preset.
fn texture_figures(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    server: Res<AssetServer>,
    mut textures: ResMut<FigureTextures>,
    parts: Option<ResMut<Parts>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(mut parts) = parts else { return };
    let size = photo_size(*quality, &graphics);
    if let Some(size) = size
        && textures.found
        && !textures.ready.contains_key(&size)
    {
        let textures = &mut *textures;
        if let Some((size, task)) = &mut textures.making {
            if let Some(made) = block_on(poll_once(task)) {
                if let Some(made) = made {
                    info!("Prepared the figures' photo textures at {size} pixels");
                    let made = made.into_iter().map(|set| set.map(|image| images.add(image))).collect();
                    textures.ready.insert(*size, made);
                } else {
                    warn!("Could not prepare the figures' photo textures");
                    textures.found = false;
                }
                textures.making = None;
            }
        } else if let Some(sources) = &textures.sources {
            let failed = |photo: &Handle<Image>| matches!(server.load_state(photo), bevy::asset::LoadState::Failed(_));
            if sources.iter().flatten().any(failed) {
                textures.found = false;
                textures.sources = None;
            } else if sources.iter().flatten().all(|photo| images.contains(photo)) {
                let photos = sources.iter().map(|set| set.each_ref().map(|photo| images.remove(photo).unwrap_or_default())).collect();
                textures.sources = None;
                textures.making = Some((size, AsyncComputeTaskPool::get().spawn(async move { sized_photos(photos, size) })));
            }
        } else {
            textures.sources = Some(read_photos(&server));
        }
    }
    let using = size.filter(|s| textures.ready.contains_key(s));
    if textures.applied == Some(using) && parts.using.weave.is_some() {
        return;
    }
    textures.applied = Some(using);
    parts.using = InUse {
        weave: textures.weave.clone(),
        photos: using.and_then(|s| textures.ready.get(&s).cloned()),
    };
    let using = parts.using.clone();
    for (&(hex, surface), handle) in &parts.materials {
        // (the same on every preset)
        if matches!(surface, Surface::Stained(..)) {
            continue;
        }
        if let Some(mut m) = materials.get_mut(handle) {
            *m = material(hex, surface, &using);
        }
    }
}

// ---- the parts --------------------------------------------------------------------------------

#[derive(Resource)]
pub(crate) struct Parts {
    torso: Handle<Mesh>,
    tabard: Handle<Mesh>,
    bucket_water: Handle<Mesh>,
    head: Handle<Mesh>,
    thigh: Handle<Mesh>,
    shin: Handle<Mesh>,
    upper_arm: Handle<Mesh>,
    fore: Handle<Mesh>,
    dress: Handle<Mesh>,
    horse: Handle<Mesh>,
    horse_leg: Handle<Mesh>,
    hats: Vec<Handle<Mesh>>,
    tools: Vec<Handle<Mesh>>,
    shields: Vec<Handle<Mesh>>,
    materials: HashMap<(u32, Surface), Handle<StandardMaterial>>,
    using: InUse,
}

impl Parts {
    pub(crate) fn dress_body(
        &mut self,
        commands: &mut Commands,
        paints: &mut Paints,
        pieces: &[(Entity, Fabric)],
        look: &Look,
    ) {
        for &(entity, fabric) in pieces {
            let (tint, surface) = skin_tint(fabric, look);
            commands
                .entity(entity)
                .insert(MeshMaterial3d(self.material(paints, tint, surface)));
        }
    }

    fn material(
        &mut self,
        paints: &mut Paints,
        hex: u32,
        surface: Surface,
    ) -> Handle<StandardMaterial> {
        let using = &self.using;
        self.materials
            .entry((hex, surface))
            .or_insert_with(|| {
                let made = match surface {
                    Surface::Stained(stain, iron) => StandardMaterial {
                        base_color_texture: Some(paints.images.add(stained(hex, stain))),
                        perceptual_roughness: if stain == Stain::Soaked { 0.5 } else { 0.72 },
                        metallic: if iron { 0.5 } else { 0.0 },
                        reflectance: 0.4,
                        uv_transform: Affine2::from_scale(Vec2::splat(surface.repeats())),
                        ..default()
                    },
                    _ => material(hex, surface, using),
                };
                paints.materials.add(made)
            })
            .clone()
    }
}

/// Where the materials of the figures are kept.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Paints<'w> {
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

/// Between two colours.
pub(crate) fn mix(from: u32, to: u32, share: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |colour, shift| {
        let (a, b) = (((from >> shift) & 255) as f32, ((to >> shift) & 255) as f32);
        colour | (((a + (b - a) * share).round() as u32) << shift)
    })
}

/// Cloth, iron or skin of this colour with blood, sores or rot on it: a tile of about a metre that repeats.
fn stained(hex: u32, stain: Stain) -> Image {
    const SIZE: usize = 128;
    let mut seed = hex.wrapping_mul(0x9e37_79b1) ^ 0x5bd1_e995 ^ stain as u32;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed & 0xffff) as f32 / 65535.0
    };
    // Large patches that run into the cloth: how much of it they cover, and how soft their edge is.
    let (cover, soft) = match stain {
        Stain::Spattered => (0.20, 0.16),
        Stain::Soaked => (0.62, 0.30),
        Stain::Sores => (0.0, 0.1),
        Stain::Rot => (0.60, 0.40),
    };
    let grids: [(usize, Vec<f32>); 3] = [3, 7, 17].map(|cells| (cells, (0..cells * cells).map(|_| random()).collect()));
    let cloud = |at: Vec2| {
        let smooth = |v: f32| v * v * (3.0 - 2.0 * v);
        grids.iter().zip([0.56, 0.29, 0.15]).fold(0.0, |sum, ((cells, values), share)| {
            let p = at / SIZE as f32 * *cells as f32;
            let (cell, part) = (p.floor(), p - p.floor());
            let value = |x: f32, y: f32| values[(cell.y + y) as usize % cells * cells + (cell.x + x) as usize % cells];
            let (u, v) = (smooth(part.x), smooth(part.y));
            let top = value(0.0, 0.0) * (1.0 - u) + value(1.0, 0.0) * u;
            let low = value(0.0, 1.0) * (1.0 - u) + value(1.0, 1.0) * u;
            sum + share * (top * (1.0 - v) + low * v)
        })
    };
    let mut clouds: Vec<f32> = (0..SIZE * SIZE).map(|i| cloud(Vec2::new((i % SIZE) as f32, (i / SIZE) as f32))).collect();
    let mut sorted = clouds.clone();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let spread = sorted[0] - sorted[sorted.len() - 1];
    let limit = if cover > 0.0 { sorted[(cover * sorted.len() as f32) as usize] } else { f32::MAX };
    for cloud in &mut clouds {
        *cloud = ((*cloud - limit) / (spread * soft)).clamp(0.0, 1.0);
    }
    // Drops: how many, and how large in pixels at least and at most.
    let kinds: &[(usize, f32, f32)] = match stain {
        Stain::Spattered => &[(3, 3.5, 7.0), (46, 0.8, 2.6)],
        Stain::Soaked => &[(34, 1.0, 3.6)],
        Stain::Sores => &[(34, 2.2, 4.6)],
        Stain::Rot => &[(26, 1.5, 4.0)],
    };
    let mut blots = Vec::new();
    for &(count, least, most) in kinds {
        for _ in 0..count {
            let at = Vec2::new(random(), random()) * SIZE as f32;
            blots.push((at, least + (most - least) * random().powi(2), random() * 6.3));
        }
    }
    let half = SIZE as f32 / 2.0;
    let wrap = |v: f32| (v + half).rem_euclid(SIZE as f32) - half;
    let (inside, edge) = match stain {
        Stain::Spattered => (0x5c0a06, 0x4a110b),
        Stain::Soaked => (0x420704, 0x5a0d08),
        Stain::Sores => (0x3a1016, 0x9a3a34),
        Stain::Rot => (0x2c2a1c, 0x4c5230),
    };
    let data: Vec<u8> = (0..SIZE * SIZE)
        .flat_map(|i| {
            let at = Vec2::new((i % SIZE) as f32, (i / SIZE) as f32);
            // how deep in a blot, from 0 at its rim
            let deep = blots.iter().fold(0.0_f32, |deep, &(middle, size, turn)| {
                let off = Vec2::new(wrap(at.x - middle.x), wrap(at.y - middle.y));
                let way = off.y.atan2(off.x);
                let ragged = 1.0 + 0.22 * (way * 3.0 + turn).sin() + 0.13 * (way * 7.0 - turn).sin();
                deep.max(1.0 - off.length() / (size * ragged))
            });
            let thread = 0.93 + 0.07 * (((i * 7919) % 101) as f32 / 101.0);
            let patch = clouds[i];
            let soaked = if patch > 0.0 { mix(hex, mix(edge, inside, patch), 0.35 + 0.6 * patch) } else { hex };
            let colour = if deep <= 0.0 {
                soaked
            } else {
                mix(soaked, mix(edge, inside, (deep * 2.2).min(1.0)), (0.55 + deep * 3.0).min(0.96))
            };
            let part = |shift: u32| (((colour >> shift) & 255) as f32 * thread) as u8;
            [part(16), part(8), part(0), 255]
        })
        .collect();
    let mut image = Image::new(
        Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    mipmapped_at(&mut image, Kind::Colour, SIZE as u32);
    repeating(&mut image);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image
}

fn rgb(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The entities of one pooled figure.
#[derive(Component)]
pub(crate) struct Figure {
    look: Option<Look>,
    actor: Option<Actor>,
    mounted_actor: Option<Actor>,
    pelvis: Entity,
    torso: Entity,
    head: Entity,
    hat: Entity,
    dress: Entity,
    thigh: [Entity; 2],
    shin: [Entity; 2],
    arm: [Entity; 2],
    fore: [Entity; 2],
    tool: Entity,
    bucket_water: Entity,
    shield: Entity,
    horse: Entity,
    horse_legs: [Entity; 4],
}

fn prepare(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let tabard = meshes.add(Rectangle::new(0.37, 0.78));
    let mut add = |g: Geo| meshes.add(g.mesh());
    let hats = hats().into_iter().map(&mut add).collect();
    let tools = tools().into_iter().map(&mut add).collect();
    let shields = shields().into_iter().map(&mut add).collect();
    commands.insert_resource(Parts {
        torso: add(torso()),
        tabard,
        bucket_water: add(Geo::cylinder(0.13, 0.13, 0.015, 12, 0x4a8ac8)),
        head: add(head()),
        thigh: add(limb(&[
            (0.069, -0.41),
            (0.077, -0.32),
            (0.091, -0.15),
            (0.093, 0.01),
        ])),
        shin: add(limb(&[
            (0.047, -0.37),
            (0.059, -0.29),
            (0.073, -0.15),
            (0.070, 0.014),
        ])
        .with(Geo::ellipsoid(
            Vec3::new(0.068, 0.048, 0.126),
            0x362b24,
            Vec3::new(0.0, -0.357, 0.051),
            0.0,
            1,
        ))),
        upper_arm: add(limb(&[
            (0.044, -0.31),
            (0.055, -0.22),
            (0.064, -0.086),
            (0.072, -0.015),
            (0.054, 0.037),
            (0.016, 0.053),
        ])),
        fore: add(limb(&[
            (0.031, -0.271),
            (0.035, -0.22),
            (0.046, -0.103),
            (0.047, 0.021),
        ])
        .with(Geo::ellipsoid(
            Vec3::new(0.031, 0.046, 0.027),
            0xdfbc9e,
            Vec3::new(0.0, -0.302, 0.012),
            0.0,
            1,
        ))),
        dress: add(dress()),
        horse: add(horse()),
        horse_leg: add(Geo::cylinder(0.069, 0.038, HORSE_HIP, 6, 0xe8d9c0)
            .moved(Vec3::Y * (-HORSE_HIP / 2.0))
            .with(Geo::boxed(
                Vec3::new(0.116, 0.09, 0.16),
                0x4a4037,
                Vec3::new(0.0, -HORSE_HIP + 0.045, 0.026),
            ))),
        hats,
        tools,
        shields,
        materials: HashMap::new(),
        using: InUse::default(),
    });
}

fn limb(profile: &[(f32, f32)]) -> Geo {
    let bottom = profile[0];
    let top = profile[profile.len() - 1];
    Geo::lathe(
        &[&[(0.0, bottom.1), bottom], profile, &[top, (0.0, top.1)]],
        14,
        0xffffff,
    )
    .scaled(Vec3::new(1.0, 1.0, 1.06))
}

// ---- the joints -------------------------------------------------------------------------------

/// A joint `(x, y, z)` from its parent, turned by these angles in the browser's 'YXZ' order.
fn joint(x: f32, y: f32, z: f32, rx: f32, ry: f32, rz: f32) -> Transform {
    Transform::from_xyz(x, y, z).with_rotation(Quat::from_euler(EulerRot::YXZ, ry, rx, rz))
}

/// The bones of an arm of the model from the shoulder, which is this far from the middle of the back:
/// to the elbow and on to the middle of the closed hand. They are those of the left arm.
const SHOULDER: Vec3 = Vec3::new(0.203, 0.367, -0.056);
const UPPER: Vec3 = Vec3::new(0.050, -0.235, -0.007);

fn arm_bones(side: usize) -> [Vec3; 3] {
    let mirror = Vec3::new(if side == 0 { 1.0 } else { -1.0 }, 1.0, 1.0);
    [SHOULDER * mirror, UPPER * mirror, crate::clothes::HELD * mirror]
}

/// Where the hand of an arm is that is turned so, seen from the back.
fn grip(side: usize, (upper, fore): (Quat, Quat)) -> Vec3 {
    let [shoulder, elbow, hand] = arm_bones(side);
    shoulder + upper * (elbow + fore * hand)
}

/// How the arm on this side is turned when its hand holds something there, or reaches out for it.
fn grasp(side: usize, at: Vec3) -> (Quat, Quat) {
    let [shoulder, elbow, hand] = arm_bones(side);
    let reach = at - shoulder;
    // the elbow bends until the hand is as far away as that: a cos + b sin = c
    let a = elbow.y * hand.y + elbow.z * hand.z;
    let b = elbow.y * hand.z - elbow.z * hand.y;
    let c = (reach.length_squared() - elbow.length_squared() - hand.length_squared()) * 0.5
        - elbow.x * hand.x;
    let size = a.hypot(b);
    let bend = (c / size).clamp(-0.85, 0.999).acos() + b.atan2(a);
    let fore = Quat::from_rotation_x(-bend.clamp(0.0, 2.5));
    let from = (elbow + fore * hand).normalize();
    (Quat::from_rotation_arc(from, reach.normalize_or(Vec3::NEG_Y)), fore)
}

fn positive(v: f32) -> f32 {
    v.max(0.0)
}

/// The local transforms of every joint of a figure in this pose, as crowd.ts `add`.
#[derive(Debug, PartialEq)]
struct Rig {
    root: Transform,
    pelvis: Transform,
    torso: Transform,
    head: Transform,
    thigh: [Transform; 2],
    shin: [Transform; 2],
    arm: [Transform; 2],
    fore: [Transform; 2],
    tool: Transform,
    shield: Transform,
    horse: Transform,
    horse_legs: [Transform; 4],
    legs: [crate::clothes::Leg; 2],
    hop: f32,
}

/// Where the left foot is while walking, from 1 (in front) to -1 (behind): it stands still on the
/// ground while the body goes past it, and then swings forward again.
fn footfall(phase: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    let u = ((phase - FRAC_PI_2) / PI).rem_euclid(2.0);
    if u < 1.0 {
        1.0 - 2.0 * u
    } else {
        let t = u - 1.0;
        ((12.0 - 8.0 * t) * t - 2.0) * t - 1.0
    }
}

/// The joints of a figure, for the bodies with a skeleton (`character_art.rs`).
pub(crate) fn posture(d: &Draw) -> character_art::Posture {
    rig(d).posture()
}

impl Rig {
    fn posture(&self) -> character_art::Posture {
        character_art::Posture {
            pelvis: self.pelvis.rotation,
            torso: self.torso.rotation,
            head: self.head.rotation,
            thigh: self.thigh.map(|joint| joint.rotation),
            shin: self.shin.map(|joint| joint.rotation),
            arm: self.arm.map(|joint| joint.rotation),
            fore: self.fore.map(|joint| joint.rotation),
            legs: self.legs,
            hop: self.hop,
        }
    }
}

/// How much higher than on their feet somebody sits on a horse.
pub(crate) const SEAT: f32 = 0.74;

/// Where the soles of a rider are.
#[cfg(test)]
pub(crate) fn rider_feet(d: &Draw) -> [Vec3; 2] {
    let rig = rig(d);
    [0, 1].map(|side| (rig.root * rig.pelvis * rig.thigh[side] * rig.shin[side]).transform_point(Vec3::new(0.0, -0.40, 0.05)))
}

/// Where the horse of this figure is, for what lies on its back.
pub(crate) fn horse_back(d: &Draw) -> Transform {
    let rig = rig(d);
    rig.root * rig.horse
}

fn rig(d: &Draw) -> Rig {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (phase, speed) = (d.phase, d.speed);
    let walk = matches!(d.pose, Pose::Walk | Pose::Joust);
    let level = if d.pose == Pose::Joust { d.swing.unwrap_or(0.0) } else { 0.0 };
    let fast = (speed / 4.0).clamp(0.0, 1.3);
    let stride = if walk {
        (0.26 + 0.17 * speed).clamp(0.3, 1.0)
    } else {
        0.0
    };
    let mounted = d.look.mounted;
    // (who rides sits still while the horse walks)
    let s = if walk && !mounted { phase.sin() } else { 0.0 };
    let t = d.look.tool;
    let cough = if d.look.ill && d.pose == Pose::Idle { coughing(phase) } else { 0.0 };
    let lean = if walk { 0.03 + 0.13 * fast } else { 0.0 }
        + if d.pose == Pose::Fight { 0.1 } else { 0.10 * level }
        + if d.pose == Pose::Work {
            // over the ground, over a bench, or upright
            let bow = match t {
                tool::HOE | tool::FORK => 0.38,
                tool::HAMMER | tool::CROSSBOW => 0.16,
                _ => 0.24,
            };
            bow + 0.06 * (phase * 6.0).sin()
        } else {
            0.0
        }
        + if d.look.ill && !d.look.mounted && matches!(d.pose, Pose::Idle | Pose::Walk) {
            0.24 + 0.22 * cough
        } else {
            0.0
        };
    let twist = if walk { 0.12 * s * (0.6 + fast) } else { 0.0 };
    let idle = if d.pose == Pose::Idle {
        (phase * 1.5).sin()
    } else {
        0.0
    };
    let lift = if mounted { SEAT } else { 0.0 };

    let lies = d.pose == Pose::Lie;
    let root = Transform::from_translation(d.at + Vec3::Y * if lies { 0.16 } else { lift } * d.scale)
        .with_rotation(Quat::from_rotation_y(d.yaw) * Quat::from_rotation_x(if lies { -FRAC_PI_2 } else { 0.0 }))
        .with_scale(Vec3::splat(d.scale));
    // the horse under a rider: it bobs and pitches with its gait
    let (gallop, trot) = (speed > 5.0, speed > 2.2);
    let horse_bob = if walk {
        (phase * if gallop { 1.0 } else { 2.0 }).sin().abs()
            * if gallop {
                0.14
            } else if trot {
                0.06
            } else {
                0.03
            }
    } else {
        0.0
    };
    let horse = joint(
        0.0,
        -lift + horse_bob,
        0.0,
        if walk {
            phase.sin() * if gallop { 0.07 } else { 0.03 }
        } else {
            0.0
        },
        0.0,
        0.0,
    )
    .with_scale(Vec3::splat(1.05));
    let offsets = if gallop {
        GALLOP
    } else if trot {
        TROT
    } else {
        WALK
    };
    let amplitude = if walk {
        if gallop {
            0.95
        } else if trot {
            0.6
        } else {
            0.42
        }
    } else {
        0.0
    };
    let horse_legs = std::array::from_fn(|k| {
        let (x, z) = HORSE_LEGS[k];
        joint(
            x,
            HORSE_HIP,
            z,
            -(amplitude * (phase + offsets[k]).sin()),
            0.0,
            0.0,
        )
    });

    // legs: the thigh swings at the hip, the shin folds at the knee
    let legs = if mounted {
        [(1.0, 1.1); 2]
    } else if d.pose == Pose::Sit {
        [(1.5, 0.75); 2]
    } else if lies {
        [(0.06, 0.10), (0.02, 0.03)]
    } else if walk {
        // half a step forward and half a step back (the gait takes such steps, `villagers.rs`)
        let reach = ((0.55 + 0.13 * speed) * 0.5 / 0.93).min(0.72).asin();
        let bend = (0.45 + 0.22 * speed).clamp(0.4, 1.5);
        [phase, phase + PI].map(|step| {
            let swing = positive((step + 0.25).cos()).powf(1.4);
            (reach * footfall(step), bend * swing + 0.05)
        })
    } else if d.pose == Pose::Fight {
        [(0.4, 0.25), (-0.28, 0.45)]
    } else if d.pose == Pose::Work {
        // one foot before the other, and the weight from one to the other
        let shift = 0.05 * (phase * 6.0).sin();
        [(0.28 + shift, 0.24 + shift), (-0.20 + shift, 0.14 - shift)]
    } else {
        let w = (phase * 0.35).sin() * 0.05;
        [(w, 0.04), (-w, 0.04 + positive((phase * 0.35).sin()) * 0.06)]
    };
    // a runner is off the ground between two steps
    let hop = if mounted {
        // up and down with the back of the horse, whatever the legs do
        horse_bob + crate::clothes::sink(&legs, crate::clothes::THIGH, crate::clothes::SHIN)
    } else if walk {
        phase.sin().abs() * 0.06 * ((speed - 2.4) / 2.4).clamp(0.0, 1.0)
    } else if d.pose == Pose::Cheer {
        positive((phase * 8.0).sin()) * 0.07
    } else {
        0.0
    };
    let hip = if mounted {
        0.8 + horse_bob
    } else {
        0.8 - crate::clothes::sink(&legs, 0.4, 0.4) + hop
    };
    let pelvis = joint(0.0, hip, 0.0, 0.0, 0.0, -twist * 0.6);
    let torso = joint(0.0, hip + idle * 0.012, 0.0, lean, twist, 0.0);
    let head = joint(
        0.0,
        0.62,
        0.0,
        if d.pose == Pose::Fight {
            -0.08
        } else if d.look.ill {
            0.10 + 0.25 * cough
        } else {
            -lean * 0.5
        },
        if lies {
            0.35
        } else if d.pose == Pose::Idle && !d.look.ill {
            0.45 * (phase * 0.5).sin()
        } else {
            -twist * 0.8
        },
        0.0,
    );

    let spread = if mounted {
        0.5
    } else if d.pose == Pose::Fight {
        0.08
    } else {
        0.0
    };
    let thigh = [
        joint(0.11, 0.0, 0.0, -legs[0].0, 0.0, spread),
        joint(-0.11, 0.0, 0.0, -legs[1].0, 0.0, -spread),
    ];
    let shin = [
        joint(0.0, -0.4, 0.0, legs[0].1, 0.0, 0.0),
        joint(0.0, -0.4, 0.0, legs[1].1, 0.0, 0.0),
    ];

    // arms swing opposite to the leg on the same side; elbows flex
    let swing = if d.pose == Pose::Fight {
        d.swing.unwrap_or(0.0)
    } else {
        0.0
    };
    // `r` is the right arm, which holds the tool, `l` the left
    let mut ur = stride * 0.85 * s;
    let mut ul = -stride * 0.85 * s;
    let mut er = -(0.2 + 0.1 * speed + 0.3 * positive(ur));
    let mut el = -(0.2 + 0.1 * speed + 0.3 * positive(ul));
    let long = matches!(t, tool::SPEAR | tool::FORK | tool::STAFF | tool::HOE);
    // how far the tool leans forward from upright, unless it just hangs from the hand
    let mut aim = match t {
        tool::AXE | tool::PICK | tool::HAMMER | tool::CLUB => None,
        tool::SWORD => Some(0.32),
        _ => Some(0.18),
    };
    // with both hands: where the right one is before the back, how far the tool points to the left,
    // and how much further along it the left hand is
    let mut both: Option<(Vec3, f32, f32)> = None;
    match d.pose {
        Pose::Idle => {
            ur = 0.04 * idle;
            ul = -0.04 * idle;
            er = -0.12;
            el = -0.12;
        }
        Pose::Work => {
            let sw = (phase * 6.0).sin();
            match t {
                // both hands swing it from above the head down
                tool::AXE | tool::PICK => {
                    let ahead = 0.36 + 0.12 * (1.0 - sw * sw) - 0.26 * positive(sw).powi(2);
                    both = Some((Vec3::new(-0.05, 0.34 + 0.38 * sw, ahead), 0.0, -0.11));
                    aim = Some(0.85 - 1.35 * sw);
                }
                // both hands push it to and fro low before the feet
                tool::HOE | tool::FORK => {
                    both = Some((Vec3::new(-0.15, 0.07 + 0.05 * sw, 0.14 + 0.05 * sw), 0.3, 0.24));
                    aim = Some(if t == tool::HOE { 2.42 + 0.26 * sw } else { 1.85 - 0.35 * sw });
                }
                // busy with something on the bench
                0 => {
                    ur = 0.62 + 0.20 * sw;
                    er = -0.72;
                    ul = 0.62 - 0.20 * sw;
                    el = -0.72;
                }
                _ => {
                    ur = 0.9 + 0.7 * sw;
                    er = -(0.5 + 0.9 * positive((phase * 6.0 + 1.0).sin()));
                    ul = 0.55;
                    el = -0.7;
                    aim = Some(0.6 - 1.0 * sw);
                }
            }
        }
        Pose::Fight => {
            if long {
                let thrust = (swing * PI).sin();
                ur = 0.68 + 0.60 * thrust;
                er = -0.48;
                aim = Some(1.25 + 0.30 * thrust);
                if d.look.shield.is_none() {
                    // (it slides through the left hand)
                    let at = Vec3::new(-0.17, 0.10, 0.06 + 0.22 * thrust);
                    both = Some((at, 0.3, 0.28 - 0.20 * thrust));
                }
            } else if swing > 0.0 {
                let k = ((1.0 - swing) * FRAC_PI_2).sin();
                ur = 2.4 - 1.9 * k;
                er = -0.9 * (1.0 - k);
                aim = Some(1.85 - 2.5 * swing);
            } else {
                ur = 1.0 + 0.1 * (phase * 4.0).sin();
                er = -0.9;
                aim = Some(0.32);
            }
            ul = 0.8;
            el = -0.8;
        }
        Pose::Sit => {
            ur = 0.65 + 0.14 * (phase * 2.0).sin();
            ul = ur;
            er = -0.85;
            el = -0.85;
        }
        Pose::Cheer => {
            ur = 2.55 + 0.30 * (phase * 9.0).sin();
            ul = 2.55 + 0.30 * (phase * 9.0 + 1.3).sin();
            er = -0.35;
            el = -0.35;
        }
        Pose::Joust => {
            // the hand at the hip, and the lance under the arm
            ur = 0.25 - 0.55 * level;
            er = -0.9 - 0.45 * level;
            aim = Some(0.10 + 1.42 * level);
            both = None;
        }
        Pose::Walk => {}
        Pose::Lie => {
            (ur, ul, er, el) = (0.05, 0.12, -0.25, -0.45);
        }
    }
    if long && !matches!(d.pose, Pose::Fight | Pose::Work) {
        ur = 0.25;
        er = -0.9;
    }
    // where the left hand is when it does not hold the tool itself: from the right one
    let mut beside = None;
    if t == tool::BOW {
        if matches!(d.pose, Pose::Fight | Pose::Work) {
            // drawn: the bow before them, the other hand at the string
            both = Some((Vec3::new(-0.05, 0.38, 0.50), 0.0, 0.0));
            aim = Some(0.0);
            beside = Some(Vec3::new(0.02, 0.0, -0.30));
        } else {
            aim = Some(0.12);
        }
    }
    if t == tool::CROSSBOW {
        if walk {
            // shouldered on the march
            (ur, er, ul, el) = (0.5, -1.0, 0.35, -0.9);
            aim = Some(0.25);
        } else if d.pose == Pose::Work {
            // its nose on the ground, while he turns the windlass
            (ur, er, ul, el) = (0.45, -0.5, 0.75, -0.9 - 0.25 * (phase * 9.0).sin());
            aim = Some(2.6);
        } else {
            // levelled, with its butt at the shoulder
            both = Some((Vec3::new(-0.10, 0.28, 0.16), 0.0, 0.24));
            aim = Some(FRAC_PI_2);
        }
    }
    let mut right = match both {
        Some((at, ..)) => grasp(1, at),
        None => (Quat::from_rotation_x(-ur), Quat::from_rotation_x(er)),
    };
    let mut left = (Quat::from_rotation_x(-ul), Quat::from_rotation_x(el));
    if mounted && d.pose != Pose::Fight {
        // the reins in the left hand, and in the right one too if nothing else is
        let give = 0.03 * (phase * 2.0).sin();
        left = grasp(0, Vec3::new(0.07, -0.04, 0.33 + give));
        if t == 0 {
            right = grasp(1, Vec3::new(-0.07, -0.04, 0.33 + give));
        }
    }
    if tool::carried(t) && d.pose != Pose::Fight {
        aim = Some(0.0);
        if t == tool::BUCKET {
            // it hangs from an arm that hardly swings
            right = (Quat::from_rotation_x(-0.08 - 0.25 * ur), Quat::from_rotation_x(-0.12));
        } else {
            // before the belly, between both hands
            let at = Vec3::new(-0.16, 0.03 + 0.012 * (phase * 2.0).sin(), 0.30);
            right = grasp(1, at);
            beside = Some(Vec3::X * 0.32);
        }
    }
    if d.look.ill && d.pose == Pose::Idle && t == 0 && !mounted {
        // a hand before the mouth while coughing, else on the belly
        let at = Vec3::new(-0.10, 0.10, 0.24).lerp(Vec3::new(-0.03, 0.52, 0.22), (cough * 3.0).min(1.0));
        right = grasp(1, at);
    }
    // (the back leans too)
    // (a lance points over the neck of the horse, at who comes along on the left)
    let aside = both.map_or(0.20 * level, |both| both.1);
    let points = Quat::from_euler(EulerRot::YXZ, aside, aim.unwrap_or(0.0) - lean, 0.0);
    let wrist = match aim {
        Some(_) => (right.0 * right.1).inverse() * points,
        None => Quat::from_rotation_x(2.5),
    };
    if let Some(beside) = beside.or(both.map(|both| points * Vec3::Y * both.2)) {
        left = grasp(0, grip(1, right) + beside);
    }
    let arm_y = 0.56;
    Rig {
        root,
        pelvis,
        torso,
        head,
        thigh,
        shin,
        arm: [
            Transform::from_xyz(0.29, arm_y, 0.0).with_rotation(left.0),
            Transform::from_xyz(-0.29, arm_y, 0.0).with_rotation(right.0),
        ],
        fore: [
            Transform::from_xyz(0.0, -0.29, 0.0).with_rotation(left.1),
            Transform::from_xyz(0.0, -0.29, 0.0).with_rotation(right.1),
        ],
        tool: Transform::from_xyz(0.0, -0.3, 0.04).with_rotation(wrist),
        shield: Transform::from_xyz(0.08, -0.12, 0.2),
        horse,
        horse_legs,
        legs,
        hop,
    }
}

// ---- the pool ---------------------------------------------------------------------------------

fn spawn_figure(commands: &mut Commands, parts: &Parts) -> Entity {
    let mut part = |mesh: Option<&Handle<Mesh>>, shadow: bool| {
        let mut e = commands.spawn((Transform::default(), Visibility::Inherited));
        if let Some(mesh) = mesh {
            e.insert((
                Mesh3d(mesh.clone()),
                MeshMaterial3d::<StandardMaterial>::default(),
            ));
        }
        if !shadow {
            e.insert(NotShadowCaster);
        }
        e.id()
    };
    let pelvis = part(None, true);
    let torso = part(Some(&parts.torso), true);
    let head = part(Some(&parts.head), false);
    let hat = part(Some(&parts.hats[0]), false);
    let dress = part(Some(&parts.dress), true);
    let thigh = [
        part(Some(&parts.thigh), true),
        part(Some(&parts.thigh), true),
    ];
    let shin = [
        part(Some(&parts.shin), false),
        part(Some(&parts.shin), false),
    ];
    let arm = [
        part(Some(&parts.upper_arm), true),
        part(Some(&parts.upper_arm), true),
    ];
    let fore = [
        part(Some(&parts.fore), false),
        part(Some(&parts.fore), false),
    ];
    let tool = part(Some(&parts.tools[0]), false);
    let bucket_water = part(Some(&parts.bucket_water), false);
    let shield = part(Some(&parts.shields[0]), true);
    let horse = part(Some(&parts.horse), true);
    let horse_legs = std::array::from_fn(|_| part(Some(&parts.horse_leg), false));
    commands.entity(head).add_child(hat);
    commands.entity(torso).add_children(&[head, arm[0], arm[1]]);
    commands.entity(arm[0]).add_child(fore[0]);
    commands.entity(arm[1]).add_child(fore[1]);
    commands.entity(fore[1]).add_child(tool);
    commands.entity(tool).add_child(bucket_water);
    commands.entity(fore[0]).add_child(shield);
    commands.entity(thigh[0]).add_child(shin[0]);
    commands.entity(thigh[1]).add_child(shin[1]);
    commands.entity(pelvis).add_children(&thigh);
    commands.entity(horse).add_children(&horse_legs);
    commands
        .spawn((
            Name::new("Person"),
            Transform::default(),
            Visibility::Hidden,
            Figure {
                look: None,
                actor: None,
                mounted_actor: None,
                pelvis,
                torso,
                head,
                hat,
                dress,
                thigh,
                shin,
                arm,
                fore,
                tool,
                bucket_water,
                shield,
                horse,
                horse_legs,
            },
        ))
        .add_children(&[pelvis, torso, dress, horse])
        .id()
}

/// How finely somebody at this distance is drawn (0 the finest), and whether they move by themselves, without hat or
/// tool; `last` is how they were drawn until now. A crowd has more triangles than its village if this is too fine: on
/// Medium the plainest has to do as soon as somebody is no taller than some fifty pixels.
fn detail(quality: Quality, distance: f32, last: Option<(usize, bool)>) -> (usize, bool) {
    let (close, middle) = if quality == Quality::Medium { ((16.0, 19.0), (36.0, 40.0)) } else { ((35.0, 40.0), (75.0, 82.0)) };
    let within = |(near, far): (f32, f32), finer: bool| distance < if finer { far } else { near };
    let level = match last {
        last if within(close, last.is_some_and(|(level, _)| level == 0)) => 0,
        last if within(middle, last.is_none_or(|(level, _)| level < 2)) => 1,
        _ => 2,
    };
    (level, level == 2 && !within((75.0, 82.0), last.is_none_or(|(_, far)| !far)))
}

/// How many people appear in a frame, and how many change between their finer and plainer looks. All of a village at once
/// made the game stutter when it came near.
const NEW_A_FRAME: usize = 6;
const CHANGES_A_FRAME: usize = 4;

#[allow(clippy::too_many_arguments)]
fn pose(
    mut commands: Commands,
    crowd: Res<Crowd>,
    parts: Option<ResMut<Parts>>,
    mut paints: Paints,
    mut figures: Query<&mut Figure>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
    mut looks: Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    mut pool: Local<Vec<Entity>>,
    art: Res<CharacterArt>,
    (quality, graphics, options, scene_motion): (
        Res<Quality>,
        Res<Graphics>,
        Res<crate::renderer_options::RendererOptions>,
        Res<crate::atmosphere::SceneMotion>,
    ),
    (prefs, roster): (Res<crate::settings::Prefs>, Res<crate::villagers::Roster>),
    camera: Option<Single<(&GlobalTransform, &Projection), With<Camera3d>>>,
    mut players: Query<&mut AnimationPlayer>,
    mut motion_materials: ResMut<Assets<MotionMaterial>>,
    mut motion_cache: Local<HashMap<(u8, u32, bool), Handle<MotionMaterial>>>,
) {
    let Some(mut parts) = parts else {
        return;
    };
    // The browser hides everybody too, but never the one the camera goes along with.
    let people = if prefs.figures || roster.following().is_some() {
        &crowd.people[..]
    } else {
        &[]
    };
    // grow the pool (new figures are posed from the next frame on)
    let room = pool.len() + NEW_A_FRAME;
    while pool.len() < people.len().min(room) {
        let figure = spawn_figure(&mut commands, &parts);
        pool.push(figure);
    }
    let mut changes = CHANGES_A_FRAME;
    for (index, &entity) in pool.iter().enumerate() {
        let Ok(mut figure) = figures.get_mut(entity) else {
            continue;
        };
        let Some(draw) = people.get(index) else {
            if let Ok(mut v) = visibility.get_mut(entity) {
                v.set_if_neq(Visibility::Hidden);
            }
            continue;
        };
        if let Ok(mut v) = visibility.get_mut(entity) {
            v.set_if_neq(Visibility::Inherited);
        }
        let profile = options.resolve(*quality, &graphics, crate::renderer_options::Group::People);
        let distance = camera
            .as_ref()
            .map_or(0.0, |camera| camera.0.translation().distance(draw.at) * crate::camera::shrinking(camera.1));
        let mut wanted = art.person.as_ref().and_then(|person| {
            if profile == Quality::Low || draw.look.mounted && draw.look.riderless {
                return None;
            }
            let last = figure.actor.as_ref().map(|actor| (actor.level, actor.distant));
            let (level, far) = detail(profile, distance, last);
            // (from afar a rider is a few plain pieces)
            if draw.look.mounted && level == 2 {
                return None;
            }
            Some((person, level, far && art.motion.is_some() && person.has_motion_mesh()))
        });
        let rig = rig(draw);
        let mut restored_rigid = false;
        let has = figure.actor.as_ref().map(|actor| (actor.level, actor.distant));
        // (who rides or stands close by does not wait)
        if has != wanted.as_ref().map(|(_, level, far)| (*level, *far))
            && changes == 0
            && !draw.look.mounted
            && distance > 25.0
        {
            wanted = has.zip(art.person.as_ref()).map(|((level, far), person)| (person, level, far));
        }
        if has != wanted.as_ref().map(|(_, level, far)| (*level, *far)) {
            changes = changes.saturating_sub(1);
            let was_skinned = figure.actor.is_some();
            if let Some(actor) = figure.actor.take() {
                commands.entity(figure.head).add_child(figure.hat);
                commands.entity(figure.fore[1]).add_child(figure.tool);
                commands.entity(figure.fore[0]).add_child(figure.shield);
                commands.entity(actor.root).despawn();
            }
            if let Some((person, level, far)) = wanted {
                let actor = if far {
                    person.spawn_distant(&mut commands, entity)
                } else {
                    let actor = person.spawn(&mut commands, entity, level, Some(&rig.posture()));
                    commands.entity(actor.head).add_child(figure.hat);
                    commands.entity(actor.hand).add_child(figure.tool);
                    commands.entity(actor.shield_arm).add_child(figure.shield);
                    actor
                };
                figure.actor = Some(actor);
                if !was_skinned {
                    for (piece, _) in rigid_meshes(&figure, &parts) {
                        commands.entity(piece).remove::<Mesh3d>();
                    }
                }
            } else if was_skinned {
                for (piece, mesh) in rigid_meshes(&figure, &parts) {
                    commands.entity(piece).insert(Mesh3d(mesh.clone()));
                }
                restored_rigid = true;
            }
            figure.look = None;
        }
        let horse = art
            .animals
            .get("horse")
            .filter(|_| draw.look.mounted && profile != Quality::Low);
        let horse_level = horse.map(|_| {
            if profile != Quality::Medium && distance < 35.0 {
                0
            } else if distance < 82.0 {
                1
            } else {
                2
            }
        });
        if figure.mounted_actor.as_ref().map(|actor| actor.level) != horse_level {
            if let Some(actor) = figure.mounted_actor.take() {
                commands.entity(actor.root).despawn();
            }
            if let Some((horse, level)) = horse.zip(horse_level) {
                figure.mounted_actor = Some(horse.spawn(&mut commands, figure.horse, level, None));
                for piece in std::iter::once(figure.horse).chain(figure.horse_legs) {
                    commands.entity(piece).remove::<Mesh3d>();
                }
            } else {
                commands
                    .entity(figure.horse)
                    .insert(Mesh3d(parts.horse.clone()));
                for piece in figure.horse_legs {
                    commands
                        .entity(piece)
                        .insert(Mesh3d(parts.horse_leg.clone()));
                }
                restored_rigid = true;
            }
            figure.look = None;
        }
        // (the skeleton's own linen has the gown)
        let bare = figure.actor.is_none();
        let appearance_changed = figure.look != Some(draw.look);
        if appearance_changed {
            figure.look = Some(draw.look);
            dress_figure(
                &figure,
                &draw.look,
                &mut parts,
                &mut paints,
                &mut looks,
                &mut visibility,
            );
            if let Ok(mut shown) = visibility.get_mut(figure.dress) {
                let on = bare && draw.look.dress && !(draw.look.mounted && draw.look.riderless);
                shown.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
            if let Some(actor) = &figure.actor
                && let Some((person, ..)) = wanted
                && let Some(linen) = person.linen(actor, draw.look.dress)
                && let Some(&(piece, _)) =
                    actor.parts.iter().find(|(_, fabric)| *fabric == Fabric::Linen)
            {
                commands.entity(piece).insert(Mesh3d(linen));
            }
            if let Some(actor) = &figure.actor
                && !actor.distant
            {
                for &(piece, fabric) in &actor.parts {
                    let (colour, surface) = skin_tint(fabric, &draw.look);
                    let material = parts.material(&mut paints, colour, surface);
                    commands.entity(piece).insert(MeshMaterial3d(material));
                }
            }
            if let Some(actor) = &figure.mounted_actor {
                let coat = if draw.look.coat == 0 {
                    HORSE_COAT
                } else {
                    draw.look.coat
                };
                for &(piece, fabric) in &actor.parts {
                    let tint = match fabric {
                        Fabric::Linen | Fabric::Hose | Fabric::Trim => coat,
                        Fabric::Skin => 0x997662,
                        Fabric::Leather | Fabric::Hair | Fabric::Eyes | Fabric::Sclera => DARK,
                    };
                    let material = parts.material(&mut paints, tint, Surface::Leather);
                    commands.entity(piece).insert(MeshMaterial3d(material));
                }
            }
        }
        if let Some(actor) = &mut figure.actor {
            let wants_tabard = profile == Quality::Ultra && draw.look.armor && !actor.distant;
            match (wants_tabard, actor.tabard) {
                (true, None) => {
                    if let Some((bone, transform)) = art
                        .person
                        .as_ref()
                        .and_then(|person| person.tabard_anchor(actor))
                    {
                        let linen = parts.material(&mut paints, draw.look.body, Surface::Linen);
                        let tabard = commands
                            .spawn((
                                Mesh3d(parts.tabard.clone()),
                                MeshMaterial3d(linen),
                                transform,
                                crate::physics_cloth::ClothPin::Line,
                                NotShadowCaster,
                            ))
                            .id();
                        commands.entity(bone).add_child(tabard);
                        actor.tabard = Some(tabard);
                    }
                }
                (false, Some(tabard)) => {
                    commands.entity(tabard).despawn();
                    actor.tabard = None;
                }
                (true, Some(tabard)) if appearance_changed => {
                    let linen = parts.material(&mut paints, draw.look.body, Surface::Linen);
                    commands.entity(tabard).insert(MeshMaterial3d(linen));
                }
                _ => {}
            }
        }
        if let Some(actor) = &mut figure.actor
            && actor.distant
            && let Some(atlas) = &art.motion
        {
            let clip = character_art::distant_clip(draw);
            if appearance_changed || actor.motion_clip != Some(clip) {
                actor.motion_clip = Some(clip);
                for &(piece, fabric) in &actor.parts {
                    let (colour, surface) = skin_tint(fabric, &draw.look);
                    let (colour, metal) = (from_afar(colour, surface), surface.metal());
                    let material = motion_cache
                        .entry((clip, colour, metal))
                        .or_insert_with(|| {
                            motion_materials.add(character_art::motion_material(
                                atlas.clone(),
                                rgb(colour),
                                clip,
                                metal,
                                scene_motion.buffer.clone(),
                            ))
                        });
                    commands
                        .entity(piece)
                        .insert(MeshMaterial3d(material.clone()));
                }
            }
        }
        if restored_rigid {
            figure.look = None;
        }
        if let Some(horse) = horse
            && let Some(actor) = &mut figure.mounted_actor
            && let Ok(mut player) = players.get_mut(actor.root)
        {
            horse.animate_animal(
                actor,
                &mut player,
                draw.speed * 0.62,
                draw.phase,
                draw.phase,
                false,
            );
        }
        let carrying_bucket = draw.look.tool == tool::BUCKET;
        if let Ok(mut surface) = visibility.get_mut(figure.bucket_water) {
            surface.set_if_neq(if carrying_bucket {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        if carrying_bucket && appearance_changed {
            let water = parts.material(&mut paints, 0xffffff, Surface::Plain);
            commands
                .entity(figure.bucket_water)
                .insert(MeshMaterial3d(water));
        }
        let mut set = |e: Entity, t: Transform| {
            if let Ok(mut transform) = transforms.get_mut(e) {
                *transform = t;
            }
        };
        let mut tool = rig.tool;
        if let Some((person, _, false)) = wanted
            && let Some(actor) = &figure.actor
        {
            person.pose(actor, &rig.posture(), &mut set);
            tool.translation = arm_bones(1)[2];
        }
        set(entity, rig.root);
        set(figure.pelvis, rig.pelvis);
        set(figure.torso, rig.torso);
        set(figure.head, rig.head);
        set(figure.tool, tool);
        if carrying_bucket {
            let phase = draw.phase * 1.65;
            let slosh = if draw.pose == Pose::Walk {
                (draw.speed * 0.037).min(0.14)
            } else {
                0.03
            };
            set(
                figure.bucket_water,
                Transform::from_xyz(0.0, -0.015, 0.12).with_rotation(Quat::from_euler(
                    EulerRot::XYZ,
                    phase.sin() * slosh,
                    0.0,
                    phase.cos() * slosh * 0.73,
                )),
            );
        }
        set(figure.shield, rig.shield);
        for side in 0..2 {
            set(figure.thigh[side], rig.thigh[side]);
            set(figure.shin[side], rig.shin[side]);
            set(figure.arm[side], rig.arm[side]);
            set(figure.fore[side], rig.fore[side]);
        }
        if draw.look.mounted {
            set(figure.horse, rig.horse);
            for k in 0..4 {
                set(figure.horse_legs[k], rig.horse_legs[k]);
            }
        }
    }
}

/// The colour of somebody far away, where stains are too small to see.
fn from_afar(colour: u32, surface: Surface) -> u32 {
    match surface {
        Surface::Stained(Stain::Spattered, _) => mix(colour, 0x5a0c0a, 0.2),
        Surface::Stained(Stain::Soaked, _) => mix(colour, 0x5a0c0a, 0.5),
        Surface::Stained(Stain::Sores, _) => mix(colour, 0x7a4038, 0.12),
        Surface::Stained(Stain::Rot, _) => mix(colour, 0x35331f, 0.4),
        _ => colour,
    }
}

/// The colour of a part of somebody, and what it is made of with what is on it.
fn skin_tint(fabric: Fabric, look: &Look) -> (u32, Surface) {
    let (colour, surface) = clean_tint(fabric, look);
    let stain = match fabric {
        Fabric::Eyes | Fabric::Sclera | Fabric::Hair | Fabric::Leather => None,
        _ if look.rot && fabric == Fabric::Skin => Some(Stain::Rot),
        Fabric::Linen | Fabric::Trim if look.blood > 1 => Some(Stain::Soaked),
        _ if look.blood > 1 || look.blood > 0 && fabric != Fabric::Hose => Some(Stain::Spattered),
        Fabric::Skin if look.sores => Some(Stain::Sores),
        _ => None,
    };
    (colour, stain.map_or(surface, |stain| Surface::Stained(stain, surface == Surface::Iron)))
}

fn clean_tint(fabric: Fabric, look: &Look) -> (u32, Surface) {
    match fabric {
        Fabric::Linen => (
            look.body,
            if look.armor {
                Surface::Iron
            } else {
                Surface::Linen
            },
        ),
        Fabric::Hose => (look.legs, Surface::Wool),
        Fabric::Skin => (look.skin, Surface::Plain),
        Fabric::Leather => (LEATHER, Surface::Leather),
        Fabric::Hair => (
            if look.skin > 0xdeb99c {
                0x775236
            } else {
                0x4b3426
            },
            Surface::Plain,
        ),
        Fabric::Eyes => (0x4d392f, Surface::Plain),
        Fabric::Sclera => (0xc3b4a1, Surface::Plain),
        Fabric::Trim => (look.body, Surface::Wool),
    }
}

fn rigid_meshes<'a>(figure: &Figure, parts: &'a Parts) -> [(Entity, &'a Handle<Mesh>); 10] {
    [
        (figure.torso, &parts.torso),
        (figure.head, &parts.head),
        (figure.thigh[0], &parts.thigh),
        (figure.thigh[1], &parts.thigh),
        (figure.shin[0], &parts.shin),
        (figure.shin[1], &parts.shin),
        (figure.arm[0], &parts.upper_arm),
        (figure.arm[1], &parts.upper_arm),
        (figure.fore[0], &parts.fore),
        (figure.fore[1], &parts.fore),
    ]
}

fn fit_feet(
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    scene: Res<crate::scene::WorldScene>,
    figures: Query<(&Figure, &Transform, &Visibility)>,
    mut transforms: Query<&mut Transform, Without<Figure>>,
) {
    if !matches!(
        options.resolve(*quality, &graphics, crate::renderer_options::Group::People),
        Quality::High | Quality::Ultra
    ) {
        return;
    }
    for (figure, transform, visibility) in &figures {
        if *visibility != Visibility::Hidden
            && let Some(actor) = &figure.actor
            && actor.level < 2
            // (not of who lies down)
            && transform.up().y > 0.7
        {
            actor.fit_feet(*transform, &mut transforms, scene.ground());
        }
    }
}

fn dress_figure(
    figure: &Figure,
    look: &Look,
    parts: &mut Parts,
    paints: &mut Paints,
    meshes: &mut Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>)>,
    visibility: &mut Query<&mut Visibility>,
) {
    let [body, legs, skin] = [Fabric::Linen, Fabric::Hose, Fabric::Skin].map(|fabric| {
        let (colour, surface) = skin_tint(fabric, look);
        parts.material(paints, colour, surface)
    });
    let skirt = if look.blood > 0 { body.clone() } else { parts.material(paints, look.body, Surface::Linen) };
    let hat = look.hat.map(|h| {
        let surface = HAT_SURFACES[usize::from(h).min(HAT_SURFACES.len() - 1)];
        parts.material(paints, 0xffffff, surface)
    });
    let wood = parts.material(paints, 0xffffff, Surface::Plain);
    let shield = look
        .shield
        .map(|(_, colour)| parts.material(paints, colour, Surface::Leather));
    let coat = parts.material(
        paints,
        if look.coat == 0 {
            HORSE_COAT
        } else {
            look.coat
        },
        Surface::Leather,
    );
    let mut paint = |e: Entity, material: &Handle<StandardMaterial>| {
        if let Ok((_, mut m)) = meshes.get_mut(e)
            && m.0 != *material
        {
            m.0 = material.clone();
        }
    };
    paint(figure.torso, &body);
    paint(figure.dress, &skirt);
    paint(figure.head, &skin);
    paint(figure.tool, &wood);
    if let Some(hat) = &hat {
        paint(figure.hat, hat);
    }
    if let Some(shield) = &shield {
        paint(figure.shield, shield);
    }
    paint(figure.horse, &coat);
    for leg in figure.horse_legs {
        paint(leg, &coat);
    }
    for side in 0..2 {
        paint(figure.thigh[side], &legs);
        paint(figure.shin[side], &legs);
        paint(figure.arm[side], &body);
        paint(figure.fore[side], &body);
    }
    let mut show = |e: Entity, on: bool| {
        if let Ok(mut v) = visibility.get_mut(e) {
            v.set_if_neq(if on {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    };
    let rider = !(look.mounted && look.riderless);
    show(figure.pelvis, rider);
    show(figure.torso, rider);
    show(figure.dress, look.dress && rider);
    show(figure.hat, look.hat.is_some());
    show(figure.tool, look.tool > 0);
    show(figure.shield, look.shield.is_some());
    show(figure.horse, look.mounted);
    let mut mesh = |e: Entity, handle: &Handle<Mesh>| {
        if let Ok((mut m, _)) = meshes.get_mut(e)
            && m.0 != *handle
        {
            m.0 = handle.clone();
        }
    };
    if let Some(h) = look.hat {
        mesh(
            figure.hat,
            &parts.hats[usize::from(h).min(parts.hats.len() - 1)],
        );
    }
    if look.tool > 0 {
        mesh(
            figure.tool,
            &parts.tools[usize::from(look.tool - 1).min(parts.tools.len() - 1)],
        );
    }
    if let Some((kind, _)) = look.shield {
        mesh(
            figure.shield,
            &parts.shields[usize::from(kind).min(parts.shields.len() - 1)],
        );
    }
}

// ---- geometry ---------------------------------------------------------------------------------

/// A small mesh with vertex colours and texture coordinates in metres, built from boxes and
/// lathed shapes as the browser builds its parts (the colour of a part multiplies the person's
/// colour).
#[derive(Default, Clone)]
pub(crate) struct Geo {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

fn linear(hex: u32) -> [f32; 4] {
    rgb(hex).to_linear().to_f32_array()
}

impl Geo {
    /// A box of this size centred at `at`.
    pub(crate) fn boxed(size: Vec3, hex: u32, at: Vec3) -> Self {
        let mut g = Geo::default();
        let h = size * 0.5;
        let c = linear(hex);
        for (normal, u, v) in [
            (Vec3::X, Vec3::Z, Vec3::Y),
            (Vec3::NEG_X, Vec3::Z, Vec3::Y),
            (Vec3::Y, Vec3::X, Vec3::Z),
            (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            (Vec3::Z, Vec3::X, Vec3::Y),
            (Vec3::NEG_Z, Vec3::X, Vec3::Y),
        ] {
            let base = g.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let p = (normal + u * a + v * b) * h + at;
                g.positions.push(p.to_array());
                g.normals.push(normal.to_array());
                g.uvs.push([p.dot(u), -p.dot(v)]);
                g.colours.push(c);
            }
            g.quad(base, base + 1, base + 2, base + 3, normal);
        }
        g
    }

    /// Turns a profile of (radius, height) polylines round the y axis. Each polyline gets its own
    /// smooth normals, so a cylinder's caps keep a sharp edge. The texture wraps round at the
    /// profile's mean radius and runs up with the height (out from the axis on a flat cap).
    pub(crate) fn lathe(profiles: &[&[(f32, f32)]], segments: u32, hex: u32) -> Self {
        let mut g = Geo::default();
        let c = linear(hex);
        let all: Vec<f32> = profiles
            .iter()
            .flat_map(|p| p.iter().map(|q| q.0))
            .collect();
        let around = (all.iter().sum::<f32>() / all.len().max(1) as f32).max(0.02);
        for profile in profiles {
            let base = g.positions.len() as u32;
            let n = profile.len();
            let flat = profile.iter().all(|q| (q.1 - profile[0].1).abs() < 1e-5);
            for s in 0..=segments {
                let a = s as f32 / segments as f32 * std::f32::consts::TAU;
                let (sin, cos) = a.sin_cos();
                for i in 0..n {
                    let (r, y) = profile[i];
                    let prev = profile[i.saturating_sub(1)];
                    let next = profile[(i + 1).min(n - 1)];
                    let (dr, dy) = (next.0 - prev.0, next.1 - prev.1);
                    let along = Vec2::new(dy, -dr).normalize_or(Vec2::Y);
                    g.positions.push([r * sin, y, r * cos]);
                    g.normals
                        .push(Vec3::new(along.x * sin, along.y, along.x * cos).to_array());
                    g.uvs.push([a * around, if flat { r } else { -y }]);
                    g.colours.push(c);
                }
            }
            for s in 0..segments {
                for i in 0..n as u32 - 1 {
                    let a = base + s * n as u32 + i;
                    let b = a + n as u32;
                    let outward =
                        Vec3::from(g.normals[a as usize]) + Vec3::from(g.normals[b as usize + 1]);
                    g.quad(a, b, b + 1, a + 1, outward);
                }
            }
        }
        g
    }

    /// A tapered cylinder (radius on top, at the bottom), centred, with caps.
    pub(crate) fn cylinder(top: f32, bottom: f32, height: f32, segments: u32, hex: u32) -> Self {
        let h = height * 0.5;
        Self::lathe(
            &[
                &[(0.0, -h), (bottom, -h)],
                &[(bottom, -h), (top, h)],
                &[(top, h), (0.0, h)],
            ],
            segments,
            hex,
        )
    }

    pub(crate) fn cone(radius: f32, height: f32, segments: u32, hex: u32) -> Self {
        let h = height * 0.5;
        Self::lathe(
            &[&[(0.0, -h), (radius, -h)], &[(radius, -h), (0.0, h)]],
            segments,
            hex,
        )
    }

    /// A sphere, or with `upto` < π only its cap down to that angle from the top.
    pub(crate) fn dome(radius: f32, segments: u32, rings: u32, upto: f32, hex: u32) -> Self {
        let profile: Vec<(f32, f32)> = (0..=rings)
            .rev()
            .map(|k| {
                let a = k as f32 / rings as f32 * upto;
                (radius * a.sin(), radius * a.cos())
            })
            .collect();
        Self::lathe(&[&profile], segments, hex)
    }

    pub(crate) fn sphere(radius: f32, segments: u32, rings: u32, hex: u32) -> Self {
        Self::dome(radius, segments, rings, std::f32::consts::PI, hex)
    }

    /// Two triangles over this quad, wound to face `outward`.
    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32, outward: Vec3) {
        let p = |i: u32| Vec3::from(self.positions[i as usize]);
        let face = (p(b) - p(a)).cross(p(c) - p(a)) + (p(c) - p(a)).cross(p(d) - p(a));
        if face.dot(outward) >= 0.0 {
            self.indices.extend([a, b, c, a, c, d]);
        } else {
            self.indices.extend([a, c, b, a, d, c]);
        }
    }

    pub(crate) fn with(mut self, other: Geo) -> Self {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.uvs.extend(other.uvs);
        self.colours.extend(other.colours);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + base));
        self
    }

    pub(crate) fn moved(mut self, by: Vec3) -> Self {
        for p in &mut self.positions {
            *p = (Vec3::from(*p) + by).to_array();
        }
        self
    }

    pub(crate) fn scaled(mut self, by: Vec3) -> Self {
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            *p = (Vec3::from(*p) * by).to_array();
            *n = (Vec3::from(*n) / by).normalize_or_zero().to_array();
        }
        self
    }

    pub(crate) fn turned(mut self, by: Quat) -> Self {
        for (p, n) in self.positions.iter_mut().zip(&mut self.normals) {
            *p = (by * Vec3::from(*p)).to_array();
            *n = (by * Vec3::from(*n)).to_array();
        }
        self
    }

    /// An ellipsoid of these half-sizes, pitched about x, centred at `at` (the browser's
    /// icosahedron `detail` 0, 1 or 2 as a coarser or finer sphere).
    pub(crate) fn ellipsoid(size: Vec3, hex: u32, at: Vec3, pitch: f32, detail: u32) -> Self {
        let (segments, rings) = match detail {
            0 => (6, 4),
            1 => (10, 6),
            _ => (14, 9),
        };
        Self::sphere(1.0, segments, rings, hex)
            .scaled(size)
            .turned(Quat::from_rotation_x(pitch))
            .moved(at)
    }

    /// A five-sided tapering limb from `from` (radius `foot`) to `to` (radius `tip`).
    pub(crate) fn taper(from: Vec3, to: Vec3, foot: f32, tip: f32, hex: u32) -> Self {
        let axis = to - from;
        Self::cylinder(tip, foot, axis.length(), 5, hex)
            .turned(Quat::from_rotation_arc(Vec3::Y, axis.normalize_or(Vec3::Y)))
            .moved(from.lerp(to, 0.5))
    }

    /// Recolours the vertices between `base` and `mark` by `amount(position)`, with faint
    /// flecks (the browser's animal `coat`).
    pub(crate) fn coat(mut self, base: u32, mark: u32, amount: impl Fn(Vec3) -> f32) -> Self {
        let (light, dark) = (Vec4::from(linear(base)), Vec4::from(linear(mark)));
        for (p, c) in self.positions.iter().zip(&mut self.colours) {
            let p = Vec3::from(*p);
            let flecks =
                0.94 + 0.06 * (39.0 * p.x + 57.0 * p.y).cos() * (38.0 * p.z - 17.0 * p.y).sin();
            let mixed = light.lerp(dark, amount(p).clamp(0.0, 1.0)) * flecks;
            *c = [mixed.x, mixed.y, mixed.z, 1.0];
        }
        self
    }

    /// Darkens (or lightens) the vertex colours by `f(position)`, as the browser's shadeVertices.
    pub(crate) fn shaded(mut self, f: impl Fn(Vec3) -> f32) -> Self {
        for (p, c) in self.positions.iter().zip(&mut self.colours) {
            let k = f(Vec3::from(*p));
            c[0] *= k;
            c[1] *= k;
            c[2] *= k;
        }
        self
    }

    /// Flat faces: every triangle gets its own corners and one normal.
    pub(crate) fn faceted(self) -> Self {
        let mut g = Geo::default();
        for corners in self.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(self.positions[corners[k] as usize]));
            let normal = (b - a).cross(c - a).normalize_or(Vec3::Y).to_array();
            for &corner in corners {
                g.indices.push(g.positions.len() as u32);
                g.positions.push(self.positions[corner as usize]);
                g.normals.push(normal);
                g.uvs.push(self.uvs[corner as usize]);
                g.colours.push(self.colours[corner as usize]);
            }
        }
        g
    }

    /// Loose triangles in one colour, three corners each.
    pub(crate) fn triangles(corners: &[[Vec3; 3]], hex: u32) -> Self {
        let mut g = Geo::default();
        for triangle in corners {
            let [a, b, c] = *triangle;
            let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
            for corner in triangle {
                g.indices.push(g.positions.len() as u32);
                g.positions.push(corner.to_array());
                g.normals.push(normal.to_array());
                g.uvs.push([corner.x, -corner.y]);
                g.colours.push(linear(hex));
            }
        }
        g
    }

    /// A shape of these corners and triangles.
    pub(crate) fn from_parts(
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        uvs: Vec<[f32; 2]>,
        colours: Vec<[f32; 4]>,
        indices: Vec<u32>,
    ) -> Self {
        Self { positions, normals, uvs, colours, indices }
    }

    /// The same in this colour, as light or dark as it was.
    pub(crate) fn tinted(mut self, hex: u32) -> Self {
        let tint = linear(hex);
        for colour in &mut self.colours {
            *colour = std::array::from_fn(|k| colour[k] * tint[k]);
        }
        self
    }

    /// The same, its texture repeating this many times a metre.
    pub(crate) fn textured(mut self, repeat: f32) -> Self {
        for uv in &mut self.uvs {
            *uv = uv.map(|k| k * repeat);
        }
        self
    }

    /// Texture coordinates in metres.
    pub(crate) fn uvs(&self) -> &[[f32; 2]] {
        &self.uvs
    }

    /// The raw vertices, normals and triangles (for meshes rebuilt every frame from many
    /// copies of one part, as travellers.rs does).
    pub(crate) fn raw(&self) -> (&[[f32; 3]], &[[f32; 3]], &[[f32; 4]], &[u32]) {
        (&self.positions, &self.normals, &self.colours, &self.indices)
    }

    /// The mesh for something that is put together while the game runs: its directions for the normal map are worked
    /// out the quick way.
    pub(crate) fn quick_mesh(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_indices(Indices::U32(self.indices));
        crate::mesh_memory::add_tangents(&mut mesh);
        mesh
    }

    /// The mesh, with tangents for the normal maps.
    pub(crate) fn mesh(self) -> Mesh {
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
        .with_inserted_indices(Indices::U32(self.indices));
        match mesh.clone().with_generated_tangents() {
            Ok(mesh) => mesh,
            Err(error) => {
                warn!("Could not work out a figure part's tangents: {error}");
                mesh
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn bounds(&self) -> (Vec3, Vec3) {
        self.positions.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))),
        )
    }
}

fn cloth_folds(p: Vec3) -> f32 {
    let around = p.x.atan2(p.z);
    0.92 + 0.07 * (around * 5.0 + p.y * 3.0).cos() + 0.03 * (p.y * 15.0 + around).sin()
}

fn torso() -> Geo {
    Geo::cylinder(0.205, 0.255, 0.62, 8, 0xffffff)
        .scaled(Vec3::new(1.0, 1.0, 0.75))
        .moved(Vec3::Y * 0.31)
        .shaded(cloth_folds)
        .with(
            Geo::cylinder(0.249, 0.254, 0.062, 8, 0x868078)
                .scaled(Vec3::new(1.0, 1.0, 0.78))
                .moved(Vec3::Y * 0.12),
        )
        .with(
            Geo::cylinder(0.148, 0.165, 0.048, 8, 0xe4d9c7)
                .scaled(Vec3::new(1.0, 1.0, 0.94))
                .moved(Vec3::Y * 0.599),
        )
        .with(Geo::boxed(
            Vec3::new(0.088, 0.074, 0.027),
            0xba9b69,
            Vec3::new(0.0, 0.12, 0.194),
        ))
        .with(Geo::boxed(
            Vec3::new(0.04, 0.12, 0.018),
            0xada395,
            Vec3::new(0.0, 0.53, 0.145),
        ))
        .scaled(Vec3::new(TORSO_ROUND, 1.0, TORSO_ROUND))
}

fn head() -> Geo {
    // Shared neutral head dimensions, in metres above the neck socket at y = 1.42.
    let mut face = Geo::lathe(
        &[&[
            (0.008, 0.102),
            (0.044, 0.113),
            (0.068, 0.132),
            (0.083, 0.158),
            (0.094, 0.185),
            (0.096, 0.223),
            (0.097, 0.252),
            (0.089, 0.278),
            (0.068, 0.299),
            (0.035, 0.315),
            (0.001, 0.320),
        ]],
        22,
        0xffffff,
    )
    .scaled(Vec3::new(1.0, 1.0, 0.98))
    .shaded(|p| {
        if p.z < -0.035 && p.y > 0.208 {
            0.43
        } else {
            0.91 + 0.08 * (p.y * 3.2).min(1.0)
        }
    })
    .with(Geo::ellipsoid(
        Vec3::new(0.055, 0.082, 0.056),
        0xf2e5df,
        Vec3::new(0.0, 0.055, 0.0),
        0.0,
        1,
    ))
    .with(Geo::ellipsoid(
        Vec3::new(0.017, 0.026, 0.025),
        0xf2e5df,
        Vec3::new(0.0, 0.184, 0.092),
        0.22,
        2,
    ))
    .with(Geo::ellipsoid(
        Vec3::new(0.028, 0.003, 0.0045),
        0x997772,
        Vec3::new(0.0, 0.146, 0.079),
        0.0,
        1,
    ));
    for side in [-1.0, 1.0] {
        face = face
            .with(Geo::ellipsoid(
                Vec3::new(0.016, 0.006, 0.010),
                0xdbcec1,
                Vec3::new(side * 0.039, 0.205, 0.086),
                0.0,
                1,
            ))
            .with(Geo::ellipsoid(
                Vec3::new(0.0058, 0.0056, 0.0038),
                0x504139,
                Vec3::new(side * 0.039, 0.205, 0.096),
                0.0,
                1,
            ))
            .with(Geo::ellipsoid(
                Vec3::new(0.017, 0.030, 0.019),
                0xe7d2c3,
                Vec3::new(side * 0.094, 0.166, -0.003),
                0.0,
                1,
            ));
    }
    face
}

fn dress() -> Geo {
    Geo::cylinder(0.22, 0.37, 0.65, 10, 0xe2dbd0)
        .scaled(Vec3::new(1.0, 1.0, 0.8))
        .moved(Vec3::Y * 0.453)
        .shaded(|p| if p.y < 0.15 { 0.54 } else { cloth_folds(p) })
}

/// A horse (origin on the ground under its middle, facing +z), as crowd.ts horseGeo.
fn horse() -> Geo {
    let mut g = Geo::sphere(0.5, 12, 8, 0xffffff)
        .scaled(Vec3::new(0.59, 0.61, 1.48))
        .moved(Vec3::Y * 0.94)
        .shaded(|p| 0.65 + 0.3 * ((p.y - 0.61) * 1.6).clamp(0.0, 1.0) + 0.05 * (p.z * 20.0).cos())
        .with(
            Geo::cylinder(0.13, 0.22, 0.65, 7, 0xf5e8d6)
                .turned(Quat::from_rotation_x(0.47))
                .moved(Vec3::new(0.0, 1.19, 0.56)),
        )
        .with(
            Geo::sphere(0.21, 8, 6, 0xffffff)
                .scaled(Vec3::new(0.61, 0.69, 1.24))
                .turned(Quat::from_rotation_x(0.25))
                .moved(Vec3::new(0.0, 1.44, 0.85)),
        )
        .with(Geo::boxed(
            Vec3::new(0.12, 0.55, 0.1),
            0x5e5247,
            Vec3::new(0.0, 0.88, -0.69),
        ))
        .with(Geo::boxed(
            Vec3::new(0.09, 0.38, 0.16),
            0x766759,
            Vec3::new(0.0, 1.39, 0.48),
        ))
        .with(Geo::boxed(
            Vec3::new(0.15, 0.14, 0.11),
            0xb0a094,
            Vec3::new(0.0, 1.38, 1.06),
        ));
    for side in [-1.0, 1.0] {
        g = g
            .with(Geo::cone(0.055, 0.22, 5, 0xdecbbb).moved(Vec3::new(side * 0.08, 1.65, 0.67)))
            .with(Geo::boxed(
                Vec3::new(0.028, 0.035, 0.05),
                0x372c24,
                Vec3::new(side * 0.109, 1.49, 0.87),
            ));
    }
    g
}

/// A fabric shell down the back and temples. The cut edges leave a broad opening
/// around the eyes, cheekbones and jaw, even when the head turns.
fn hood_sides(hem: f32, colour: u32) -> Geo {
    let sections = [(0.117, hem), (0.118, 0.155), (0.116, 0.207), (0.112, 0.256)];
    let mut out = Geo::default();
    let tint = linear(colour);
    let segments = 20;
    for (row, (r, y)) in sections.into_iter().enumerate() {
        let opening = [1.32, 1.11, 0.94, 0.70][row];
        for i in 0..=segments {
            let u = i as f32 / segments as f32;
            let turn = opening + (std::f32::consts::TAU - 2.0 * opening) * u;
            let (sin, cos) = turn.sin_cos();
            let fold = 1.0 + 0.035 * (turn * 6.0).sin();
            out.positions
                .push([r * sin * fold, y, 1.06 * r * cos - 0.013]);
            out.normals.push([sin, 0.0, cos]);
            out.uvs.push([u * 0.62, -y]);
            out.colours.push(tint);
        }
    }
    let stride = segments + 1;
    for row in 0..3 {
        for i in 0..segments {
            let a = row * stride + i;
            let b = a + stride;
            let normal = Vec3::from(out.normals[a as usize]);
            out.quad(a, a + 1, b + 1, b, normal);
        }
    }
    out
}

fn hats() -> Vec<Geo> {
    // The cranium is roughly 0.19 m wide and 0.21 m deep. Open crowns sit at the
    // brow or above it, with their rear edge offset towards the back of the head.
    let oval = |g: Geo| {
        g.scaled(Vec3::new(1.0, 1.0, 1.10))
            .moved(Vec3::NEG_Z * 0.011)
    };
    let shell = |profile: &[(f32, f32)], colour| oval(Geo::lathe(&[profile], 28, colour));
    let brim = |inner: f32, outer: f32, seat: f32, drop: f32, colour| {
        oval(Geo::lathe(
            &[&[
                (inner, seat - 0.005),
                (outer - 0.006, seat - drop - 0.004),
                (outer, seat - drop),
                (outer - 0.006, seat - drop + 0.004),
                (inner, seat + 0.003),
            ]],
            28,
            colour,
        ))
    };
    let rounded = |colour| {
        shell(
            &[
                (0.110, 0.242),
                (0.111, 0.266),
                (0.103, 0.293),
                (0.081, 0.322),
                (0.045, 0.341),
                (0.000, 0.349),
            ],
            colour,
        )
    };
    let brass = 0xa48960;
    let rivets = |count: u32, radius: f32, y: f32, colour| {
        (0..count).fold(Geo::default(), |mesh, k| {
            let a = std::f32::consts::TAU * k as f32 / count as f32;
            mesh.with(Geo::sphere(0.005, 8, 4, colour).moved(Vec3::new(
                radius * a.sin(),
                y,
                1.10 * radius * a.cos() - 0.011,
            )))
        })
    };
    vec![
        // Woven sun hat with an upturned edge and a separate ribbon.
        shell(
            &[
                (0.109, 0.265),
                (0.112, 0.285),
                (0.100, 0.322),
                (0.077, 0.342),
                (0.0, 0.345),
            ],
            0xc3a372,
        )
        .with(brim(0.106, 0.205, 0.268, 0.018, 0xc9ae7a))
        .with(shell(
            &[
                (0.111, 0.272),
                (0.114, 0.273),
                (0.114, 0.285),
                (0.111, 0.286),
            ],
            0x776048,
        )),
        // Wool hood, with a folded crown and open front.
        hood_sides(0.059, 0x57644e).with(shell(
            &[
                (0.111, 0.252),
                (0.115, 0.277),
                (0.096, 0.315),
                (0.062, 0.345),
                (0.016, 0.369),
            ],
            0x627058,
        )),
        // Rolled cap with a sweeping feather.
        rounded(0x824e42)
            .with(brim(0.107, 0.124, 0.249, 0.004, 0x594139))
            .with(Geo::ellipsoid(
                Vec3::new(0.011, 0.063, 0.008),
                0xd7cbb0,
                Vec3::new(0.091, 0.339, -0.034),
                -0.48,
                2,
            )),
        // Open nasal helmet. The slim nasal protects the bridge and leaves both eyes unobstructed.
        shell(
            &[
                (0.110, 0.242),
                (0.115, 0.255),
                (0.111, 0.283),
                (0.091, 0.318),
                (0.047, 0.349),
                (0.0, 0.373),
            ],
            0x90959a,
        )
        .with(brim(0.107, 0.117, 0.244, 0.003, 0x6f7478))
        .with(Geo::ellipsoid(
            Vec3::new(0.010, 0.040, 0.008),
            0x90959a,
            Vec3::new(0.0, 0.223, 0.124),
            0.13,
            2,
        ))
        .with(rivets(8, 0.117, 0.247, brass)),
        // Infantry kettle hat with a pressed, rolled brim.
        rounded(0x969da4)
            .with(brim(0.105, 0.171, 0.265, 0.018, 0x818891))
            .with(rivets(8, 0.111, 0.270, 0xa9aeb3)),
        // A rounded bascinet with the visor raised above the face.
        shell(
            &[
                (0.111, 0.244),
                (0.119, 0.263),
                (0.113, 0.293),
                (0.090, 0.326),
                (0.050, 0.351),
                (0.0, 0.364),
            ],
            0x8e979e,
        )
        .with(hood_sides(0.075, 0x6b7276))
        .with(Geo::ellipsoid(
            Vec3::new(0.088, 0.038, 0.025),
            0xa6aeb5,
            Vec3::new(0.0, 0.301, 0.097),
            -0.46,
            2,
        ))
        .with(rivets(9, 0.120, 0.261, brass)),
        // Close linen coif, with a shaped crown and a wide face opening.
        hood_sides(0.096, 0xbeaf96).with(rounded(0xd0c3aa)),
        // Close-fitting wool skullcap.
        rounded(0x515254).with(brim(0.108, 0.114, 0.248, 0.002, 0x3e4144)),
    ]
}

/// A tilting lance up to so far before the hand.
fn lance(reach: f32) -> Geo {
    let stripe = 0.31;
    let thick = |y: f32| 0.046 - 0.006 * y;
    let mut all = Geo::taper(Vec3::Y * -0.75, Vec3::Y * -0.08, 0.036, 0.040, WOOD).with(Geo::cylinder(0.035, 0.15, 0.17, 10, IRON).moved(Vec3::Y * 0.17));
    for k in 0..(reach / stripe).ceil() as usize {
        let (from, to) = (k as f32 * stripe - 0.08, ((k + 1) as f32 * stripe).min(reach + 0.02) - 0.08);
        all = all.with(Geo::taper(Vec3::Y * from, Vec3::Y * to, thick(from), thick(to), if k % 2 == 0 { 0xb23a2e } else { 0xe6dcc4 }));
    }
    all
}

fn tools() -> Vec<Geo> {
    let shaft = |r: f32, h: f32, y: f32| Geo::cylinder(r, r, h, 6, WOOD).moved(Vec3::Y * y);
    let b = |w, h, d, hex, x, y, z| Geo::boxed(Vec3::new(w, h, d), hex, Vec3::new(x, y, z));
    let point = |r, h, x, y| Geo::cone(r, h, 4, IRON).moved(Vec3::new(x, y, 0.0));
    // the edge of a blade goes before
    let ahead = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    // a bent stave in the hand and its string behind it
    let bow = (0..7).fold(b(0.01, 0.9, 0.01, 0xd8d0b8, 0.0, 0.0, -0.2), |g, k| {
        let a = (k as f32 / 6.0 - 0.5) * std::f32::consts::PI * 0.9;
        g.with(
            b(0.04, 0.2, 0.04, WOOD, 0.0, 0.0, 0.0)
                .turned(Quat::from_rotation_x(-a))
                .moved(Vec3::new(0.0, a.sin() * 0.46, (a.cos() - 1.0) * 0.2)),
        )
    });
    vec![
        // 1 axe
        shaft(0.03, 0.9, 0.3)
            .with(b(0.26, 0.2, 0.035, IRON, 0.13, 0.66, 0.0))
            .with(b(0.06, 0.06, 0.05, IRON, 0.01, 0.6, 0.0))
            .turned(ahead),
        // 2 pickaxe
        shaft(0.03, 0.95, 0.3)
            .with(b(0.55, 0.06, 0.06, IRON, 0.0, 0.76, 0.0))
            .with(point(0.03, 0.12, 0.3, 0.76))
            .with(point(0.03, 0.12, -0.3, 0.76))
            .turned(ahead),
        // 3 hammer
        shaft(0.03, 0.55, 0.18)
            .with(b(0.2, 0.13, 0.13, DARK, 0.0, 0.5, 0.0))
            .turned(ahead),
        // 4 pitchfork
        shaft(0.025, 1.5, 0.5)
            .with(b(0.28, 0.04, 0.04, IRON, 0.0, 1.25, 0.0))
            .with(b(0.03, 0.22, 0.03, IRON, -0.12, 1.36, 0.0))
            .with(b(0.03, 0.22, 0.03, IRON, 0.0, 1.36, 0.0))
            .with(b(0.03, 0.22, 0.03, IRON, 0.12, 1.36, 0.0)),
        // 5 spear
        shaft(0.025, 1.9, 0.7).with(Geo::cone(0.05, 0.28, 5, IRON).moved(Vec3::Y * 1.78)),
        // 6 bow
        bow,
        // 7 sword
        b(0.073, 0.71, 0.025, 0xd6dae0, 0.0, 0.48, 0.0)
            .with(Geo::cone(0.043, 0.17, 4, 0xd6dae0).moved(Vec3::Y * 0.91))
            .with(b(0.26, 0.04, 0.055, 0xb49a59, 0.0, 0.1, 0.0))
            .with(Geo::cylinder(0.026, 0.026, 0.18, 6, LEATHER))
            .with(Geo::cylinder(0.042, 0.038, 0.05, 8, IRON).moved(Vec3::Y * -0.12))
            .turned(ahead),
        // 8 staff
        shaft(0.025, 1.7, 0.5).with(Geo::sphere(0.07, 6, 5, 0xc8b070).moved(Vec3::Y * 1.38)),
        // 9 torch
        shaft(0.025, 1.0, 0.3).with(Geo::sphere(0.09, 6, 5, 0xff9a2a).moved(Vec3::Y * 0.85)),
        // 10 water bucket
        Geo::cylinder(0.15, 0.11, 0.26, 10, 0x6a4a2e)
            .moved(Vec3::new(0.0, -0.16, 0.12))
            .with(Geo::cylinder(0.155, 0.155, 0.03, 10, IRON).moved(Vec3::new(0.0, -0.05, 0.12)))
            .with(b(0.3, 0.025, 0.025, IRON, 0.0, 0.0, 0.12)),
        // 11 club
        Geo::cylinder(0.05, 0.05, 0.5, 7, WOOD)
            .moved(Vec3::Y * 0.1)
            .with(Geo::cylinder(0.2, 0.07, 0.62, 8, 0x5a3b22).moved(Vec3::Y * 0.62)),
        // 12 hoe
        Geo::cylinder(0.03, 0.025, 1.45, 6, WOOD)
            .moved(Vec3::Y * 0.5)
            .with(b(0.26, 0.065, 0.24, IRON, 0.0, 1.2, 0.105))
            .with(b(0.07, 0.12, 0.08, DARK, 0.0, 1.17, 0.0)),
        // 13 crossbow: the stock along the arm, a steel prod across its head, string and bolt
        b(0.07, 0.82, 0.08, WOOD, 0.0, 0.24, 0.0)
            .with(b(0.09, 0.2, 0.11, LEATHER, 0.0, -0.1, 0.0))
            .with(b(0.6, 0.035, 0.035, IRON, 0.0, 0.45, 0.02))
            .with(b(0.6, 0.012, 0.012, 0xd8d0b8, 0.0, 0.42, 0.0))
            .with(b(0.025, 0.5, 0.025, 0x6a4a2e, 0.0, 0.5, 0.05))
            .with(b(0.16, 0.035, 0.035, IRON, 0.0, 0.7, 0.0)),
        // 14 linen sack, between the hands
        Geo::sphere(0.20, 10, 7, 0xb9a376)
            .scaled(Vec3::new(0.88, 1.25, 0.72))
            .moved(Vec3::new(0.16, -0.04, 0.05))
            .with(b(0.07, 0.08, 0.07, LEATHER, 0.16, 0.2, 0.05)),
        // 15 split wood
        Geo::cylinder(0.12, 0.095, 0.71, 7, WOOD)
            .turned(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))
            .moved(Vec3::new(0.16, 0.07, 0.04)),
        // 16 wicker basket
        Geo::cylinder(0.17, 0.13, 0.20, 10, 0xa07846)
            .moved(Vec3::new(0.16, -0.10, 0.02))
            .with(b(0.34, 0.026, 0.027, WOOD, 0.16, 0.105, 0.02))
            .with(b(0.026, 0.11, 0.027, WOOD, 0.31, 0.054, 0.02))
            .with(b(0.026, 0.11, 0.027, WOOD, 0.01, 0.054, 0.02)),
        // 17 lance: striped, with a guard before the hand and a blunt crown for a tip
        lance(3.1).with(Geo::cylinder(0.05, 0.03, 0.09, 8, IRON).moved(Vec3::Y * 3.14)),
        // 18 what is left of it
        lance(0.95).with(Geo::cone(0.05, 0.30, 5, 0xd2b283).moved(Vec3::new(0.012, 1.06, 0.0))).with(Geo::cone(0.03, 0.42, 4, 0xc49f6c).moved(Vec3::new(-0.02, 1.10, 0.01))),
    ]
}

fn shields() -> Vec<Geo> {
    vec![
        // 0 round, with an iron boss
        Geo::cylinder(0.32, 0.32, 0.05, 14, 0xffffff)
            .turned(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))
            .with(Geo::sphere(0.07, 6, 5, IRON).moved(Vec3::Z * 0.05)),
        // 1 kite: a tall board tapering to a point
        Geo::boxed(Vec3::new(0.52, 0.35, 0.05), 0xffffff, Vec3::Y * 0.125).with(
            Geo::cone(0.3, 0.45, 4, 0xffffff)
                .turned(Quat::from_rotation_x(std::f32::consts::PI))
                .scaled(Vec3::new(1.0, 1.0, 0.12))
                .moved(Vec3::Y * -0.2),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_plainer_further_off_and_do_not_flicker_between_two_looks() {
        let at = |quality, distance| detail(quality, distance, None);
        assert_eq!(at(Quality::Medium, 10.0), (0, false));
        assert_eq!(at(Quality::Medium, 30.0), (1, false));
        assert_eq!(at(Quality::Medium, 50.0), (2, false), "with their hats and tools");
        assert_eq!(at(Quality::Medium, 90.0), (2, true));
        assert_eq!(at(Quality::High, 50.0), (1, false));
        for quality in [Quality::Medium, Quality::High] {
            for tenth in 0..1200 {
                // (somebody who sways to and fro there changes once at most)
                let at = |last, step: f32| detail(quality, tenth as f32 / 10.0 + step, Some(last));
                let first = at(at(detail(quality, tenth as f32 / 10.0, None), 0.5), -0.5);
                assert_eq!(at(first, 0.5), first, "{tenth}");
            }
        }
    }

    #[test]
    fn a_standing_person_stands_on_the_ground_and_reaches_head_height() {
        let d = Draw {
            scale: 1.0,
            ..default()
        };
        let rig = rig(&d);
        // the sole of a foot: through the hip, thigh, shin and the shoe's bottom
        let foot = rig.root.to_matrix()
            * rig.pelvis.to_matrix()
            * rig.thigh[0].to_matrix()
            * rig.shin[0].to_matrix();
        let sole = foot.transform_point3(Vec3::new(0.0, -0.405, 0.05));
        assert!(sole.y.abs() < 0.06, "the feet stand on the ground: {sole}");
        let crown = (rig.root.to_matrix() * rig.torso.to_matrix() * rig.head.to_matrix())
            .transform_point3(Vec3::Y * head().bounds().1.y);
        assert!((1.70..1.80).contains(&crown.y), "a head's height: {crown}");
    }

    #[test]
    fn a_rider_sits_on_a_horse_standing_on_the_ground() {
        let mut d = Draw {
            scale: 1.0,
            ..default()
        };
        d.look.mounted = true;
        let rig = rig(&d);
        let horse = rig.root.to_matrix() * rig.horse.to_matrix();
        let hoof = (horse * rig.horse_legs[0].to_matrix()).transform_point3(Vec3::Y * -HORSE_HIP);
        assert!(hoof.y.abs() < 0.08, "hooves on the ground: {hoof}");
        let back = horse.transform_point3(Vec3::Y * horse_geo_top());
        let body = rig.root.to_matrix() * rig.pelvis.to_matrix();
        let seat = body.transform_point3(Vec3::ZERO);
        assert!((0.0..0.35).contains(&(seat.y - back.y)), "sits on its back: {seat} {back}");
        for (side, foot) in rider_feet(&d).into_iter().enumerate() {
            let knee = (body * rig.thigh[side].to_matrix()).transform_point3(Vec3::Y * -0.4);
            assert!(knee.x.abs() > 0.28 && foot.x.abs() > 0.34, "a leg on either side: {knee} {foot}");
            assert!((0.7..1.1).contains(&foot.y), "{foot}");
        }
        // the rider goes up and down with the horse
        let sits = |phase: f32| {
            let rig = super::rig(&Draw { pose: Pose::Walk, phase, speed: 8.0, ..d });
            (rig.root * rig.pelvis).translation.y - (rig.root * rig.horse).translation.y
        };
        assert!((sits(0.0) - sits(1.5)).abs() < 0.001);
    }

    fn horse_geo_top() -> f32 {
        // the top of the body (not the head)
        0.94 + 0.5 * 0.61
    }

    #[test]
    fn walkers_swing_their_legs_in_turn() {
        let at = |phase: f32| {
            rig(&Draw {
                pose: Pose::Walk,
                phase,
                speed: 1.4,
                scale: 1.0,
                ..default()
            })
        };
        let (a, b) = (
            at(std::f32::consts::FRAC_PI_2),
            at(-std::f32::consts::FRAC_PI_2),
        );
        let forward = |rig: &Rig, side: usize| (rig.thigh[side].rotation * Vec3::NEG_Y).z;
        assert!(forward(&a, 0) > 0.1 && forward(&a, 1) < -0.1);
        assert!(forward(&b, 0) < -0.1 && forward(&b, 1) > 0.1);
    }

    /// Somebody with a tool, and the way it points and where the hands are (from the back).
    fn with_tool(tool: u8, pose: Pose, phase: f32, swing: Option<f32>) -> (Vec3, [Vec3; 2]) {
        let mut d = Draw { pose, phase, swing, scale: 1.0, ..default() };
        d.look.tool = tool;
        let rig = rig(&d);
        let arm = |side: usize| (rig.arm[side].rotation, rig.fore[side].rotation);
        let torso = rig.torso.rotation;
        let points = torso * arm(1).0 * arm(1).1 * rig.tool.rotation * Vec3::Y;
        (points, [0, 1].map(|side| torso * grip(side, arm(side))))
    }

    #[test]
    fn a_dyed_photo_keeps_nothing_of_its_own_colour() {
        // yellow wool without any blue, and dark leather
        for [light, dark] in [[[212, 112, 3, 255], [190, 88, 0, 255]], [[92, 52, 24, 255], [70, 38, 12, 255]]] {
            let data: Vec<u8> = (0..64 * 64).flat_map(|i| if i % 3 == 0 { light } else { dark }).collect();
            let size = Extent3d { width: 64, height: 64, depth_or_array_layers: 1 };
            let format = TextureFormat::Rgba8UnormSrgb;
            let mut image =
                Image::new(size, TextureDimension::D2, data, format, RenderAssetUsages::MAIN_WORLD);
            undye(&mut image, MEAN);
            let mean = crate::pbr_textures::mean_linear(&image).unwrap();
            assert!((mean - MEAN).abs().max_element() < 0.02, "{mean}");
            let data = image.data.unwrap();
            assert!(data.chunks_exact(4).all(|texel| texel[0] == texel[1] && texel[1] == texel[2]));
            assert_ne!(data[0], data[4], "the pattern stays");
        }
    }

    #[test]
    fn a_hand_reaches_what_it_grasps() {
        for side in [0, 1] {
            for at in [[0.0, 0.0, 0.35], [0.1, 0.5, 0.3], [-0.05, 0.1, 0.35], [0.0, 0.7, 0.1]] {
                let at = Vec3::from(at);
                let hand = grip(side, grasp(side, at));
                assert!(hand.distance(at) < 0.01, "side {side}: {hand} instead of {at}");
            }
        }
        // and stretches out towards what is too far away
        let far = Vec3::new(0.2, 0.4, 3.0);
        assert!(grip(0, grasp(0, far)).z > 0.45);
    }

    #[test]
    fn tools_point_where_they_are_used() {
        for step in 0..24 {
            let phase = step as f32 / 24.0 * std::f32::consts::TAU / 6.0;
            let sw = (phase * 6.0).sin();
            for tool in [tool::AXE, tool::PICK, tool::HAMMER] {
                let (points, hands) = with_tool(tool, Pose::Work, phase, None);
                assert!(sw < 0.95 || (points.y > 0.4 && hands[1].y > 0.45), "{tool} is lifted: {points} {hands:?}");
                assert!(sw > -0.95 || (points.z > 0.8 && points.y < 0.35), "{tool} comes down in front: {points}");
            }
            let (points, _) = with_tool(tool::FORK, Pose::Work, phase, None);
            assert!(points.z > 0.7, "a fork goes before: {points}");
            let (points, hands) = with_tool(tool::HOE, Pose::Work, phase, None);
            let blade = hands[1].y + 1.034 + points.y * 1.2;
            assert!(points.z > 0.3 && (-0.15..0.45).contains(&blade), "a hoe is at the ground: {blade} {points}");
            // the other hand is on the shaft
            for (tool, pose) in [
                (tool::AXE, Pose::Work),
                (tool::PICK, Pose::Work),
                (tool::HOE, Pose::Work),
                (tool::FORK, Pose::Work),
                (tool::SPEAR, Pose::Fight),
                (tool::CROSSBOW, Pose::Fight),
            ] {
                let (points, [left, right]) = with_tool(tool, pose, phase, Some(step as f32 / 24.0));
                let along = (left - right).dot(points);
                let off = left.distance(right + points * along);
                assert!(off < 0.06, "{tool} at {step}: the left hand is {off} m beside it, {along} m along");
            }
        }
        for tool in [tool::SPEAR, tool::FORK, tool::HOE, tool::STAFF, tool::SWORD] {
            for pose in [Pose::Idle, Pose::Walk] {
                assert!(with_tool(tool, pose, 0.7, None).0.y > 0.9, "{tool} is carried upright");
            }
        }
        // an axe hangs from the hand, without touching the ground
        let (points, hands) = with_tool(tool::AXE, Pose::Idle, 0.0, None);
        assert!(points.y < -0.5 && hands[1].y + 1.034 + points.y * 0.76 > 0.1);
        assert!(with_tool(tool::CROSSBOW, Pose::Fight, 0.0, None).0.z > 0.95);
        let (points, [left, right]) = with_tool(tool::BOW, Pose::Fight, 0.0, None);
        assert!(points.y > 0.98 && right.z > left.z + 0.2, "a bow is drawn: {points} {left} {right}");
        for tool in [tool::SACK, tool::LOG, tool::BASKET, tool::BUCKET] {
            assert!(with_tool(tool, Pose::Walk, 0.7, None).0.y > 0.99, "{tool} stays level");
        }
    }

    #[test]
    fn shapes_face_outward_and_take_textures() {
        for g in [
            Geo::boxed(Vec3::ONE, 0xffffff, Vec3::ZERO),
            Geo::cylinder(0.5, 0.5, 1.0, 8, 0xffffff),
            Geo::sphere(0.5, 8, 6, 0xffffff),
        ] {
            assert_eq!(g.uvs.len(), g.positions.len());
            for tri in g.indices.chunks(3) {
                let p = |i: u32| Vec3::from(g.positions[i as usize]);
                let n = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0]));
                let centre = (p(tri[0]) + p(tri[1]) + p(tri[2])) / 3.0;
                if n.length() > 1e-6 && centre.length() > 1e-3 {
                    assert!(n.dot(centre) >= -1e-5, "a face turned inward at {centre}");
                }
            }
        }
        for g in [torso(), head(), dress(), horse()]
            .into_iter()
            .chain(hats())
            .chain(tools())
            .chain(shields())
        {
            let mesh = g.mesh();
            assert!(
                mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some(),
                "every part has tangents for its normal map"
            );
        }
    }

    #[test]
    fn headgear_leaves_both_eye_lines_open() {
        for (kind, hat) in hats().iter().enumerate() {
            for x in [-0.047, -0.035, 0.035, 0.047] {
                let eye = Vec2::new(x, 0.205);
                for indices in hat.indices.chunks_exact(3) {
                    let a = Vec3::from(hat.positions[indices[0] as usize]);
                    let b = Vec3::from(hat.positions[indices[1] as usize]);
                    let c = Vec3::from(hat.positions[indices[2] as usize]);
                    let ab = b.xy() - a.xy();
                    let ac = c.xy() - a.xy();
                    let det = ab.perp_dot(ac);
                    if det.abs() < 1e-8 {
                        continue;
                    }
                    let offset = eye - a.xy();
                    let u = offset.perp_dot(ac) / det;
                    let v = ab.perp_dot(offset) / det;
                    if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                        let depth = a.z + u * (b.z - a.z) + v * (c.z - a.z);
                        assert!(depth < 0.075, "headgear {kind} covers an eye");
                    }
                }
            }
        }
    }

    #[test]
    fn the_weave_is_a_neutral_grey_of_the_given_brightness() {
        let image = weave();
        let mean = crate::pbr_textures::mean_linear(&image).expect("an RGBA8 image");
        assert!((mean.x - MEAN).abs() < 0.05, "{mean}");
        assert!((mean.x - mean.y).abs() < 1e-3 && (mean.y - mean.z).abs() < 1e-3);
    }
}
