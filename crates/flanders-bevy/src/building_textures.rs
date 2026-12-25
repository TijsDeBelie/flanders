use std::collections::BTreeMap;

use bevy::{
    asset::RenderAssetUsages,
    gltf::{Gltf, GltfMaterial},
    image::{ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{TextureDimension, TextureFormat},
    tasks::{AsyncComputeTaskPool, Task},
};

#[derive(Clone, Copy)]
enum Filter {
    Linear,
    Srgb,
    Normal,
}

/// Prepare each shared imported map once, before placing any of the building templates.
pub(crate) fn prepare(
    library: &Gltf,
    materials: &Assets<GltfMaterial>,
    images: &mut Assets<Image>,
) -> usize {
    textures(library, materials)
        .into_iter()
        .filter(|(id, normal)| {
            // Those that were ready before are on the graphics card: touching them would send them all again.
            if images.get(*id).is_none_or(|image| image.asset_usage == RenderAssetUsages::RENDER_WORLD) {
                return false;
            }
            let Some(mut image) = images.get_mut(*id) else {
                return false;
            };
            finish(&mut image, *normal)
        })
        .count()
}

/// The same on other threads, for a library whose images were loaded for the main world only: they are taken out
/// meanwhile, and each has to be put back when its task is done. None gets larger than `most` pixels.
pub(crate) fn prepare_beside(
    library: &Gltf,
    materials: &Assets<GltfMaterial>,
    images: &mut Assets<Image>,
    most: u32,
) -> Vec<Task<(AssetId<Image>, Image)>> {
    let pool = AsyncComputeTaskPool::get();
    textures(library, materials)
        .into_iter()
        .filter_map(|(id, normal)| {
            let mut slot = images.get_mut(id)?;
            let empty = Image { asset_usage: RenderAssetUsages::MAIN_WORLD, ..Image::default() };
            let mut image = std::mem::replace(&mut *slot, empty);
            Some(pool.spawn(async move {
                finish(&mut image, normal);
                shrink(&mut image, most);
                (id, image)
            }))
        })
        .collect()
}

/// Mipmaps for one texture, which is then ready for the graphics card.
fn finish(image: &mut Image, normal: bool) -> bool {
    let filter = if normal {
        Filter::Normal
    } else if image.texture_descriptor.format.is_srgb() {
        Filter::Srgb
    } else {
        Filter::Linear
    };
    // (nobody reads its pixels after this: a copy in ordinary memory as well took hundreds of megabytes)
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    prepare_image(image, filter)
}

/// Every texture of the library's materials, and whether it is a normal map.
fn textures(library: &Gltf, materials: &Assets<GltfMaterial>) -> BTreeMap<AssetId<Image>, bool> {
    let mut textures = BTreeMap::new();
    for handle in &library.materials {
        let Some(material) = materials.get(handle) else {
            continue;
        };
        for texture in [
            &material.base_color_texture,
            &material.metallic_roughness_texture,
            &material.occlusion_texture,
            &material.emissive_texture,
        ]
        .into_iter()
        .flatten()
        {
            textures.entry(texture.id()).or_insert(false);
        }
        if let Some(texture) = &material.normal_map_texture {
            textures.insert(texture.id(), true);
        }
    }
    textures
}

pub(crate) fn prepare_normal_map(image: &mut Image) {
    prepare_image(image, Filter::Normal);
}

/// What a texture holds, for filtering its mipmaps.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Colour,
    Normal,
    Data,
}

/// Builds the mip chain of an RGBA8 texture and drops the levels above `size`
/// pixels, so a 2K photo can be drawn at 1K with the same filtering as its mips.
pub(crate) fn mipmapped_at(image: &mut Image, kind: Kind, size: u32) -> bool {
    let filter = match kind {
        Kind::Colour if image.texture_descriptor.format.is_srgb() => Filter::Srgb,
        Kind::Normal => Filter::Normal,
        _ => Filter::Linear,
    };
    if !prepare_image(image, filter) {
        return false;
    }
    shrink(image, size);
    true
}

/// Drops the levels of a mip chain above `size` pixels.
fn shrink(image: &mut Image, size: u32) {
    let descriptor = &mut image.texture_descriptor;
    let (mut width, mut height) = (descriptor.size.width, descriptor.size.height);
    let mut skip = 0;
    let mut levels = descriptor.mip_level_count;
    while width.max(height) > size && levels > 1 {
        skip += (width * height * 4) as usize;
        width = (width / 2).max(1);
        height = (height / 2).max(1);
        levels -= 1;
    }
    if skip > 0 {
        descriptor.size.width = width;
        descriptor.size.height = height;
        descriptor.mip_level_count = levels;
        if let Some(data) = image.data.as_mut() {
            data.drain(..skip);
        }
    }
}

