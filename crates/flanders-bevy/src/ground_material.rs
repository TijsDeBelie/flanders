use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
    },
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType,
            SpecializedMeshPipelineError, TextureDimension, TextureFormat,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

const TEXTURE_SIZE: usize = 512;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(GroundKey)]
pub struct GroundDetail {
    #[texture(100)]
    #[sampler(101)]
    detail: Handle<Image>,
    #[uniform(102)]
    offset: Vec4,
    #[storage(103, read_only)]
    climate: Handle<ShaderBuffer>,
    /// Arrays of photo ground maps. The shader samples them while `offset.z` is 1.
    #[texture(104, dimension = "2d_array")]
    #[sampler(105)]
    photo_albedo: Handle<Image>,
    #[texture(106, dimension = "2d_array")]
    photo_normal: Handle<Image>,
    #[texture(107, dimension = "2d_array")]
    photo_arm: Handle<Image>,
    #[texture(108)]
    #[sampler(109)]
    shore: Handle<Image>,
    #[uniform(110)]
    shore_grid: Vec4,
    /// Where the villagers have worn the grass (wear.rs), and the corner and scale of that map.
    #[texture(111)]
    #[sampler(112)]
    wear: Handle<Image>,
    #[uniform(113)]
    wear_grid: Vec4,
    /// What the player painted on the ground (paint_map.rs).
    #[texture(114)]
    paint: Handle<Image>,
    #[uniform(115)]
    painted: Painted,
    /// Draws with the painted version of the shader although nothing is painted (paint_map.rs `rehearse`).
    rehearsal: bool,
}

/// The shader comes in two versions: painted ground costs about a millisecond a frame, which a
/// village without a brush stroke need not pay.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct GroundKey {
    painted: bool,
}

impl From<&GroundDetail> for GroundKey {
    fn from(ground: &GroundDetail) -> Self {
        Self {
            painted: ground.rehearsal || ground.painted.grid.w > 0.5,
        }
    }
}

/// Where the paint map lies and the colours of its ground kinds (the first is unused).
#[derive(ShaderType, Reflect, Debug, Clone, PartialEq)]
struct Painted {
    /// The corner, the cells to a unit and the cells a side (0: nothing is painted).
    grid: Vec4,
    colours: [Vec4; 9],
}

impl Default for Painted {
    fn default() -> Self {
        Self {
            grid: Vec4::ZERO,
            colours: std::array::from_fn(|kind| {
                crate::paint_map::colour(kind as u8)
                    .map_or(Vec4::ZERO, |colour| colour.to_linear().to_vec4())
            }),
        }
    }
}

/// The photo ground layers, in the order the shader expects.
pub(crate) const PHOTO_LAYERS: [&str; 7] = [
    "ground-grass",
    "ground-earth",
    "ground-rock",
    "ground-mud",
    "ground-sand",
    "ground-gravel",
    "ground-snow",
];
pub(crate) const GROUND_LAYERS: usize = PHOTO_LAYERS.len();

impl GroundDetail {
    pub(crate) fn set_wear(&mut self, map: Handle<Image>, grid: Vec4) {
        self.wear = map;
        self.wear_grid = grid;
    }

    pub(crate) fn has_paint(&self, map: &Handle<Image>, grid: Vec4) -> bool {
        self.paint == *map && self.painted.grid == grid
    }

    pub(crate) fn rehearse_paint(&mut self) {
        self.rehearsal = true;
    }

    pub(crate) fn set_paint(&mut self, map: Handle<Image>, grid: Vec4) {
        self.paint = map;
        self.painted.grid = grid;
    }

    /// Draws the photo layers, or the painted detail alone when `photos` is `None`.
    pub(crate) fn set_photos(
        &mut self,
        photos: Option<[Handle<Image>; 3]>,
        blank: &BlankLayers,
        triplanar: bool,
    ) {
        let [albedo, normal, arm] = photos.unwrap_or_else(|| blank.0.clone());
        self.photo_albedo = albedo;
        self.photo_normal = normal;
        self.photo_arm = arm;
        self.offset.z = if self.photo_albedo == blank.0[0] {
            0.0
        } else {
            1.0
        };
        self.offset.w = if triplanar { 1.0 } else { 0.0 };
    }
}

