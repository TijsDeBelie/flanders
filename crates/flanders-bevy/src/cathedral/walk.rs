//! The cathedral on foot: the steps of its stair, and what stands in the way on its platform and round it.

use bevy::prelude::*;
use game_core::{HOLY_TERRACES, holy_ground};

use super::{AISLE, APSE, BASTION, CROSSING, FRONT, NAVE, STAIR, STEPS, TERRACES};
use crate::barriers::{Barriers, Cuts};

/// How high the ground lies under a place, from the platform, in the cathedral's own axes.
pub(super) fn ground(at: Vec2) -> f32 {
    holy_ground(at.x, at.y) - HOLY_TERRACES[0].1
}

/// What walks and halts somebody round the cathedral of this world.
#[derive(Resource)]
pub(crate) struct CathedralWalk {
    /// Its middle, in the scene.
    middle: Vec3,
    pub walls: Barriers,
}

impl CathedralWalk {
    pub(super) fn new(middle: Vec3, cuts: &Cuts) -> Self {
        let at = middle.xz();
        let mut walls = cuts.walls(at);
        let mut ring = |far: f32, from: f32, to: f32, thick: f32| {
            let count = ((to - from) * far / 3.0).ceil();
            let on = |k: f32| at + Vec2::from_angle(from + (to - from) * k / count) * far;
            for k in 0..count as usize {
                walls.wall(on(k as f32), on(k as f32 + 1.0), thick);
            }
        };
        let round = std::f32::consts::TAU;
        // the wall under the platform and those under the terraces lean back: they halt who stands at their foot, and who
        // stands at the edge above
        ring(BASTION.0 - 0.6, 0.165, round - 0.165, 0.3);
        ring(BASTION.1 - 0.1, 0.165, round - 0.165, 0.5);
        for (_, [foot, top], [from, to]) in TERRACES {
            ring(foot - 0.4, to, from + round, 0.4);
            ring(top, to, from + round, 0.4);
        }
        for (_, [foot, top], ends) in TERRACES {
            for end in ends {
                walls.wall(at + Vec2::from_angle(end) * top, at + Vec2::from_angle(end) * foot, 0.3);
            }
        }
        // nobody gets into the church, the walk of the canons and their house
        let mut solid = |x: (f32, f32), z: (f32, f32)| {
            let (low, high) = (Vec2::new(x.0, z.0), Vec2::new(x.1, z.1));
            walls.solid(at + low.midpoint(high), (high - low) * 0.5);
        };
        solid((APSE, FRONT), (-AISLE, AISLE));
        solid(CROSSING, (-21.0, 21.0));
        solid((APSE - AISLE + 2.0, APSE), (-NAVE, NAVE));
        solid((2.5, 21.5), (17.5, 36.5));
        solid((4.5, 15.5), (-32.0, -AISLE));
        Self { middle, walls }
    }

    /// The cathedral with all its walls.
    #[cfg(test)]
    pub(crate) fn whole(middle: Vec3) -> Self {
        let mut cuts = Cuts::default();
        super::build(true).parts.iter().for_each(|shape| cuts.add(shape, ground));
        cuts.fill();
        Self::new(middle, &cuts)
    }

    /// The height of the stair or the pavement at a place in the scene.
    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        let at = at - self.middle.xz();
        let (x0, x1, half, drop) = STAIR;
        if !(FRONT + 0.5..=x1).contains(&at.x) || at.y.abs() > if at.x > x0 { half } else { NAVE + 5.0 } {
            return None;
        }
        let up = ((at.x - x0) / (x1 - x0) * STEPS as f32).floor().max(0.0) / STEPS as f32;
        Some(self.middle.y + 0.06 - drop * up)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn the_stair_leads_to_the_doors_and_nobody_climbs_the_walls() {
        let walk = CathedralWalk::whole(Vec3::ZERO);
        // everywhere one gets to from the upper street before the stair
        const STEP: f32 = 0.25;
        let height = |at: Vec2| walk.floor(at).map_or(ground(at), |floor| floor.max(ground(at)));
        let start = (Vec2::new(74.0, 0.0) / STEP).as_ivec2();
        let (mut seen, mut left) = (HashSet::from([start]), vec![start]);
        while let Some(from) = left.pop() {
            let here = from.as_vec2() * STEP;
            for next in [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y].map(|way| from + way) {
                let at = next.as_vec2() * STEP;
                if at.length() < 84.0 && height(at) < height(here) + 0.48 + STEP * 3.0 && !walk.walls.block(at, 0.3) && seen.insert(next) {
                    left.push(next);
                }
            }
        }
        let reached = |x: f32, z: f32| seen.contains(&(Vec2::new(x, z) / STEP).round().as_ivec2());
        assert!(reached(60.0, 0.0), "the stair");
        assert!(reached(38.0, 0.0) && reached(45.0, 20.0), "the square before the doors");
        assert!(reached(-48.0, 0.0) && reached(0.0, 45.0) && reached(0.0, -45.0), "all round the church");
        assert!(reached(-75.0, 0.0), "the street behind it");
        for (x, z) in [(0.0, 0.0), (-13.0, 15.0), (12.0, 27.0), (10.0, -26.0), (31.0, 9.0), (-38.0, 0.0)] {
            assert!(!reached(x, z), "nobody walks through the walls to {x} {z}");
        }
        // (and only by the stair)
        for k in 0..360 {
            let way = Vec2::from_angle((k as f32).to_radians());
            let on_wall = reached((way * 56.0).x, (way * 56.0).y);
            assert!(!on_wall || way.x > 0.98, "on the wall at {k}");
        }
    }

    #[test]
    fn the_feet_follow_the_steps() {
        let walk = CathedralWalk::new(Vec3::ZERO, &Cuts::default());
        let stair = |x: f32| walk.floor(Vec2::new(x, 0.0)).unwrap();
        assert!((stair(45.0) - 0.06).abs() < 0.01 && (stair(68.9) + 14.0).abs() < 0.5);
        for k in 0..1790 {
            let x = 51.0 + k as f32 * 0.01;
            let over = stair(x) - ground(Vec2::new(x, 0.0));
            assert!((0.0..0.45).contains(&over), "{over} over the ground at {x}");
            assert!(stair(x) - stair(x + 0.05) < 0.4);
        }
    }
}
