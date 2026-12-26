//! What animals cannot walk through: walls, gates, towers and buildings, on a grid so that it is
//! quickly asked what stands at a place. In the scene's own coordinates.

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;
use game_core::World;

/// The size of the grid's squares, and the most room somebody asks for.
const SQUARE: f32 = 8.0;
const MOST_ROOM: f32 = 2.5;

#[derive(Clone, Copy)]
enum Barrier {
    /// A building: its middle, how it is turned, and half its width and depth.
    Block(Vec2, f32, Vec2),
    /// A piece of wall, a tower or the doors of a gate: from here to there, half as thick as this.
    Wall(Vec2, Vec2, f32),
}

impl Barrier {
    fn distance(self, at: Vec2) -> f32 {
        match self {
            Self::Block(middle, turn, half) => {
                let out = Vec2::from_angle(turn).rotate(at - middle).abs() - half;
                out.max(Vec2::ZERO).length() + out.max_element().min(0.0)
            }
            Self::Wall(a, b, thick) => {
                let along = b - a;
                let share = ((at - a).dot(along) / along.length_squared().max(1e-5)).clamp(0.0, 1.0);
                at.distance(a + along * share) - thick
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Barriers {
    squares: HashMap<IVec2, Vec<Barrier>>,
}

fn square(at: Vec2) -> IVec2 {
    (at / SQUARE).floor().as_ivec2()
}

impl Barriers {
    fn add(&mut self, barrier: Barrier) {
        let (low, high) = match barrier {
            Barrier::Block(middle, _, half) => {
                let far = Vec2::splat(half.length());
                (middle - far, middle + far)
            }
            Barrier::Wall(a, b, thick) => (a.min(b) - thick, a.max(b) + thick),
        };
        let (low, high) = (square(low - MOST_ROOM), square(high + MOST_ROOM));
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                self.squares.entry(IVec2::new(x, y)).or_default().push(barrier);
            }
        }
    }

    pub(crate) fn wall(&mut self, a: Vec2, b: Vec2, thick: f32) {
        self.add(Barrier::Wall(a, b, thick));
    }

    pub(crate) fn add_houses(&mut self, world: &World, origin: Vec2) {
        for (i, b) in world.buildings_flat().chunks_exact(10).enumerate() {
            let kind = world.planned_kind(i as u32).unwrap_or(b[0] as u8);
            if let Some(half) = crate::close_camera::solid_box(kind, b[1] as u8) {
                let turn = b[4] * std::f32::consts::FRAC_PI_4;
                self.add(Barrier::Block(Vec2::new(b[2], b[3]) - origin, turn, half));
            }
        }
    }

    /// The buildings and walls of a village, its gates shut.
    pub(crate) fn add_village(&mut self, world: &World, origin: Vec2) {
        self.add_houses(world, origin);
        let (walls, doors) = world.wall_geometry();
        for wall in walls {
            self.wall(Vec2::new(wall.ax, wall.ay) - origin, Vec2::new(wall.bx, wall.by) - origin, wall.r);
        }
        for door in doors {
            let (at, along) = (Vec2::new(door.x, door.y) - origin, Vec2::new(door.ux, door.uy) * 2.6);
            self.wall(at - along, at + along, 0.4);
        }
    }

    /// Whether something stands less than `room` from here.
    pub(crate) fn block(&self, at: Vec2, room: f32) -> bool {
        debug_assert!(room <= MOST_ROOM);
        self.squares
            .get(&square(at))
            .is_some_and(|here| here.iter().any(|barrier| barrier.distance(at) < room))
    }

    /// The nearest place with that much room.
    pub(crate) fn free_near(&self, at: Vec2, room: f32) -> Option<Vec2> {
        (0..=24)
            .flat_map(|ring| {
                (0..12).map(move |i| {
                    let angle = (i as f32 + 0.5 * (ring % 2) as f32) * std::f32::consts::TAU / 12.0;
                    at + Vec2::from_angle(angle) * ring as f32 * 1.2
                })
            })
            .find(|&place| !self.block(place, room))
    }

    /// Everywhere within `reach` of here that can be walked to from outside.
    pub(crate) fn open_land(&self, middle: Vec2, reach: f32) -> OpenLand {
        let side = (reach * 2.0) as usize + 1;
        let corner = middle - Vec2::splat(reach);
        let mut open = vec![false; side * side];
        let mut next = VecDeque::new();
        let mut visit = |x: usize, y: usize, next: &mut VecDeque<(usize, usize)>| {
            let at = corner + Vec2::new(x as f32, y as f32);
            if !open[y * side + x] && !self.block(at, 0.5) {
                open[y * side + x] = true;
                next.push_back((x, y));
            }
        };
        for i in 0..side {
            for (x, y) in [(i, 0), (i, side - 1), (0, i), (side - 1, i)] {
                visit(x, y, &mut next);
            }
        }
        while let Some((x, y)) = next.pop_front() {
            if x > 0 {
                visit(x - 1, y, &mut next);
            }
            if y > 0 {
                visit(x, y - 1, &mut next);
            }
            if x + 1 < side {
                visit(x + 1, y, &mut next);
            }
            if y + 1 < side {
                visit(x, y + 1, &mut next);
            }
        }
        OpenLand { corner, side, open }
    }
}

pub(crate) struct OpenLand {
    corner: Vec2,
    side: usize,
    open: Vec<bool>,
}

impl OpenLand {
    pub(crate) fn has(&self, at: Vec2) -> bool {
        let cell = (at - self.corner).round();
        if cell.min_element() < 0.0 || cell.max_element() >= self.side as f32 {
            return true;
        }
        self.open[cell.y as usize * self.side + cell.x as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yard() -> Barriers {
        let mut barriers = Barriers::default();
        let corners = [(-20.0, -20.0), (20.0, -20.0), (20.0, 20.0), (-20.0, 20.0)].map(Vec2::from);
        for i in 0..4 {
            barriers.wall(corners[i], corners[(i + 1) % 4], 0.6);
        }
        barriers.add(Barrier::Block(Vec2::ZERO, std::f32::consts::FRAC_PI_4, Vec2::splat(3.0)));
        barriers
    }

    #[test]
    fn walls_and_buildings_block_and_leave_room_beside_them() {
        let barriers = yard();
        assert!(barriers.block(Vec2::new(20.4, 3.0), 0.0));
        assert!(!barriers.block(Vec2::new(21.5, 3.0), 0.8));
        assert!(barriers.block(Vec2::new(21.5, 3.0), 1.0));
        // a building turned by 45 degrees: its corner points along the axis
        assert!(barriers.block(Vec2::new(4.0, 0.0), 0.0));
        assert!(!barriers.block(Vec2::new(3.0, 3.0), 0.5));
        let free = barriers.free_near(Vec2::ZERO, 0.8).expect("a place beside the building");
        assert!(!barriers.block(free, 0.8) && free.length() < 8.0, "{free}");
    }

    #[test]
    fn land_inside_the_walls_is_not_open() {
        let mut barriers = yard();
        let open = barriers.open_land(Vec2::ZERO, 40.0);
        assert!(!open.has(Vec2::new(10.0, 10.0)) && open.has(Vec2::new(30.0, 0.0)));
        assert!(open.has(Vec2::new(500.0, 0.0)), "beyond what was looked at");
        // without one of the walls it is
        barriers.squares.clear();
        assert!(barriers.open_land(Vec2::ZERO, 40.0).has(Vec2::new(10.0, 10.0)));
    }
}