/// One-texel stand-ins for the photo arrays while they are off.
#[derive(Resource, Clone)]
pub(crate) struct BlankLayers(pub [Handle<Image>; 3]);

impl FromWorld for BlankLayers {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        Self(
            [
                ([128, 128, 128, 255], TextureFormat::Rgba8UnormSrgb),
                ([128, 128, 255, 255], TextureFormat::Rgba8Unorm),
                ([255, 255, 0, 255], TextureFormat::Rgba8Unorm),
            ]
            .map(|(texel, format)| {
                let mut image = Image::new_fill(
                    Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: PHOTO_LAYERS.len() as u32,
                    },
                    TextureDimension::D2,
                    &texel,
                    format,
                    RenderAssetUsages::RENDER_WORLD,
                );
                image.texture_view_descriptor =
                    Some(bevy::render::render_resource::TextureViewDescriptor {
                        dimension: Some(
                            bevy::render::render_resource::TextureViewDimension::D2Array,
                        ),
                        ..default()
                    });
                images.add(image)
            }),
        )
    }
}

impl MaterialExtension for GroundDetail {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/ground.wesl".into()
    }

    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.painted
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader_defs.push("GROUND_PAINTED".into());
        }
        Ok(())
    }
}

pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundDetail>;

pub struct GroundMaterialPlugin;

impl Plugin for GroundMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ground.wesl");
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default())
            .add_systems(
                Update,
                (
                    update_shore.after(crate::terrain::refresh_foundations),
                    draw_last,
                ),
            )
            .init_resource::<BlankLayers>();
    }
}

/// On Low and Medium the ground is drawn after everything that stands on it, so that it is not worked out where a house
/// covers it. Bevy draws opaque things in no useful order, and what has an alpha mask after them: this mask lets
/// everything through. High and Ultra measure all depths beforehand and need no order.
fn draw_last(
    quality: Res<crate::graphics::Quality>,
    mut materials: ResMut<Assets<GroundMaterial>>,
    mut added: MessageReader<AssetEvent<GroundMaterial>>,
) {
    let new = added
        .read()
        .any(|event| matches!(event, AssetEvent::Added { .. }));
    if !new && !quality.is_changed() {
        return;
    }
    let mode = if quality.enhanced() {
        AlphaMode::Opaque
    } else {
        AlphaMode::Mask(0.0)
    };
    let changed = materials
        .iter()
        .filter(|(_, material)| material.base.alpha_mode != mode)
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    for id in changed {
        if let Some(mut material) = materials.get_mut(id) {
            material.base.alpha_mode = mode;
        }
    }
}

pub fn material(
    images: &mut Assets<Image>,
    origin: Vec2,
    climate: Handle<ShaderBuffer>,
    blank: &BlankLayers,
) -> GroundMaterial {
    let detail = images.add(detail_texture());
    GroundMaterial {
        base: StandardMaterial {
            opaque_render_method: OpaqueRendererMethod::Forward,
            perceptual_roughness: 0.96,
            metallic: 0.0,
            ..default()
        },
        extension: GroundDetail {
            shore: detail.clone(),
            wear: detail.clone(),
            wear_grid: Vec4::ZERO,
            paint: detail.clone(),
            painted: Painted::default(),
            rehearsal: false,
            detail,
            offset: Vec4::new(origin.x, origin.y, 0.0, 0.0),
            climate,
            photo_albedo: blank.0[0].clone(),
            photo_normal: blank.0[1].clone(),
            photo_arm: blank.0[2].clone(),
            shore_grid: Vec4::ZERO,
        },
    }
}

