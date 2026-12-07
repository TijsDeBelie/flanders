use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};

const TEXTURE_SIZE: usize = 512;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct GroundDetail {
    #[texture(100)]
    #[sampler(101)]
    detail: Handle<Image>,
    #[uniform(102)]
    offset: Vec4,
    #[uniform(103)]
    autumn: f32,
}

impl MaterialExtension for GroundDetail {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/ground.wesl".into()
    }
}

pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundDetail>;

#[derive(Resource)]
pub struct GroundSurface(pub Handle<GroundMaterial>);

impl GroundDetail {
    pub fn weather(&mut self, snow: f32, wetness: f32, autumn: f32) {
        self.offset.z = snow;
        self.offset.w = wetness;
        self.autumn = autumn;
    }
}

pub struct GroundMaterialPlugin;

impl Plugin for GroundMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ground.wesl");
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default());
    }
}

pub fn material(images: &mut Assets<Image>, origin: Vec2) -> GroundMaterial {
    GroundMaterial {
        base: StandardMaterial {
            opaque_render_method: OpaqueRendererMethod::Forward,
            perceptual_roughness: 0.96,
            metallic: 0.0,
            ..default()
        },
        extension: GroundDetail {
            detail: images.add(detail_texture()),
            offset: Vec4::new(origin.x, origin.y, 0.0, 0.0),
            autumn: 0.0,
        },
    }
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

fn tileable_noise(layers: &[(usize, f64, bool)], mut seed: u32) -> Vec<f32> {
    let mut result = vec![0.0; TEXTURE_SIZE * TEXTURE_SIZE];
    for &(cells, amplitude, ridged) in layers {
        let lattice: Vec<f32> = (0..cells * cells)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (f64::from(seed) / 4_294_967_296.0) as f32
            })
            .collect();
        let coords: Vec<_> = (0..TEXTURE_SIZE)
            .map(|i| {
                let at = i as f64 * cells as f64 / TEXTURE_SIZE as f64;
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
                let index = y * TEXTURE_SIZE + x;
                result[index] = (f64::from(result[index]) + value * amplitude) as f32;
            }
        }
    }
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
