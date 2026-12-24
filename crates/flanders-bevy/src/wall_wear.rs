//! The wear of plastered walls, mud walls and dressed stone.
//!
//! The scans of plaster and mud are of new, even walls: from a few steps away they show as one
//! flat colour. This adds what an old wall has: the uneven hand of the trowel, stains, cracks,
//! places where the plaster came off, and straw in the mud. There is no scan of cut stone: its
//! blocks, joints and chipped edges are made here, on the grain of the clay.
//! It works on the pixels of the scan before its smaller copies are made, and the result repeats
//! without a seam, as the scan does.

/// The walls this knows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Wall {
    Plaster,
    Mud,
    /// Courses of cut blocks, for whole walls.
    Blocks,
    /// The face of one cut stone, for sills, arches and blocks that are modelled one by one.
    Dressed,
}

/// The wear of every pixel of a square map.
pub(crate) struct Wear {
    size: usize,
    /// Multiplies the linear colour.
    tint: Vec<[f32; 3]>,
    /// In units of the map's width, so that the slope is the same at every size.
    height: Vec<f32>,
    /// How far a pixel lies in a crack or at the foot of a broken edge.
    hollow: Vec<f32>,
    /// How much of the relief of the scan stays.
    scan: f32,
}

/// The largest edge that is worked out pixel by pixel. Larger maps read between these pixels:
/// their fine grain is in the scan.
const DETAIL: usize = 2048;

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Smooth noise from 0 to 1 with `cells` cells across the map, the same at opposite edges.
fn noise(u: f32, v: f32, cells: [i32; 2], seed: u32) -> f32 {
    let (x, y) = (u * cells[0] as f32, v * cells[1] as f32);
    let (cx, cy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - cx), ease(y - cy));
    let at = |dx: i32, dy: i32| {
        hash((cx as i32 + dx).rem_euclid(cells[0]), (cy as i32 + dy).rem_euclid(cells[1]), seed)
    };
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let foot = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    top + (foot - top) * ty
}

/// Noise in several sizes on top of each other, about 0.5 on average.
fn cloud(u: f32, v: f32, cells: [i32; 2], octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut weight, mut total) = (0.0, 1.0, 0.0);
    for octave in 0..octaves {
        let cells = cells.map(|count| count << octave);
        sum += noise(u, v, cells, seed + octave) * weight;
        total += weight;
        weight *= 0.5;
    }
    sum / total
}

/// The distance to the nearest border between cells, in cells: a net of cracks runs along it.
fn border(u: f32, v: f32, cells: i32, seed: u32) -> f32 {
    let (x, y) = (u * cells as f32, v * cells as f32);
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let (mut first, mut second) = (f32::MAX, f32::MAX);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cell = (cx + dx, cy + dy);
            let wrapped = (cell.0.rem_euclid(cells), cell.1.rem_euclid(cells));
            let px = cell.0 as f32 + hash(wrapped.0, wrapped.1, seed) - x;
            let py = cell.1 as f32 + hash(wrapped.0, wrapped.1, seed + 1) - y;
            let distance = px.hypot(py);
            if distance < first {
                second = first;
                first = distance;
            } else if distance < second {
                second = distance;
            }
        }
    }
    second - first
}

/// Moves a place on the map a little aside, so that the cracks do not run straight.
fn stray(u: f32, v: f32, seed: u32) -> (f32, f32) {
    let aside = |cells: i32, seed: u32| noise(u, v, [cells, cells], seed) - 0.5;
    (
        u + aside(9, seed) * 0.07 + aside(31, seed + 1) * 0.022 + aside(97, seed + 2) * 0.007,
        v + aside(9, seed + 3) * 0.07 + aside(31, seed + 4) * 0.022 + aside(97, seed + 5) * 0.007,
    )
}

