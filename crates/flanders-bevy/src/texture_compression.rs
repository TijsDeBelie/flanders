//! GPU block compression for the photo texture sets (High and Ultra).
//!
//! Uses `ctt`, the compressor behind Bevy's `compressed_image_saver`, with Intel's ISPC
//! encoders: BC7 for colour and data maps, BC5 for normal maps (Bevy rebuilds Z for two-channel
//! normals). A 2K set takes a quarter of the memory of RGBA8 and samples faster.
//!
//! Compressing takes a few seconds, so it runs on a background thread the first time a set is
//! used at a size, and the result is kept beside the textures. Later starts read the
//! compressed set straight from disk; until then the uncompressed set is drawn.

use std::{
    fs,
    hash::{Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
};

use bevy::{
    asset::RenderAssetUsages,
    image::Image,
    render::render_resource::{Extent3d, TextureFormat},
};
use ctt::{
    AlphaMode, ColorSpace, Container, ConvertSettings, Format, PipelineOutput, Quality, Surface,
    TargetFormat, TextureKind, encoders::Encoder,
};

const MAGIC: &[u8; 8] = b"FLBC0001";

/// The block format a map is stored in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Target {
    /// Colour or packed data, all four channels.
    Bc7,
    /// A normal map read by Bevy's StandardMaterial (X and Y; Z is rebuilt).
    Bc5,
}

/// Where the compressed copy of a map is kept: beside its source, named by everything that
/// changes its pixels.
pub(crate) fn cache_path(source_folder: &Path, map: &str, size: u32, key: impl Hash) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (MAGIC, size, key).hash(&mut hasher);
    source_folder
        .join("compressed")
        .join(format!("{map}-{size}-{:016x}.bc", hasher.finish()))
}

fn bevy_format(target: Target, srgb: bool) -> TextureFormat {
    match (target, srgb) {
        (Target::Bc5, _) => TextureFormat::Bc5RgUnorm,
        (Target::Bc7, true) => TextureFormat::Bc7RgbaUnormSrgb,
        (Target::Bc7, false) => TextureFormat::Bc7RgbaUnorm,
    }
}

fn format_code(format: TextureFormat) -> Option<u32> {
    match format {
        TextureFormat::Bc5RgUnorm => Some(1),
        TextureFormat::Bc7RgbaUnormSrgb => Some(2),
        TextureFormat::Bc7RgbaUnorm => Some(3),
        _ => None,
    }
}

fn from_code(code: u32) -> Option<TextureFormat> {
    [
        TextureFormat::Bc5RgUnorm,
        TextureFormat::Bc7RgbaUnormSrgb,
        TextureFormat::Bc7RgbaUnorm,
    ]
    .into_iter()
    .find(|format| format_code(*format) == Some(code))
}

fn level_size(width: u32, height: u32, level: u32) -> (u32, u32) {
    ((width >> level).max(1), (height >> level).max(1))
}

