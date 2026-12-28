//! The Great Harbour on foot: how high its pavements lie, and what stands in the way. The walls come from the harbour as it is
//! drawn: a cut through everything at the height of somebody's knees and of their chest.

use std::collections::HashSet;

use bevy::prelude::*;
use game_core::harbour_ground::{DOCK, NORTH_MOLE, SLIP, SOUTH_MOLE, TOP, WIDE};

use super::{BROAD, FACE, PIER, QUAY, STEP, STEPS, WATER, bridge_top, points};
use crate::{barriers::Barriers, masonry::Shape};

/// How thick a wall is taken at least, and how close to the edge of a pavement one can stand.
const THIN: f32 = 0.05;
const EDGE: f32 = 0.35;
/// The bridge over the dock: between its parapets, and half its length.
const SPAN: (f32, f32) = (5.05, 10.95);
const HALF: f32 = 20.9;

/// The pavement at a place in the harbour's own axes; None where the ground itself is walked on.
fn pavement(at: Vec2) -> Option<f32> {
    let (e, n) = (at.x, at.y);
    if (SPAN.0..=SPAN.1).contains(&e) && n.abs() <= HALF {
        return Some(bridge_top(n));
    }
    let root = |line: &[(f32, f32)]| (n - points(line)[0].y).abs() < BROAD - 1.0;
    let up = ((e - FACE) / STEP.0) as usize;
    if e >= FACE && up < STEPS && (root(&NORTH_MOLE) || root(&SOUTH_MOLE)) {
        return Some(QUAY + 0.05 + (STEPS - up) as f32 * STEP.1);
    }
    let dock = n.abs() < WATER + EDGE;
    let slip = (n - SLIP.0).abs() < SLIP.1 - 1.8 + EDGE;
    if n.abs() < WIDE - 6.0 && ((FACE + EDGE..=3.0).contains(&e) && !dock && !slip || (FACE + EDGE..=DOCK.1).contains(&e) && !dock && n.abs() <= 11.4) {
        return Some(QUAY);
    }
    let on_mole = |line: &[(f32, f32)]| {
        line.windows(2).any(|leg| {
            let (a, b) = (Vec2::from(leg[0]), Vec2::from(leg[1]));
            let share = ((at - a).dot(b - a) / a.distance_squared(b)).clamp(0.0, 1.0);
            at.distance(a.lerp(b, share)) < BROAD - EDGE
        })
    };
    (e < FACE && (on_mole(&NORTH_MOLE) || on_mole(&SOUTH_MOLE))).then_some(PIER)
}

/// What walks and halts somebody in the harbour of this world.
#[derive(Resource)]
pub(crate) struct HarbourWalk {
    /// The middle of the quay, in the scene.
    pub quay: Vec2,
    pub walls: Barriers,
}

impl HarbourWalk {
    pub(super) fn new(quay: Vec2, cuts: Vec<[Vec2; 2]>) -> Self {
        let mut walls = Barriers::default();
        for [a, b] in cuts {
            walls.wall(a + quay, b + quay, THIN);
        }
        for e in [SPAN.0 - 0.2, SPAN.1 + 0.2] {
            walls.wall(quay + Vec2::new(e, -HALF + 0.5), quay + Vec2::new(e, HALF - 0.5), 0.2);
        }
        Self { quay, walls }
    }

    /// Pavements without anything on them.
    #[cfg(test)]
    pub(crate) fn for_test(quay: Vec2) -> Self {
        Self { quay, walls: Barriers::default() }
    }

    /// The height of the pavement at a place in the scene.
    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        pavement(at - self.quay)
    }
}

