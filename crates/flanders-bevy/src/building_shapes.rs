//! What of a building stands in the way of somebody on foot, and how high its pavements and steps lie: cut from the models
//! by `tools/building-shapes.py`.

use std::sync::{LazyLock, OnceLock};

use bevy::prelude::*;

const BYTES: &[u8] = include_bytes!("../shapes/buildings.bin");
/// The size of the squares, and how many are looked at round a shape.
const CELL: f32 = 0.1;
const RIM: usize = 27;
/// Distances are kept in steps of this.
const FINE: f32 = 0.02;
const SOLID: u8 = 255;

/// One building, or something that was added to it.
pub(crate) struct Shape {
    /// Half its width and depth in squares.
    half: [usize; 2],
    runs: &'static [u8],
    grid: OnceLock<Grid>,
}

struct Grid {
    wide: usize,
    /// How far away the nearest solid square is, with a rim round the shape.
    away: Vec<u8>,
    /// How high the pavement lies above the foot of the building, in twentieths.
    floor: Vec<u8>,
}

static SHAPES: LazyLock<Vec<([u8; 3], Shape)>> = LazyLock::new(|| {
    let number = |at: usize| usize::from(u16::from_le_bytes([BYTES[at], BYTES[at + 1]]));
    let mut at = 6;
    (0..number(4))
        .map(|_| {
            let head = at;
            let runs = (number(head + 7) + (number(head + 9) << 16)) * 3;
            at += 11 + runs;
            let shape = Shape {
                half: [number(head + 3), number(head + 5)],
                runs: &BYTES[head + 11..at],
                grid: OnceLock::new(),
            };
            ([BYTES[head], BYTES[head + 1], BYTES[head + 2]], shape)
        })
        .collect()
});

/// The shape of a building, or of what was bought for it with this option bit.
pub(crate) fn shape(kind: u8, tier: u8, option: Option<u8>) -> Option<&'static Shape> {
    let key = [kind, tier, option.map_or(0, |bit| bit + 1)];
    SHAPES.binary_search_by_key(&key, |(key, _)| *key).ok().map(|i| &SHAPES[i].1)
}

/// Works all of them out aside, so that nothing waits for it when a village comes near.
pub(crate) fn prepare() {
    let work = || SHAPES.iter().for_each(|(_, shape)| _ = shape.grid());
    if let Err(error) = std::thread::Builder::new().name("building shapes".into()).spawn(work) {
        warn!("The shapes of the buildings are worked out when they are needed: {error}");
    }
}

impl Shape {
    fn grid(&self) -> &Grid {
        self.grid.get_or_init(|| {
            let [half_x, half_z] = self.half;
            let mut cells = Vec::with_capacity(4 * half_x * half_z);
            for run in self.runs.chunks_exact(3) {
                cells.resize(cells.len() + usize::from(u16::from_le_bytes([run[1], run[2]])), run[0]);
            }
            let (wide, deep) = (2 * (half_x + RIM), 2 * (half_z + RIM));
            let mut floor = vec![0; wide * deep];
            // how many squares it is to something solid in the same column
            let mut column = vec![RIM as u8; wide * deep];
            for (z, row) in cells.chunks_exact(2 * half_x).enumerate() {
                for (x, &cell) in row.iter().enumerate() {
                    let i = (z + RIM) * wide + x + RIM;
                    if cell == SOLID {
                        column[i] = 0;
                    } else {
                        floor[i] = cell;
                    }
                }
            }
            for i in wide..wide * deep {
                column[i] = column[i].min(column[i - wide] + 1);
            }
            for i in (0..wide * (deep - 1)).rev() {
                column[i] = column[i].min(column[i + wide] + 1);
            }
            let mut away = vec![u8::MAX; wide * deep];
            for (row, out) in column.chunks_exact(wide).zip(away.chunks_exact_mut(wide)) {
                for (x, out) in out.iter_mut().enumerate() {
                    let low = x.saturating_sub(RIM);
                    let near = row[low..(x + RIM + 1).min(wide)]
                        .iter()
                        .enumerate()
                        .filter(|(_, up)| usize::from(**up) < RIM)
                        .map(|(k, &up)| (low + k).abs_diff(x).pow(2) as u32 + u32::from(up).pow(2))
                        .min();
                    if let Some(squares) = near {
                        *out = (((squares as f32).sqrt() * CELL / FINE) as u32).min(255) as u8;
                    }
                }
            }
            Grid { wide, away, floor }
        })
    }