/// Compresses a mipmapped RGBA8 image (2D or a 2D array, layer-major) to `target`.
/// Its view, sampler and size stay the same; it lives only on the GPU afterwards.
pub(crate) fn compress(image: &Image, target: Target) -> Result<Image, String> {
    let descriptor = &image.texture_descriptor;
    let srgb = match descriptor.format {
        TextureFormat::Rgba8UnormSrgb => true,
        TextureFormat::Rgba8Unorm => false,
        other => return Err(format!("cannot compress {other:?}")),
    };
    let Extent3d {
        width,
        height,
        depth_or_array_layers: layers,
    } = descriptor.size;
    if width % 4 != 0 || height % 4 != 0 {
        return Err("block compression needs sizes in multiples of four".into());
    }
    let levels = descriptor.mip_level_count;
    let data = image.data.as_ref().ok_or("the image has no pixels")?;
    let mut offset = 0;
    let mut surfaces = Vec::new();
    for _ in 0..layers {
        let mut chain = Vec::new();
        for level in 0..levels {
            let (w, h) = level_size(width, height, level);
            let length = (w * h * 4) as usize;
            let pixels = data
                .get(offset..offset + length)
                .ok_or("the image is shorter than its mip chain")?;
            offset += length;
            chain.push(Surface {
                data: pixels.to_vec(),
                width: w,
                height: h,
                depth: 1,
                stride: w * 4,
                slice_stride: 0,
                format: if srgb {
                    Format::R8G8B8A8_SRGB
                } else {
                    Format::R8G8B8A8_UNORM
                },
                // BC7 blocks are the same bytes for sRGB and linear data, and the ISPC encoder
                // (the only one compiled in on every platform) takes UNORM only: the bytes pass
                // through untouched and the sRGB view is chosen in `bevy_format`.
                color_space: ColorSpace::Linear,
                alpha: AlphaMode::Opaque,
            });
        }
        surfaces.push(chain);
    }
    let format = match (target, srgb) {
        (Target::Bc5, _) => Format::BC5_UNORM_BLOCK,
        (Target::Bc7, _) => Format::BC7_UNORM_BLOCK,
    };
    let output = ctt::convert(
        ctt::Image {
            surfaces,
            kind: TextureKind::Texture2D,
        },
        ConvertSettings {
            format: Some(TargetFormat::Compressed {
                format,
                encoder: Encoder::Auto,
            }),
            container: Container::Raw,
            quality: Quality::Fast,
            output_color_space: None,
            output_alpha: Some(AlphaMode::Opaque),
            allow_discarding_alpha: true,
            swizzle: None,
            mipmap: false,
            mipmap_count: None,
            mipmap_filter: Default::default(),
        },
    )
    .map_err(|error| error.to_string())?;
    let PipelineOutput::Raw(compressed) = output else {
        return Err("the compressor returned a file".into());
    };
    let mut blocks = Vec::new();
    for chain in &compressed.surfaces {
        if chain.len() != levels as usize {
            return Err("the compressor changed the mip chain".into());
        }
        for (level, surface) in chain.iter().enumerate() {
            let (w, h) = level_size(width, height, level as u32);
            let block_bytes = 16;
            let rows = h.div_ceil(4);
            let packed = w.div_ceil(4) * block_bytes;
            for row in 0..rows {
                let start = (row * surface.stride) as usize;
                blocks.extend_from_slice(
                    surface
                        .data
                        .get(start..start + packed as usize)
                        .ok_or("the compressor returned too little data")?,
                );
            }
        }
    }
    Ok(with_blocks(image, bevy_format(target, srgb), blocks))
}

fn with_blocks(template: &Image, format: TextureFormat, blocks: Vec<u8>) -> Image {
    let mut image = Image::default();
    image.texture_descriptor = template.texture_descriptor.clone();
    image.texture_descriptor.format = format;
    image.texture_view_descriptor = template.texture_view_descriptor.clone();
    image.sampler = template.sampler.clone();
    image.data = Some(blocks);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image
}

/// Writes a compressed image so the next start can skip compressing.
pub(crate) fn save(path: &Path, image: &Image) -> std::io::Result<()> {
    let descriptor = &image.texture_descriptor;
    let code = format_code(descriptor.format).ok_or(std::io::ErrorKind::InvalidInput)?;
    let data = image
        .data
        .as_ref()
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("part");
    let mut file = fs::File::create(&partial)?;
    file.write_all(MAGIC)?;
    for value in [
        code,
        descriptor.size.width,
        descriptor.size.height,
        descriptor.size.depth_or_array_layers,
        descriptor.mip_level_count,
    ] {
        file.write_all(&value.to_le_bytes())?;
    }
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(partial, path)?;
    remove_outdated(path);
    Ok(())
}