fn update_shore(
    water: Option<Res<crate::terrain::WaterTiles>>,
    scene: Res<crate::scene::WorldScene>,
    mut images: ResMut<Assets<Image>>,
    mut ground_materials: ResMut<Assets<GroundMaterial>>,
    mut water_materials: ResMut<Assets<crate::water::WaterMaterial>>,
    mut field: Local<Option<Handle<Image>>>,
) {
    let Some(water) = water.filter(|water| water.is_changed()) else {
        return;
    };
    let (data, grid) = water.shore_field(scene.ground());
    if let Some(mut image) = field.as_ref().and_then(|handle| images.get_mut(handle)) {
        image.data = Some(data);
        return;
    }
    let mut image = Image::new(
        Extent3d {
            width: grid.w as u32,
            height: grid.w as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    let handle = images.add(image);
    for (_, material) in ground_materials.iter_mut() {
        material.extension.shore = handle.clone();
        material.extension.shore_grid = grid;
    }
    for (_, material) in water_materials.iter_mut() {
        material.extension.set_shore(handle.clone(), grid);
    }
    *field = Some(handle);
}

// The three channels from groundtex.ts and the original terrain material's grain in alpha.
fn detail_texture() -> Image {
    let fine = tileable_noise(
        &[(64, 1.0, false), (128, 0.6, false), (256, 0.35, false)],
        9151,
    );
    let mid = tileable_noise(&[(6, 1.0, false), (12, 0.6, false), (24, 0.3, false)], 4421);
    let crack = tileable_noise(&[(10, 1.0, true), (20, 0.5, true)], 777);
    let mut random = 0x7d36_a48b_u32;
    let data: Vec<u8> = (0..TEXTURE_SIZE * TEXTURE_SIZE)
        .flat_map(|i| {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let grain =
                (190.0 + f32::from((random >> 24) as u8) * (65.0 / 255.0) + (mid[i] - 0.5) * 10.0)
                    .clamp(0.0, 255.0)
                    / 255.0;
            let grain_linear = ((grain + 0.055) / 1.055).powf(2.4);
            [
                (fine[i] * 255.0) as u8,
                (mid[i] * 255.0) as u8,
                (crack[i] * 255.0) as u8,
                (grain_linear * 255.0).round() as u8,
            ]
        })
        .collect();
    let mut image = Image::new(
        Extent3d {
            width: TEXTURE_SIZE as u32,
            height: TEXTURE_SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    let data = image.data.as_mut().expect("new image has pixel data");
    let mut side = TEXTURE_SIZE;
    let mut start = 0;
    while side > 1 {
        let previous_level = start;
        start = data.len();
        for y in 0..side / 2 {
            for x in 0..side / 2 {
                let p = previous_level + 4 * (2 * x + 2 * y * side);
                for c in 0..4 {
                    let sum = u32::from(data[p + c])
                        + u32::from(data[p + c + 4])
                        + u32::from(data[p + c + 4 * side])
                        + u32::from(data[p + c + 4 * side + 4]);
                    data.push(sum.div_ceil(4) as u8);
                }
            }
        }
        side /= 2;
        image.texture_descriptor.mip_level_count += 1;
    }
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn tileable_noise(layers: &[(usize, f64, bool)], seed: u32) -> Vec<f32> {
    let mut result = noise_layers(TEXTURE_SIZE, layers, seed);
    let (lo, hi) = result
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &v| {
            (lo.min(v), hi.max(v))
        });
    for v in &mut result {
        *v = (*v - lo) / (hi - lo).max(f32::EPSILON);
    }
    result
}

pub(crate) fn noise_layers(size: usize, layers: &[(usize, f64, bool)], mut seed: u32) -> Vec<f32> {
    let mut result = vec![0.0; size * size];
    for &(cells, amplitude, ridged) in layers {
        let lattice: Vec<f32> = (0..cells * cells)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (f64::from(seed) / 4_294_967_296.0) as f32
            })
            .collect();
        let coords: Vec<_> = (0..size)
            .map(|i| {
                let at = i as f64 * cells as f64 / size as f64;
                let index = at.floor() as usize;
                let t = at.fract();
                (index, (index + 1) % cells, t * t * (3.0 - 2.0 * t))
            })
            .collect();
        for (y, &(y0, y1, sy)) in coords.iter().enumerate() {
            for (x, &(x0, x1, sx)) in coords.iter().enumerate() {
                let (a, b, c, d) = (
                    f64::from(lattice[y0 * cells + x0]),
                    f64::from(lattice[y0 * cells + x1]),
                    f64::from(lattice[y1 * cells + x0]),
                    f64::from(lattice[y1 * cells + x1]),
                );
                let mut value = a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy;
                if ridged {
                    value = 1.0 - (value * 2.0 - 1.0).abs();
                }
                let index = y * size + x;
                result[index] = (f64::from(result[index]) + value * amplitude) as f32;
            }
        }
    }
    result
}