    /// Half its width and depth, with what is looked at round it.
    pub(crate) fn half(&self) -> Vec2 {
        Vec2::new(self.half[0] as f32, self.half[1] as f32) * CELL
    }

    /// Where a place is on the grid, in squares from its corner.
    fn on_grid(&self, at: Vec2) -> Option<Vec2> {
        let squares = at / CELL + Vec2::new((self.half[0] + RIM) as f32, (self.half[1] + RIM) as f32);
        let most = Vec2::new((2 * (self.half[0] + RIM)) as f32, (2 * (self.half[1] + RIM)) as f32);
        (squares.min_element() >= 0.5 && (most - squares).min_element() > 0.5).then_some(squares)
    }

    /// How far something solid is from a place in the building's own axes; less than nothing inside it.
    pub(crate) fn distance(&self, at: Vec2) -> f32 {
        let Some(squares) = self.on_grid(at) else {
            return f32::MAX;
        };
        let grid = self.grid();
        let (corner, part) = ((squares - 0.5).floor(), (squares - 0.5).fract());
        let i = corner.y as usize * grid.wide + corner.x as usize;
        let row = |i: usize| f32::from(grid.away[i]).lerp(f32::from(grid.away[(i + 1).min(grid.away.len() - 1)]), part.x);
        let below = row((i + grid.wide).min(grid.away.len() - 1));
        // (from the edge of the square, not its middle)
        row(i).lerp(below, part.y) * FINE - CELL * 0.5
    }

    /// How high the pavement lies there above the foot of the building.
    pub(crate) fn floor(&self, at: Vec2) -> f32 {
        self.on_grid(at).map_or(0.0, |squares| {
            let grid = self.grid();
            f32::from(grid.floor[squares.y as usize * grid.wide + squares.x as usize]) * 0.05
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_building_that_stands_on_the_ground_has_a_shape() {
        for kind in 0..52u8 {
            let without = matches!(kind, 2 | 21..=24 | 32..=34 | 37 | 38);
            assert_eq!(shape(kind, 0, None).is_none(), without, "kind {kind}");
        }
        assert!(SHAPES.iter().any(|(key, _)| key[2] > 0), "what is added to buildings too");
        for (key, shape) in SHAPES.iter() {
            let squares: usize = shape.runs.chunks_exact(3).map(|run| usize::from(u16::from_le_bytes([run[1], run[2]]))).sum();
            assert_eq!(squares, 4 * shape.half[0] * shape.half[1], "{key:?}");
        }
    }

    #[test]
    fn a_well_is_round_and_a_house_is_closed() {
        let well = shape(16, 0, None).unwrap();
        for i in 0..16 {
            let way = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 16.0);
            assert!(well.distance(way * 0.9) < 0.3, "{way}");
            let (near, far) = (well.distance(way * 2.0), well.distance(way * 2.6));
            assert!(near > 0.1 && (far - near - 0.6).abs() < 0.25, "{way}: {near} {far}");
        }
        let house = shape(0, 1, None).unwrap();
        for x in -4..=4 {
            for z in -3..=3 {
                assert!(house.distance(Vec2::new(x as f32, z as f32) * 0.35) <= 0.0, "nobody walks about inside");
            }
        }
        assert!(house.distance(Vec2::new(30.0, 0.0)) > 2.5);
    }
}