/// The copies of this map at this size that an earlier version of the game or of its textures made: nobody reads
/// them any more, and at 4K they take a gigabyte.
fn remove_outdated(path: &Path) {
    let Some((folder, name)) = path.parent().zip(path.file_name().and_then(|name| name.to_str())) else { return };
    let Some((kind, _)) = name.rsplit_once('-') else { return };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let other = entry.file_name();
        let same = other.to_str().is_some_and(|other| {
            other != name && other.ends_with(".bc") && other.rsplit_once('-').is_some_and(|(of, _)| of == kind)
        });
        if same {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Reads a compressed copy made earlier, if it matches `template` (the uncompressed image's
/// layout, view and sampler).
pub(crate) fn load(path: &Path, template: &Image, target: Target) -> Option<Image> {
    let bytes = fs::read(path).ok()?;
    let header = bytes.get(..28)?;
    if &header[..8] != MAGIC {
        return None;
    }
    let field = |index: usize| {
        u32::from_le_bytes(
            header[8 + index * 4..12 + index * 4]
                .try_into()
                .expect("4 bytes"),
        )
    };
    let descriptor = &template.texture_descriptor;
    let srgb = descriptor.format == TextureFormat::Rgba8UnormSrgb;
    let format = from_code(field(0))?;
    if format != bevy_format(target, srgb)
        || field(1) != descriptor.size.width
        || field(2) != descriptor.size.height
        || field(3) != descriptor.size.depth_or_array_layers
        || field(4) != descriptor.mip_level_count
    {
        return None;
    }
    let expected: usize = (0..descriptor.mip_level_count)
        .map(|level| {
            let (w, h) = level_size(descriptor.size.width, descriptor.size.height, level);
            (w.div_ceil(4) * h.div_ceil(4) * 16) as usize
        })
        .sum::<usize>()
        * descriptor.size.depth_or_array_layers as usize;
    let blocks = bytes[28..].to_vec();
    (blocks.len() == expected).then(|| with_blocks(template, format, blocks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::{TextureDescriptor, TextureDimension, TextureUsages};

    fn test_image(srgb: bool) -> Image {
        // 8x8 with mips 4x4, 2x2, 1x1.
        let mut data = Vec::new();
        for (w, h) in [(8, 8), (4, 4), (2, 2), (1, 1)] {
            for i in 0..w * h {
                data.extend_from_slice(&[(i * 7) as u8, 128, (255 - i * 3) as u8, 255]);
            }
        }
        let mut image = Image::default();
        image.texture_descriptor = TextureDescriptor {
            label: None,
            size: Extent3d {
                width: 8,
                height: 8,
                depth_or_array_layers: 1,
            },
            mip_level_count: 4,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: if srgb {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            },
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        };
        image.data = Some(data);
        image
    }

    #[test]
    fn compressed_maps_round_trip_through_the_cache() {
        let image = test_image(true);
        let compressed = compress(&image, Target::Bc7).unwrap();
        assert_eq!(
            compressed.texture_descriptor.format,
            TextureFormat::Bc7RgbaUnormSrgb
        );
        // 8x8 = 4 blocks, 4x4 = 1, 2x2 = 1, 1x1 = 1, 16 bytes each.
        assert_eq!(compressed.data.as_ref().unwrap().len(), 7 * 16);
        let normal = compress(&test_image(false), Target::Bc5).unwrap();
        assert_eq!(normal.texture_descriptor.format, TextureFormat::Bc5RgUnorm);

        let dir = std::env::temp_dir().join(format!("flanders-bc-{}", std::process::id()));
        let path = cache_path(&dir, "albedo", 8, 42u32);
        save(&path, &compressed).unwrap();
        let loaded = load(&path, &image, Target::Bc7).unwrap();
        assert_eq!(loaded.data, compressed.data);
        assert!(load(&path, &image, Target::Bc5).is_none());
        // a new recipe takes the place of the old one, and of nothing else
        let others = [cache_path(&dir, "albedo", 16, 42u32), cache_path(&dir, "ground-albedo", 8, 42u32)];
        for other in &others {
            save(other, &compressed).unwrap();
        }
        let newer = cache_path(&dir, "albedo", 8, 43u32);
        save(&newer, &compressed).unwrap();
        assert!(newer.exists() && !path.exists() && others.iter().all(|other| other.exists()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