fn prepare_image(image: &mut Image, filter: Filter) -> bool {
    let descriptor = &image.texture_descriptor;
    if descriptor.dimension != TextureDimension::D2
        || descriptor.size.depth_or_array_layers != 1
        || descriptor.mip_level_count != 1
        || !matches!(
            descriptor.format,
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
        )
    {
        return false;
    }
    let Some(data) = image.data.as_mut() else {
        return false;
    };
    let (mut width, mut height) = (
        descriptor.size.width as usize,
        descriptor.size.height as usize,
    );
    if data.len() != width * height * 4 || width.max(height) <= 1 {
        return false;
    }
    let levels = width.max(height).ilog2() + 1;
    let mut offset = 0;
    for _ in 1..levels {
        let end = offset + width * height * 4;
        let next = downsample(&data[offset..end], width, height, filter);
        data.extend(next);
        offset = end;
        width = (width / 2).max(1);
        height = (height / 2).max(1);
    }
    image.texture_descriptor.mip_level_count = levels;
    if let Some(view) = image.texture_view_descriptor.as_mut() {
        view.mip_level_count = None;
    }
    let sampler = match &mut image.sampler {
        ImageSampler::Descriptor(sampler) => sampler,
        default => {
            *default = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
            let ImageSampler::Descriptor(sampler) = default else {
                unreachable!()
            };
            sampler
        }
    };
    sampler.set_anisotropic_filter(8);
    true
}

fn downsample(source: &[u8], width: usize, height: usize, filter: Filter) -> Vec<u8> {
    let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
    let linear = match filter {
        Filter::Srgb => Some(std::array::from_fn::<_, 256, _>(|i| {
            let code = i as f32 / 255.0;
            if code <= 0.04045 {
                code / 12.92
            } else {
                ((code + 0.055) / 1.055).powf(2.4)
            }
        })),
        _ => None,
    };
    let encode = |value: f32, srgb: bool| -> u8 {
        let code = if srgb {
            if value <= 0.0031308 {
                12.92 * value
            } else {
                1.055 * value.powf(1.0 / 2.4) - 0.055
            }
        } else {
            value
        };
        (code.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    let mut next = Vec::with_capacity(next_width * next_height * 4);
    for y in 0..next_height {
        let top = y * height / next_height;
        let bottom = (y + 1) * height / next_height;
        for x in 0..next_width {
            let left = x * width / next_width;
            let right = (x + 1) * width / next_width;
            let mut sum = [0.0; 4];
            for sy in top..bottom {
                for sx in left..right {
                    let i = (sy * width + sx) * 4;
                    for channel in 0..4 {
                        let sample = source[i + channel];
                        sum[channel] += linear
                            .as_ref()
                            .filter(|_| channel < 3)
                            .map_or(f32::from(sample) / 255.0, |table| table[sample as usize]);
                    }
                }
            }
            let n = ((bottom - top) * (right - left)) as f32;
            let mut average = sum.map(|value| value / n);
            if matches!(filter, Filter::Normal) {
                let v = Vec3::new(average[0], average[1], average[2]) * 2.0 - Vec3::ONE;
                let unit = v
                    .try_normalize()
                    .filter(|_| v.length_squared() > 0.0002)
                    .unwrap_or(Vec3::Z);
                let normal = (unit * 0.5 + Vec3::splat(0.5)).to_array();
                average[..3].copy_from_slice(&normal);
            }
            next.extend(
                average
                    .into_iter()
                    .enumerate()
                    .map(|(i, value)| encode(value, linear.is_some() && i < 3)),
            );
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_mips_average_light_and_preserve_linear_alpha() {
        let pixels = [0, 0, 0, 0, 255, 255, 255, 255];
        assert_eq!(
            downsample(&pixels, 2, 1, Filter::Srgb),
            [188, 188, 188, 128]
        );
        assert_eq!(downsample(&pixels, 2, 1, Filter::Linear), [128; 4]);
    }

    #[test]
    fn normal_mips_renormalize_the_average_vector() {
        let points = [255, 128, 128, 255, 128, 128, 255, 255];
        let normal = downsample(&points, 2, 1, Filter::Normal);
        assert!(normal[0] > 214 && normal[2] > 214);
        assert_eq!(normal[3], 255);
    }

    #[test]
    fn odd_dimensions_keep_every_texel() {
        let pixels = [0, 0, 0, 255, 60, 60, 60, 255, 90, 90, 90, 255];
        assert_eq!(downsample(&pixels, 3, 1, Filter::Linear), [50, 50, 50, 255]);
    }
}