/// Where this shape is cut at two heights over the ground there, in the harbour's own axes.
pub(super) fn cut(shape: &Shape, cuts: &mut HashSet<[IVec2; 2]>) {
    const GRID: f32 = 20.0;
    for face in shape.indices.chunks_exact(3) {
        let corners = [face[0], face[1], face[2]].map(|k| Vec3::from(shape.positions[k as usize]));
        let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
        let ground = pavement(middle.xz()).unwrap_or(if middle.x < FACE { PIER } else { TOP });
        for height in [0.55, 1.2] {
            let level = ground + height;
            let mut ends = [0, 1, 2].into_iter().filter_map(|k| {
                let (a, b) = (corners[k], corners[(k + 1) % 3]);
                ((a.y < level) != (b.y < level)).then(|| a.lerp(b, (level - a.y) / (b.y - a.y)).xz())
            });
            if let (Some(a), Some(b)) = (ends.next(), ends.next()) {
                let (a, b) = ((a * GRID).round().as_ivec2(), (b * GRID).round().as_ivec2());
                cuts.insert(if (a.x, a.y) < (b.x, b.y) { [a, b] } else { [b, a] });
            }
        }
    }
}

/// The cuts as lines.
pub(super) fn lines(cuts: HashSet<[IVec2; 2]>) -> Vec<[Vec2; 2]> {
    cuts.into_iter().map(|line| line.map(|at| at.as_vec2() / 20.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn harbour() -> HarbourWalk {
        let mut cuts = HashSet::new();
        for part in super::super::PARTS {
            let mut b = super::super::Build::new(true);
            part.3(&mut b);
            b.parts.iter().for_each(|shape| cut(shape, &mut cuts));
        }
        HarbourWalk::new(Vec2::ZERO, lines(cuts))
    }

    /// Whether one can walk between these two places over the pavements of the quay and the bridge.
    fn way(harbour: &HarbourWalk, from: Vec2, to: Vec2) -> bool {
        const STEP: f32 = 0.4;
        let square = |at: Vec2| (at / STEP).round().as_ivec2();
        let free = |at: IVec2| {
            let at = at.as_vec2() * STEP;
            let dry = at.x > 3.0 && at.y.abs() > WATER + 0.5 || harbour.floor(at).is_some();
            dry && at.x < 16.0 && at.y.abs() < 180.0 && !harbour.walls.block(at, 0.3)
        };
        let (goal, mut seen, mut left) = (square(to), HashSet::from([square(from)]), vec![square(from)]);
        while let Some(at) = left.pop() {
            if at == goal {
                return true;
            }
            for next in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y].map(|way| at + way) {
                if free(next) && seen.insert(next) {
                    left.push(next);
                }
            }
        }
        false
    }

    #[test]
    fn one_can_walk_all_along_the_quay_and_over_the_bridge() {
        let harbour = harbour();
        // (from the ship at the north end to where ships put in, and to the cog in the south)
        for (from, to) in [(-150.0, -56.0), (-56.0, 84.0), (84.0, 130.0)] {
            assert!(way(&harbour, Vec2::new(4.4, from), Vec2::new(4.4, to)), "from {from} to {to}");
        }
    }

    #[test]
    fn nobody_walks_through_the_warehouses_or_off_the_bridge() {
        let harbour = harbour();
        assert!(harbour.floor(Vec2::new(8.0, 0.0)).is_some_and(|top| top > QUAY + 2.0));
        assert!(harbour.floor(Vec2::new(0.0, 0.0)).is_none(), "the water of the dock");
        assert!(harbour.walls.block(Vec2::new(11.2, 0.0), 0.1) && harbour.walls.block(Vec2::new(4.8, 3.0), 0.1));
        // a straight line inland is stopped by a wall somewhere, in every row of warehouses
        let (from, to, front, back) = super::super::STORES;
        let open: Vec<f32> = (0..40)
            .map(|k| from + (to - from) * (k as f32 + 0.5) / 40.0)
            .filter(|&n| !(0..400).any(|k| harbour.walls.block(Vec2::new(front - 2.0 + k as f32 * (back - front + 4.0) / 400.0, n), 0.2)))
            .collect();
        assert!(open.len() < 4, "one walks through the warehouses at {open:?}");
    }
}