fn step(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl Wear {
    pub(crate) fn new(wall: Wall, size: usize) -> Self {
        let side = size.min(DETAIL);
        let mut wear = Self {
            size: side,
            tint: Vec::with_capacity(side * side),
            height: Vec::with_capacity(side * side),
            hollow: Vec::with_capacity(side * side),
            scan: match wall {
                Wall::Plaster => 0.5,
                Wall::Mud => 1.0,
                Wall::Blocks | Wall::Dressed => 0.6,
            },
        };
        for row in 0..side {
            for column in 0..side {
                let (u, v) = ((column as f32 + 0.5) / side as f32, (row as f32 + 0.5) / side as f32);
                let (tint, height, hollow) = match wall {
                    Wall::Plaster => plaster(u, v),
                    Wall::Mud => mud(u, v),
                    Wall::Blocks => blocks(u, v),
                    Wall::Dressed => dressed(u, v),
                };
                wear.tint.push(tint);
                wear.height.push(height);
                wear.hollow.push(hollow);
            }
        }
        if wall == Wall::Mud {
            wear.straw();
        }
        wear
    }

    /// Chopped straw that shows at the face of the mud.
    fn straw(&mut self) {
        let side = self.size as f32;
        for stalk in 0..2600 {
            let of = |k: u32| hash(stalk, 7, 900 + k);
            let (u, v) = (of(0), of(1));
            let angle = (of(2) - 0.5) * 2.6;
            let length = 0.006 + 0.016 * of(3);
            let bright = 1.12 + 0.5 * of(4);
            let steps = (length * side * 1.5).ceil().max(1.0);
            for i in 0..steps as usize {
                let along = (i as f32 / steps - 0.5) * length;
                let bend = (along * 90.0).powi(2) * 0.0016 * (of(5) - 0.5);
                let x = ((u + along * angle.cos() - bend * angle.sin()).rem_euclid(1.0) * side) as usize % self.size;
                let y = ((v + along * angle.sin() + bend * angle.cos()).rem_euclid(1.0) * side) as usize % self.size;
                // About 4 mm wide, on a wall where the map covers four metres.
                let wide = (side / 1024.0).round().max(1.0) as usize;
                for dy in 0..wide {
                    for dx in 0..wide {
                        let at = (y + dy) % self.size * self.size + (x + dx) % self.size;
                        self.tint[at] = [bright * 1.02, bright, bright * 0.86];
                        self.height[at] += 0.0004;
                    }
                }
            }
        }
    }

    /// Reads one of the maps at a pixel of a map of `size` pixels, between the pixels where that one is larger.
    fn read<const N: usize>(&self, column: usize, row: usize, size: usize, map: impl Fn(usize) -> [f32; N]) -> [f32; N] {
        if size == self.size {
            return map(row * self.size + column);
        }
        let place = |at: usize| (at as f32 + 0.5) * self.size as f32 / size as f32 - 0.5;
        let (x, y) = (place(column), place(row));
        let (tx, ty) = (x - x.floor(), y - y.floor());
        let wrap = |at: f32, more: i32| (at.floor() as i32 + more).rem_euclid(self.size as i32) as usize;
        let corner = |dx: i32, dy: i32| map(wrap(y, dy) * self.size + wrap(x, dx));
        let corners = [corner(0, 0), corner(1, 0), corner(0, 1), corner(1, 1)];
        std::array::from_fn(|i| {
            let top = corners[0][i] + (corners[1][i] - corners[0][i]) * tx;
            let foot = corners[2][i] + (corners[3][i] - corners[2][i]) * tx;
            top + (foot - top) * ty
        })
    }

    /// Stains the colour map: `size` squared RGBA pixels, read and written through the given conversions.
    pub(crate) fn colour(&self, pixels: &mut [u8], size: usize, to_linear: impl Fn(u8) -> f32, from_linear: impl Fn(f32) -> u8) {
        let linear: [f32; 256] = std::array::from_fn(|code| to_linear(code as u8));
        for (index, pixel) in pixels.chunks_exact_mut(4).take(size * size).enumerate() {
            let tint = self.read(index % size, index / size, size, |at| self.tint[at]);
            for channel in 0..3 {
                pixel[channel] = from_linear(linear[pixel[channel] as usize] * tint[channel]);
            }
        }
    }

    /// Adds the relief to an OpenGL normal map.
    pub(crate) fn normal(&self, pixels: &mut [u8], size: usize) {
        for (index, pixel) in pixels.chunks_exact_mut(4).take(size * size).enumerate() {
            let slope = self.read(index % size, index / size, size, |at| self.slope(at));
            let part = |code: u8| f32::from(code) / 127.5 - 1.0;
            let (x, y, z) = (part(pixel[0]), part(pixel[1]), part(pixel[2]).max(0.05));
            // Rows run down the wall, the green channel up.
            let (x, y) = (x / z * self.scan - slope[0], y / z * self.scan + slope[1]);
            let length = (x * x + y * y + 1.0).sqrt();
            for (channel, value) in [x, y, 1.0].into_iter().enumerate() {
                pixel[channel] = ((value / length + 1.0) * 127.5).round() as u8;
            }
        }
    }

    fn slope(&self, at: usize) -> [f32; 2] {
        let (row, column, side) = (at / self.size, at % self.size, self.size);
        let height = |row: usize, column: usize| self.height[row % side * side + column % side];
        let across = height(row, column + 1) - height(row, column + side - 1);
        let down = height(row + 1, column) - height(row + side - 1, column);
        [across, down].map(|rise| rise * side as f32 / 2.0)
    }

    /// Darkens the shade in the cracks (red) and makes them rough (green).
    pub(crate) fn shade(&self, pixels: &mut [u8], size: usize) {
        for (index, pixel) in pixels.chunks_exact_mut(4).take(size * size).enumerate() {
            let [hollow] = self.read(index % size, index / size, size, |at| [self.hollow[at]]);
            pixel[0] = (f32::from(pixel[0]) * (1.0 - 0.55 * hollow)) as u8;
            pixel[1] = (f32::from(pixel[1]) + (255.0 - f32::from(pixel[1])) * hollow * 0.6) as u8;
        }
    }
}

/// Lime plaster: colour, height and hollow at a place on the map.
fn plaster(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    // The trowel left broad waves, longer across the wall than up it.
    let bend = (cloud(u, v, [5, 5], 3, 11) - 0.5) * 0.06;
    let wave = cloud(u + bend, v - bend, [9, 14], 4, 21);
    let grain = cloud(u, v, [120, 120], 2, 31);
    // Damp and dust: large, soft, warm in one place and grey in another.
    let stain = cloud(u + bend * 2.0, v, [3, 3], 5, 41);
    let warm = cloud(u, v + bend, [4, 4], 3, 51);
    let run = cloud(u, v, [34, 3], 3, 61);
    let light = 1.02 - 0.33 * step(0.42, 0.78, stain) - 0.17 * step(0.5, 0.78, run) + 0.16 * (wave - 0.5) + 0.1 * (grain - 0.5);
    let tint = mix([0.985, 0.995, 1.01], [1.03, 0.985, 0.9], step(0.3, 0.7, warm)).map(|channel| channel * light);
    // Hairline cracks: most of the net is closed.
    let open = step(0.54, 0.7, cloud(u, v, [6, 6], 3, 71));
    let (cu, cv) = stray(u, v, 75);
    let crack = (1.0 - step(0.0, 0.026, border(cu, cv, 5, 81))) * open;
    // Where the plaster came off, the clay behind it shows.
    let loose = cloud(u + bend, v + bend, [5, 5], 6, 91);
    let bare = step(0.712, 0.722, loose);
    let rim = step(0.687, 0.712, loose) * (1.0 - bare);
    let clay = [0.5, 0.41, 0.31].map(|channel| channel * (0.7 + 0.6 * grain));
    let mut colour = mix(tint, clay, bare);
    colour = colour.map(|channel| channel * (1.0 - 0.5 * crack) * (1.0 - 0.1 * rim));
    let height = 0.0095 * wave + 0.0005 * grain - 0.0011 * crack - bare * (0.0026 - 0.0016 * grain);
    (colour, height, crack.max(bare * 0.35))
}

/// Mud on wattle: colour, height and hollow at a place on the map.
fn mud(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let bend = (cloud(u, v, [6, 6], 3, 111) - 0.5) * 0.07;
    // It was put on by hand.
    let wave = cloud(u + bend, v - bend, [12, 15], 4, 121);
    let grain = cloud(u, v, [110, 110], 3, 131);
    let stain = cloud(u + bend * 2.0, v, [3, 3], 5, 141);
    let warm = cloud(u, v + bend, [5, 5], 3, 151);
    let light = 1.08 - 0.3 * step(0.38, 0.75, stain) + 0.42 * (wave - 0.5) + 0.34 * (grain - 0.5);
    let tint = mix([0.975, 1.0, 1.03], [1.04, 0.985, 0.91], step(0.3, 0.7, warm)).map(|channel| channel * light);
    // Drying cracks, wide in one place and closed in another, with finer ones between.
    let open = step(0.49, 0.66, cloud(u, v, [6, 6], 3, 161));
    let (cu, cv) = stray(u, v, 165);
    let wide = (1.0 - step(0.0, 0.04, border(cu, cv, 7, 171))) * open;
    let fine = (1.0 - step(0.0, 0.06, border(cu, cv, 19, 181))) * open * step(0.46, 0.6, wave);
    let crack = wide.max(fine * 0.5);
    let colour = tint.map(|channel| channel * (1.0 - 0.58 * crack));
    (colour, 0.0085 * wave + 0.0011 * grain - 0.0021 * crack, crack)
}

/// The face of cut limestone: colour, height and hollow at a place on the map.
fn dressed(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    let bend = (cloud(u, v, [5, 5], 3, 211) - 0.5) * 0.06;
    let swell = cloud(u + bend, v, [18, 18], 4, 221);
    let grain = cloud(u, v, [150, 150], 2, 231);
    // The mason's chisel left short, slanting strokes.
    let strokes = noise(u + v, v, [170, 14], 241);
    let stain = cloud(u + bend, v, [4, 4], 5, 251);
    let warm = cloud(u, v + bend, [6, 6], 3, 261);
    // Turned against the wall, so that no row or column shows.
    let pit = step(0.82, 0.92, noise(u + 2.0 * v, 2.0 * u - v, [88, 88], 271)) * step(0.45, 0.6, swell);
    let light = 1.04 - 0.26 * step(0.42, 0.78, stain) + 0.3 * (swell - 0.5) + 0.26 * (grain - 0.5) + 0.07 * (strokes - 0.5);
    let tint = mix([0.975, 0.995, 1.015], [1.035, 0.99, 0.92], step(0.3, 0.7, warm));
    (
        tint.map(|channel| channel * light * (1.0 - 0.32 * pit)),
        0.0042 * swell + 0.0004 * grain + 0.0004 * strokes - 0.0005 * pit,
        pit * 0.6,
    )
}

/// Courses of cut limestone on a map of four metres: colour, height and hollow.
fn blocks(u: f32, v: f32) -> ([f32; 3], f32, f32) {
    const COURSES: i32 = 12;
    const ALONG: i32 = 6;
    const METRES: f32 = 4.0;
    let (colour, face, pit) = dressed(u, v);
    let uneven = (cloud(u, v, [40, 40], 3, 311) - 0.5) * 0.0045;
    let (u, v) = (u + uneven, v + (cloud(u, v, [40, 40], 3, 321) - 0.5) * 0.0045);
    let course = (v * COURSES as f32).floor();
    let row = (course as i32).rem_euclid(COURSES);
    // The upright joints of a course lie about half a block from those below it, never exactly.
    let start = |block: i32| {
        let aside = 0.5 * (row % 2) as f32 + 0.44 * (hash(block.rem_euclid(ALONG), row, 331) - 0.5);
        (block as f32 + aside) / ALONG as f32
    };
    let mut block = (u * ALONG as f32).floor() as i32 + 1;
    while start(block) > u {
        block -= 1;
    }
    let (left, right) = (start(block), start(block + 1));
    let (top, foot) = (course / COURSES as f32, (course + 1.0) / COURSES as f32);
    let own = |seed: u32| hash(block.rem_euclid(ALONG), row, seed);
    // In metres from the nearest joint, less where a corner or an edge broke off.
    let across = (u - left).min(right - u) * METRES;
    let up = (v - top).min(foot - v) * METRES;
    let round = 0.03;
    let corner = (round - across).max(0.0).hypot((round - up).max(0.0));
    let chip = 0.022 * step(0.62, 0.78, cloud(u + v, v - u, [15, 15], 4, 341));
    let inside = round - corner - chip;
    let stone = step(0.004, 0.009, inside);
    let edge = step(0.004, 0.026, inside);
    let light = 0.88 + 0.24 * own(351);
    let hue = mix([1.035, 0.99, 0.92], [0.965, 0.995, 1.03], own(361));
    let mortar = [0.74, 0.7, 0.63].map(|channel| channel * (0.86 + 0.28 * cloud(u, v, [130, 130], 2, 371)));
    let tint: [f32; 3] = std::array::from_fn(|i| colour[i] * hue[i] * light * (0.82 + 0.18 * edge));
    // Each block sits a little deeper or prouder than the next, and a little askew.
    let seat = 0.0011 * own(381) + (u - (left + right) / 2.0) * 0.022 * (own(391) - 0.5) + (v - (top + foot) / 2.0) * 0.03 * (own(401) - 0.5);
    let height = (0.0021 * edge + seat + face * 0.55) * stone;
    (mix(mortar, tint, stone), height, (1.0 - edge).max(pit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wear_repeats_without_a_seam() {
        for wall in [Wall::Plaster, Wall::Mud, Wall::Blocks, Wall::Dressed] {
            let side = 256;
            let wear = Wear::new(wall, side);
            let rise = |a: usize, b: usize| (wear.height[a] - wear.height[b]).abs();
            let inside: f32 = (0..side).map(|row| rise(row * side + 100, row * side + 101)).sum();
            let seam: f32 = (0..side).map(|row| rise(row * side + side - 1, row * side)).sum();
            assert!(seam < inside * 3.0, "{wall:?}: {seam} against {inside}");
        }
    }

    #[test]
    fn a_worn_wall_stays_close_to_its_colour() {
        for wall in [Wall::Plaster, Wall::Mud, Wall::Blocks, Wall::Dressed] {
            let wear = Wear::new(wall, 256);
            let mean = wear.tint.iter().map(|tint| tint[1]).sum::<f32>() / wear.tint.len() as f32;
            assert!((0.75..1.1).contains(&mean), "{wall:?}: {mean}");
        }
    }

    #[test]
    fn a_level_place_keeps_the_normal_of_the_scan() {
        let wear = Wear {
            size: 4,
            tint: vec![[1.0; 3]; 16],
            height: vec![0.3; 16],
            hollow: vec![0.0; 16],
            scan: 1.0,
        };
        let mut pixels = [128u8, 128, 255, 255].repeat(64);
        wear.normal(&mut pixels, 8);
        for pixel in pixels.chunks_exact(4) {
            assert!(pixel[0].abs_diff(128) <= 1 && pixel[1].abs_diff(128) <= 1 && pixel[2] >= 254);
        }
    }
}
