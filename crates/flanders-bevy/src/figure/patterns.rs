//! Pictures for clothes of war: rings of mail, padding that is stitched through, and somebody's arms.

use crate::flag::{self, Flag};

/// The width and height of a picture with arms; the lowest rows are white (`gear::PICTURE`).
pub(crate) const ARMS: (usize, usize) = (128, 144);
/// The edge of the other pictures.
pub(crate) const TILE: usize = 128;
/// Arms of who has none: boards without paint.
pub(crate) const BARE: u32 = 1;

fn noise(x: usize, y: usize) -> f32 {
    ((x as f32 * 12.9898 + y as f32 * 78.233).sin() * 43758.547).rem_euclid(1.0)
}

/// Eight rows of eight rings, each row through the next. How light it is, by row.
pub(crate) fn mail() -> Vec<f32> {
    let cell = TILE as f32 / 8.0;
    (0..TILE * TILE)
        .map(|i| {
            let (x, y) = ((i % TILE) as f32 + 0.5, (i / TILE) as f32 + 0.5);
            let mut light = 0.10_f32;
            for row in -1..=8 {
                let middle = (row as f32 + 0.5) * cell;
                if (y - middle).abs() > cell {
                    continue;
                }
                let shift = if row & 1 == 0 { 0.25 } else { 0.75 };
                let off = (x / cell - shift).rem_euclid(1.0) - 0.5;
                for next in [-1.0, 0.0, 1.0] {
                    let (dx, dy) = ((off + next) * cell, y - middle);
                    let wire = 1.0 - ((dx.hypot(dy) - 0.52 * cell) / (0.16 * cell)).abs();
                    if wire > 0.0 {
                        // (lit from above)
                        light = light.max(wire.sqrt() * (0.72 - 0.32 * dy / cell));
                    }
                }
            }
            light + 0.05 * noise(i % TILE, i / TILE)
        })
        .collect()
}

/// Four padded channels from top to bottom, stitched between them.
pub(crate) fn quilt() -> Vec<f32> {
    let wide = TILE as f32 / 4.0;
    (0..TILE * TILE)
        .map(|i| {
            let (x, y) = ((i % TILE) as f32 + 0.5, (i / TILE) as f32 + 0.5);
            let across = (x / wide).fract();
            let round = (across * std::f32::consts::PI).sin().powf(0.55);
            let seam = across.min(1.0 - across) * wide;
            let stitch = seam < 1.6 && (y / 8.0).fract() < 0.6;
            let pull = 0.05 * (y / 8.0 * std::f32::consts::TAU).cos() * (1.0 - round);
            let thread = 0.05 * ((x * 1.9).sin() * (y * 1.7).sin()) + 0.06 * (noise(i % TILE, i / TILE) - 0.5);
            0.26 + 0.60 * round + pull + thread + if stitch { 0.16 } else { 0.0 }
        })
        .collect()
}

/// The arms on a flag (or some for who has no flag) with this colour for its first, as they are on shields and on the chest.
pub(crate) fn arms(livery: u32, packed: u32) -> Vec<u8> {
    let (w, h) = ARMS;
    let shown = (h as f32 * super::gear::PICTURE) as usize;
    let own = flag::rgb(livery);
    let mut picture = if packed == BARE {
        (0..w * shown)
            .flat_map(|i| {
                let (x, y) = (i % w, i / w);
                let plank = x / 22;
                let line = x % 22 < 2;
                let grain = 0.10 * ((x as f32 * 1.7 + (y as f32 * 0.05).sin() * 3.0).sin()) + 0.10 * noise(x, 3) + 0.05 * noise(x, y);
                let light = if line { 0.45 } else { 0.86 + 0.09 * noise(plank, 7) + grain };
                let part = |c: u8| (f32::from(c) * light).min(255.0) as u8;
                [part(own[0]), part(own[1]), part(own[2]), 255]
            })
            .collect()
    } else {
        let sort = livery.wrapping_mul(0x9e37_79b1) >> 20;
        let light = own.iter().map(|&part| u32::from(part)).sum::<u32>() > 380;
        // (a colour on a metal, or a metal on a colour)
        let other = if light { [11, 0, 15][sort as usize % 3] } else { [9, 2, 9][sort as usize % 3] };
        let flag = Flag::unpack(packed).unwrap_or(Flag { pattern: [2, 5, 3, 6][(sort >> 4) as usize % 4], c1: 6, c2: other, c3: 9, emblem: 0, roof: 0 });
        let first = flag::rgb(flag::PALETTE[usize::from(flag.c1) % 16]);
        let mut picture = flag::paint(flag, w, shown);
        for texel in picture.chunks_exact_mut(4) {
            if texel[..3] == first {
                texel[..3].copy_from_slice(&own);
            }
        }
        picture
    };
    for (i, texel) in picture.chunks_exact_mut(4).enumerate() {
        // painted linen: a little uneven
        let light = 0.90 + 0.07 * noise(i % w, i / w) + 0.03 * ((i % w) as f32 * 0.9).sin() * ((i / w) as f32 * 0.8).sin();
        for part in &mut texel[..3] {
            *part = (f32::from(*part) * light) as u8;
        }
    }
    picture.resize(w * h * 4, 255);
    picture
}
