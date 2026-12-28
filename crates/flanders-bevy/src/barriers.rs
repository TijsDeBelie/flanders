//! What people and animals cannot walk through: walls, gates, towers and buildings, on a grid so that it is
//! quickly asked what stands at a place. In the scene's own coordinates.

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::prelude::*;
use game_core::World;

use crate::building_shapes::{self, Shape};

/// The size of the grid's squares, and the most room somebody asks for.
const SQUARE: f32 = 8.0;
const MOST_ROOM: f32 = 2.5;

#[derive(Clone, Copy)]
enum Barrier {
    /// A building: its middle, how it is turned, and half its width and depth.
    Block(Vec2, f32, Vec2),
    /// A building as it is drawn: its middle, how it is turned, and how high its foot stands.
    Building(Vec2, f32, f32, &'static Shape),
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
            Self::Building(middle, turn, _, shape) => shape.distance(Vec2::from_angle(turn).rotate(at - middle)),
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
            Barrier::Building(middle, _, _, shape) => {
                let far = Vec2::splat(shape.half().length());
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

    pub(crate) fn solid(&mut self, middle: Vec2, half: Vec2) {
        self.block_of(middle, 0.0, half);
    }

    /// Something turned like a building that is turned by this much.
    pub(crate) fn block_of(&mut self, middle: Vec2, turn: f32, half: Vec2) {
        self.add(Barrier::Block(middle, turn, half));
    }

    pub(crate) fn round(&mut self, middle: Vec2, radius: f32) {
        self.wall(middle, middle, radius);
    }

    /// A building as it is drawn, its foot at this height.
    pub(crate) fn building(&mut self, middle: Vec2, turn: f32, foot: f32, shape: &'static Shape) {
        self.add(Barrier::Building(middle, turn, foot, shape));
    }

    /// All that stands in the other within `reach` of here as well.
    pub(crate) fn join(&mut self, other: &Self, middle: Vec2, reach: f32) {
        let (low, high) = (square(middle - reach), square(middle + reach));
        for (at, here) in &other.squares {
            if at.cmpge(low).all() && at.cmple(high).all() {
                self.squares.entry(*at).or_default().extend(here);
            }
        }
    }

    /// The buildings of a village as they are drawn, with their yards, posts and steps.
    pub(crate) fn add_buildings(&mut self, world: &World, origin: Vec2) {
        let options = world.options_flat();
        for (i, b) in world.buildings_flat().chunks_exact(10).enumerate() {
            let (kind, tier) = (b[0] as u8, b[1] as u8);
            if kind == 15 && world.is_great_place() {
                continue; // (the cathedral, the toll house, the thieves' tower and the mercenaries' keep have walls of their own)
            }
            let (middle, turn) = (Vec2::new(b[2], b[3]) - origin, b[4] * std::f32::consts::FRAC_PI_4);
            if kind == game_core::SITE {
                let planned = world.planned_kind(i as u32).unwrap_or(kind);
                if let Some(half) = crate::close_camera::solid_box(planned, tier) {
                    self.add(Barrier::Block(middle, turn, half));
                }
                continue;
            }
            if matches!(kind, game_core::PRISON | game_core::WEAVER | game_core::CLOTH_HALL) {
                let solid = if kind == game_core::PRISON { crate::prison::solid(tier) } else { crate::cloth_hall::solid(kind, tier) };
                for (at, half) in solid {
                    self.add(Barrier::Block(middle + Vec2::from_angle(-turn).rotate(at), turn, half));
                }
                continue;
            }
            let bought = (0..8).filter(|bit| options[i] & (1 << bit) != 0).map(Some);
            for shape in std::iter::once(None).chain(bought).filter_map(|option| building_shapes::shape(kind, tier, option)) {
                self.add(Barrier::Building(middle, turn, b[5], shape));
            }
        }
    }

    /// How high the pavement or the step of a building lies here.
    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        let here = self.squares.get(&square(at))?.iter();
        here.filter_map(|barrier| {
            let Barrier::Building(middle, turn, foot, shape) = barrier else { return None };
            let up = shape.floor(Vec2::from_angle(*turn).rotate(at - middle));
            (up > 0.0).then_some(foot + up)
        })
        .reduce(f32::max)
    }

    /// The solid middles of the buildings, for who keeps clear of all that belongs to them.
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

/// What stands in the land by itself: ore rocks and the hills of mines, wild places, and what the faithful put up beside
/// the boundary stones.
#[derive(Resource, Default)]
pub(crate) struct Standing {
    pub rocks: Barriers,
    pub wild: Barriers,
    pub holy: Barriers,
    /// The tower and the ring wall of the thieves' den, and its gallery.
    pub den: crate::thieves_den::DenWalk,
    /// The walls, towers and stairs of the mercenaries' fortress.
    pub fort: crate::mercenary_fort::FortWalk,
    /// The stalls and the platform of the Great Fair.
    pub fair: crate::great_fair::FairWalk,
    /// Counts the changes.
    pub changes: u32,
}

impl Standing {
    fn all(&self) -> [&Barriers; 6] {
        [&self.rocks, &self.wild, &self.holy, &self.den.walls, &self.fort.walls, &self.fair.walls]
    }

    pub(crate) fn block(&self, at: Vec2, room: f32) -> bool {
        self.all().into_iter().any(|barriers| barriers.block(at, room))
    }

    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        [self.holy.floor(at), self.den.floor(at), self.fort.floor(at), self.fair.floor(at)].into_iter().flatten().reduce(f32::max)
    }

    /// Adds what stands within `reach` of here.
    pub(crate) fn join_to(&self, barriers: &mut Barriers, middle: Vec2, reach: f32) {
        for of in self.all() {
            barriers.join(of, middle, reach);
        }
    }
}

/// The walls of something large that the game itself makes: a cut through it at the height of somebody's knees and of their
/// chest.
#[derive(Default)]
pub(crate) struct Cuts {
    lines: HashSet<[IVec2; 2]>,
    /// What lies within walls all round, as the corners of blocks: nobody gets in there.
    inside: Vec<[Vec2; 2]>,
}

impl Cuts {
    /// Corners closer together than this fall together.
    const GRID: f32 = 20.0;
    /// How thick a wall is taken at least.
    const THIN: f32 = 0.05;

    /// Cuts through this, over the ground as it lies there.
    pub(crate) fn add(&mut self, shape: &crate::masonry::Shape, ground: impl Fn(Vec2) -> f32) {
        self.add_faces(&shape.positions, &shape.indices, ground);
    }

    pub(crate) fn add_faces(&mut self, positions: &[[f32; 3]], indices: &[u32], ground: impl Fn(Vec2) -> f32) {
        for face in indices.chunks_exact(3) {
            let corners = [face[0], face[1], face[2]].map(|k| Vec3::from(positions[k as usize]));
            let ground = ground(((corners[0] + corners[1] + corners[2]) / 3.0).xz());
            for height in [0.55, 1.2] {
                let level = ground + height;
                let mut ends = [0, 1, 2].into_iter().filter_map(|k| {
                    let (a, b) = (corners[k], corners[(k + 1) % 3]);
                    ((a.y < level) != (b.y < level)).then(|| a.lerp(b, (level - a.y) / (b.y - a.y)).xz())
                });
                if let (Some(a), Some(b)) = (ends.next(), ends.next()) {
                    let (a, b) = ((a * Self::GRID).round().as_ivec2(), (b * Self::GRID).round().as_ivec2());
                    self.lines.insert(if (a.x, a.y) < (b.x, b.y) { [a, b] } else { [b, a] });
                }
            }
        }
    }

    /// The walls, for something whose middle stands here.
    pub(crate) fn walls(&self, middle: Vec2) -> Barriers {
        let mut walls = Barriers::default();
        self.put(&mut walls, middle);
        walls
    }

    pub(crate) fn put(&self, walls: &mut Barriers, middle: Vec2) {
        for line in &self.lines {
            let [a, b] = line.map(|at| at.as_vec2() / Self::GRID + middle);
            walls.wall(a, b, Self::THIN);
        }
        for [low, high] in &self.inside {
            walls.solid(middle + low.midpoint(*high), (*high - *low) * 0.5);
        }
    }

    /// Makes solid what has walls all round, once everything has been added. (Somebody who comes down from the air could
    /// find themselves in there.)
    pub(crate) fn fill(&mut self) {
        const CELL: f32 = 0.4;
        let walls = self.walls(Vec2::ZERO);
        let ends = || self.lines.iter().flatten();
        let Some(low) = ends().copied().reduce(IVec2::min) else { return };
        let high = ends().copied().reduce(IVec2::max).unwrap_or(low);
        let corner = low.as_vec2() / Self::GRID - 2.0 * CELL;
        let size = ((high - low).as_vec2() / Self::GRID / CELL).ceil().as_uvec2() + 5;
        let (wide, deep) = (size.x as usize, size.y as usize);
        let place = |x: usize, z: usize| corner + Vec2::new(x as f32, z as f32) * CELL;
        // (whether one stands there, or it was not looked at)
        let mut open = vec![false; wide * deep];
        let mut next = vec![(0_usize, 0_usize)];
        open[0] = true;
        while let Some((x, z)) = next.pop() {
            for (x, z) in [(x + 1, z), (x.wrapping_sub(1), z), (x, z + 1), (x, z.wrapping_sub(1))] {
                if x < wide && z < deep && !open[z * wide + x] && !walls.block(place(x, z), CELL * 0.55) {
                    open[z * wide + x] = true;
                    next.push((x, z));
                }
            }
        }
        let shut = |x: usize, z: usize| !open[z * wide + x] && !walls.block(place(x, z), CELL * 0.55);
        for z in 0..deep {
            let mut x = 0;
            while x < wide {
                let from = x;
                while x < wide && shut(x, z) {
                    x += 1;
                }
                if x > from {
                    self.inside.push([place(from, z) - CELL * 0.5, place(x - 1, z) + CELL * 0.5]);
                }
                x += 1;
            }
        }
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
    fn a_hollow_house_is_solid_and_a_yard_with_a_gate_is_not() {
        let mut cuts = Cuts::default();
        let mut house = |at: Vec2, half: f32, door: f32| {
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, z)| at + Vec2::new(x, z) * half);
            for k in 0..4 {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                let b = if k == 0 { b.move_towards(a, door) } else { b };
                let up = |at: Vec2, y: f32| [at.x, y, at.y];
                cuts.add_faces(&[up(a, 0.0), up(b, 0.0), up(b, 3.0), up(a, 3.0)], &[0, 1, 2, 0, 2, 3], |_| 0.0);
            }
        };
        house(Vec2::ZERO, 5.0, 0.0);
        house(Vec2::new(20.0, 0.0), 5.0, 1.5);
        cuts.fill();
        let walls = cuts.walls(Vec2::new(100.0, 0.0));
        assert!(walls.block(Vec2::new(100.0, 0.0), 0.0) && walls.block(Vec2::new(97.0, 3.0), 0.0));
        assert!(!walls.block(Vec2::new(120.0, 0.0), 0.3) && !walls.block(Vec2::new(110.0, 0.0), 0.3));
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
