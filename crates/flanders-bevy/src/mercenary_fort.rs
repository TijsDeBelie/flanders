//! The fortress of the free companies on its hill (docs/MERCENARIES.md): five great towers, one for each captain, high walls between them that one can walk along all the way round, a gatehouse
//! and the keep in the middle. In front of each tower lies the yard of his company, and outside the walls stands Dulle Griet, the great red gun. The halls, the stable and the houses at the
//! foot of the hill are ordinary buildings of its own world (game-core's `mercenary_fort.rs`).
//!
//! Built in code like the other great places. The middle of the keep is the middle of everything here, y = 0 is the level hilltop, and angles go round from the gate.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use bevy::prelude::*;
use game_core::{FORT_TOWER, FORT_TOWERS, FORT_WALLS, mercenaries::{BOAR, CAPTAINS, FERRAN, GENOA, GRIET, WHITE}};

use crate::{
    barriers::{Barriers, Cuts},
    great_harbour::{DEAL, OAK, WORN, facing},
    great_place::{Forms, Part, Raising, make},
    masonry::{self, AGED, Build, Of, PALE, PLAIN, TRIM},
    scene::WorldScene,
    session::Session,
};

pub(crate) mod arms;
pub(crate) mod companies;
mod hired;
pub(crate) mod yards;

const SIGHT: f32 = 1500.0;
const NEAR: f32 = 230.0;

/// How high the walk on the walls lies, how far the faces of a wall are from its middle (inside, outside), and how far the walk reaches.
const WALK: f32 = 7.8;
const FACES: (f32, f32) = (-1.4, 1.3);
const PATH: (f32, f32) = (-1.28, 0.92);
/// Half a wall: from its middle to that of a tower, and to where it meets the tower.
const HALF: f32 = 24.69;
const MEETS: f32 = 18.34;
/// The gatehouse: half its width, how far out it stands, how wide and high its passage is.
const HOUSE: f32 = 4.4;
const FRONT: f32 = 4.2;
const PASSAGE: (f32, f32) = (2.2, 2.7);
const FLANKS: (f32, f32, f32) = (5.9, 4.3, 2.9);

/// The towers: in how many parts they go round, how wide the room at the height of the walk is and where its ceiling is, and how high each tower is.
const SIDES: usize = 20;
const ROOM: f32 = 4.9;
const CEILING: f32 = 11.8;
const DOOR: f32 = 2.35;
pub(crate) const HIGH: [f32; CAPTAINS] = [18.5, 16.5, 20.0, 17.5, 19.0];
/// The parts of a tower where the walls meet it, and the one that looks at the yard.
const DOORS: [usize; 2] = [7, 13];
const YARD: usize = 10;

/// The keep: half its width, and how high it is.
const KEEP: f32 = 7.4;
const KEEP_HIGH: f32 = 24.0;
/// How far out the yards lie, and the great red gun.
pub(crate) const YARDS: f32 = 26.0;
pub(crate) const GUN: f32 = 49.0;

const DARK: [f32; 3] = [0.55, 0.52, 0.5];
const RED: [f32; 3] = [0.42, 0.05, 0.04];
const OLD_GOLD: [f32; 3] = [0.80, 0.55, 0.16];

/// Places in the fortress, told by the angle from the gate.
#[derive(Clone, Copy)]
pub(crate) struct Ground {
    pub gate: f32,
}

impl Ground {
    fn out(self, a: f32) -> Vec3 {
        let a = self.gate + a;
        Vec3::new(a.cos(), 0.0, a.sin())
    }

    /// A place that looks outwards: x along the wall, y up, z out.
    pub(crate) fn on(self, a: f32, far: f32, y: f32) -> Transform {
        facing(self.out(a) * far + Vec3::Y * y, self.out(a))
    }

    /// The middle of wall `k`; the gate is in wall 0.
    fn wall(self, k: usize) -> Transform {
        self.on(k as f32 * TAU / 5.0, FORT_WALLS, 0.0)
    }

    fn tower_angle(k: usize) -> f32 {
        (k as f32 + 0.5) * TAU / 5.0
    }

    /// The middle of the tower of captain `k`.
    pub(crate) fn tower(self, k: usize) -> Transform {
        self.on(Self::tower_angle(k), FORT_TOWERS, 0.0)
    }

    /// The middle of the yard of company `k`.
    pub(crate) fn yard(self, k: usize) -> Transform {
        self.on(Self::tower_angle(k), YARDS, 0.0)
    }

    pub(crate) fn gun(self) -> Transform {
        self.on(Self::tower_angle(GRIET), GUN, 0.0)
    }

    fn keep(self) -> Transform {
        self.on(0.0, 0.0, 0.0)
    }

    /// The stairs: two up to the walk, one on either side of the gate, and the one up to the door of the keep.
    fn flights(self) -> [Flight; 3] {
        let up = |way| Flight { at: self.wall(0), from: 4.7, way, steps: 26, run: 0.43, across: (-3.05, FACES.0), landing: MEETS - UP };
        [up(1.0), up(-1.0), Flight { at: self.keep(), from: -4.6, way: 1.0, steps: 14, run: 0.5, across: (KEEP, KEEP + 2.0), landing: 2.6 }]
    }
}

const RISE: f32 = 0.3;
/// How far from the gate the stairs reach the walk.
const UP: f32 = 4.7 + 26.0 * 0.43;

/// A stair of stone along a wall.
#[derive(Clone, Copy)]
struct Flight {
    at: Transform,
    /// Where along the wall it begins (told in the direction in which it goes up), and which way that is.
    from: f32,
    way: f32,
    steps: usize,
    run: f32,
    /// From where to where it goes in z.
    across: (f32, f32),
    /// How long the landing at its upper end is.
    landing: f32,
}

impl Flight {
    fn top(&self) -> f32 {
        self.steps as f32 * RISE
    }

    fn end(&self) -> f32 {
        self.from + self.steps as f32 * self.run
    }

    /// How high one stands on it here.
    fn height(&self, at: Vec2) -> Option<f32> {
        let p = back(&self.at, at);
        let x = p.x * self.way - self.from;
        if !(self.across.0..=self.across.1).contains(&p.y) || !(0.0..=self.end() - self.from + self.landing).contains(&x) {
            return None;
        }
        Some(((x / self.run).floor() + 1.0).min(self.steps as f32) * RISE)
    }

    fn block(&self, b: &mut Build, of: Of, (x0, x1): (f32, f32), (y0, y1): (f32, f32), (z0, z1): (f32, f32), tint: [f32; 3]) {
        let (a, c) = (x0 * self.way, x1 * self.way);
        b.block(of, self.at, Vec3::new(a.min(c), y0, z0), Vec3::new(a.max(c), y1, z1), tint);
    }

    fn build(&self, b: &mut Build) {
        let (every, steps) = if b.fine { (1, self.steps) } else { (5, self.steps.div_ceil(5)) };
        for k in 0..steps {
            let (from, to) = (k * every, ((k + 1) * every).min(self.steps));
            let x = |n: usize| self.from + n as f32 * self.run;
            self.block(b, Of::Stone, (x(from), x(to)), (-0.6, to as f32 * RISE), self.across, AGED);
        }
        self.block(b, Of::Stone, (self.end(), self.end() + self.landing), (-0.6, self.top()), self.across, AGED);
        // a rail on the open side
        let z = if self.across.0 < 0.0 { self.across.0 + 0.1 } else { self.across.1 - 0.1 };
        let p = |x: f32, y: f32| self.at.transform_point(Vec3::new(x * self.way, y, z));
        let (low, high, last) = (self.from + 0.2, self.end(), self.end() + self.landing - 0.1);
        for up in if b.fine { vec![0.55, 1.05] } else { vec![1.0] } {
            b.beam(Of::Wood, p(low, RISE + up), p(high, self.top() + up), (0.09, 0.13), OAK);
            b.beam(Of::Wood, p(high, self.top() + up), p(last, self.top() + up), (0.09, 0.13), OAK);
        }
        if b.fine {
            for k in 0..=6 {
                let t = k as f32 / 6.0;
                let (x, y) = (low + (high - low) * t, RISE + (self.top() - RISE) * t);
                b.beam(Of::Wood, p(x, y - 0.2), p(x, y + 1.12), (0.12, 0.12), OAK);
            }
            b.beam(Of::Wood, p(last, self.top()), p(last, self.top() + 1.12), (0.12, 0.12), OAK);
        }
    }

    /// Nobody steps off its open side, off the end of its landing, or walks into it from there.
    fn bar(&self, walls: &mut Barriers, middle: Vec2) {
        let z = if self.across.0 < 0.0 { self.across.0 } else { self.across.1 };
        let inner = if self.across.0 < 0.0 { self.across.1 } else { self.across.0 };
        let p = |x: f32, z: f32| middle + self.at.transform_point(Vec3::new(x * self.way, 0.0, z)).xz();
        let end = self.end() + self.landing;
        walls.wall(p(self.from + self.run, z), p(end, z), 0.05);
        walls.wall(p(end, z), p(end, inner), 0.05);
    }
}

/// A place told from this frame, as x and z.
fn back(frame: &Transform, at: Vec2) -> Vec2 {
    (frame.rotation.inverse() * (Vec3::new(at.x, 0.0, at.y) - frame.translation)).xz()
}

/// How high one stands here, on the walk, in a tower or on a stair; nothing for the ground.
fn floor(ground: Ground, at: Vec2) -> Option<f32> {
    let far = at.length();
    if far > FORT_TOWERS + FORT_TOWER + 1.0 {
        return None;
    }
    if let Some(y) = ground.flights().iter().filter_map(|flight| flight.height(at)).reduce(f32::max) {
        return Some(y);
    }
    let walk = (0..CAPTAINS).any(|k| {
        let on = back(&ground.wall(k), at);
        let along = on.x.abs() <= HALF && (k > 0 || on.x.abs() > HOUSE);
        (along && (PATH.0 - 0.13..=PATH.1 + 0.13).contains(&on.y)) || ground.tower(k).translation.xz().distance(at) < FORT_TOWER + 0.05
    });
    walk.then_some(WALK)
}

/// A round thing from here to there, thicker or thinner towards its end, closed at both ends.
pub(crate) fn pipe(b: &mut Build, of: Of, from: Vec3, to: Vec3, (r0, r1): (f32, f32), sides: usize, tint: [f32; 3]) {
    let along = (to - from).normalize_or(Vec3::X);
    let side = along.cross(if along.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).normalize();
    let up = side.cross(along);
    let way = |k: usize| {
        let a = (k as f32 + 0.5) * TAU / sides as f32;
        side * a.cos() + up * a.sin()
    };
    for k in 0..sides {
        let (a, c) = (way(k), way(k + 1));
        b.face(of, &[from + a * r0, from + c * r0, to + c * r1, to + a * r1], a + c + along * ((r0 - r1) / from.distance(to)), tint);
    }
    for (at, r, out) in [(from, r0, -along), (to, r1, along)] {
        if r > 0.03 {
            let rim: Vec<Vec3> = (0..sides).map(|k| at + way(k) * r).collect();
            b.face(of, &rim, out, tint);
        }
    }
}

/// The wall of a round room with its doors and windows. `holes`: in which part, and from where to where up.
fn round_room(b: &mut Build, at: Vec3, turn: f32, (outer, inner): (f32, f32), (y0, y1): (f32, f32), holes: &[(usize, f32, f32)]) {
    let step = TAU / SIDES as f32;
    for j in 0..SIDES {
        let (a0, a1) = (turn + (j as f32 - 0.5) * step, turn + (j as f32 + 0.5) * step);
        let p = |a: f32, r: f32, y: f32| at + Vec3::new(a.cos() * r, y, a.sin() * r);
        let middle = (a0 + a1) * 0.5;
        let out = Vec3::new(middle.cos(), 0.0, middle.sin());
        let hole = holes.iter().find(|hole| hole.0 == j).map(|hole| (hole.1, hole.2));
        let bands = match hole {
            Some((low, high)) => vec![(y0, low), (high, y1)],
            None => vec![(y0, y1)],
        };
        for (low, high) in bands.into_iter().filter(|(low, high)| high - low > 0.01) {
            b.drum(Of::Rough, at, (outer, outer), (low, high), (1, a0, a1), AGED);
            b.face(Of::Rough, &[p(a0, inner, low), p(a1, inner, low), p(a1, inner, high), p(a0, inner, high)], -out, DARK);
        }
        let Some((low, high)) = hole else { continue };
        for (y, up) in [(low, Vec3::Y), (high, Vec3::NEG_Y)] {
            b.face(Of::Stone, &[p(a0, inner, y), p(a1, inner, y), p(a1, outer, y), p(a0, outer, y)], up, AGED);
        }
        for (a, way) in [(a0, 1.0), (a1, -1.0)] {
            let across = Vec3::new(-middle.sin(), 0.0, middle.cos()) * way;
            b.face(Of::Stone, &[p(a, inner, low), p(a, outer, low), p(a, outer, high), p(a, inner, high)], across, AGED);
        }
    }
}

/// A slit for bows, and what is round it.
fn slit(b: &mut Build, at: Transform) {
    b.block(Of::Iron, at, Vec3::new(-0.13, 0.0, -0.4), Vec3::new(0.13, 1.5, 0.03), [0.3; 3]);
    if b.fine {
        b.block(Of::Stone, at, Vec3::new(-0.42, -0.28, -0.4), Vec3::new(0.42, 0.0, 0.1), TRIM);
        b.block(Of::Stone, at, Vec3::new(-0.42, 1.5, -0.4), Vec3::new(0.42, 1.78, 0.1), TRIM);
    }
}

/// How high the foot of the mast on top of each tower is.
pub(crate) fn mast(k: usize) -> f32 {
    HIGH[k] + [0.0, 8.4, 12.6, 0.0, 10.6][k]
}

/// The towers of the captains; each has a top of its own, by which one tells them apart from afar.
fn towers(b: &mut Build, ground: Ground) {
    let r = FORT_TOWER;
    let round = if b.fine { SIDES } else { SIDES / 2 };
    for k in 0..CAPTAINS {
        let place = ground.tower(k);
        let (at, high) = (place.translation, HIGH[k]);
        let turn = ground.gate + Ground::tower_angle(k);
        let step = TAU / SIDES as f32;
        let whole = |sides: usize| (sides, turn - step * 0.5, turn - step * 0.5 + TAU);
        let on = |a: f32, y: f32| facing(at + Vec3::new((turn + a).cos(), 0.0, (turn + a).sin()) * (r * (step * 0.5).cos()) + Vec3::Y * y, Vec3::new((turn + a).cos(), 0.0, (turn + a).sin()));
        b.drum(Of::Rough, at, (r + 1.1, r), (-3.0, 2.8), whole(round), AGED);
        if b.fine {
            b.drum(Of::Rough, at, (r, r), (2.8, WALK), whole(SIDES), AGED);
            let door = (WALK, WALK + DOOR);
            round_room(b, at, turn, (r, ROOM), (WALK, CEILING), &[(DOORS[0], door.0, door.1), (DOORS[1], door.0, door.1), (YARD, WALK + 0.95, WALK + 2.5)]);
            b.floor(Of::Planks, at + Vec3::Y * WALK, ROOM + 0.05, SIDES, WORN);
            let ceiling: Vec<Vec3> = (0..SIDES).map(|j| { let a = j as f32 * step; at + Vec3::new(a.cos() * (ROOM + 0.1), CEILING, a.sin() * (ROOM + 0.1)) }).collect();
            b.face(Of::Planks, &ceiling, Vec3::NEG_Y, WORN);
            for x in [-2.6, 0.0, 2.6f32] {
                let half = (ROOM * ROOM - x * x).sqrt();
                b.beam(Of::Wood, place.transform_point(Vec3::new(x, CEILING - 0.14, -half)), place.transform_point(Vec3::new(x, CEILING - 0.14, half)), (0.3, 0.28), OAK);
            }
        } else {
            b.drum(Of::Rough, at, (r, r), (2.8, CEILING), whole(round), AGED);
        }
        b.drum(Of::Rough, at, (r, r), (CEILING, high - 1.5), whole(round), AGED);
        for (y, out) in [(CEILING + 0.3, 0.14), (2.8, 0.12)] {
            if b.fine {
                b.drum(Of::Stone, at, (r + out, r + out), (y, y + 0.32), whole(SIDES), TRIM);
                b.drum(Of::Stone, at, (r + out, r), (y + 0.32, y + 0.42), whole(SIDES), TRIM);
            }
        }
        // the top stands out on brackets
        b.drum(Of::Rough, at, (r, r + 0.8), (high - 1.5, high - 0.6), whole(round), AGED);
        b.drum(Of::Stone, at, (r + 0.8, r + 0.8), (high - 0.6, high), whole(round), PALE);
        if b.fine {
            for j in 0..SIDES {
                let a = (j as f32 + 0.5) * step;
                b.block(Of::Stone, on(a, high - 1.7), Vec3::new(-0.2, 0.0, -0.3), Vec3::new(0.2, 1.1, 0.62), TRIM);
            }
        }
        b.floor(Of::Stone, at + Vec3::Y * high, r + 0.6, round, AGED);
        b.round_crown(Of::Rough, at + Vec3::Y * high, r + 0.95, round, turn - step * 0.5, AGED);
        for j in 0..7 {
            let a = -1.75 + 3.5 * j as f32 / 6.0;
            slit(b, on(a, if j % 2 == 0 { 3.9 } else { 5.1 }));
            slit(b, on(a * 0.94, if j % 2 == 0 { 8.9 } else { 9.3 }));
        }
        // the captain's own room, over the guard room
        for a in [PI - 0.45, PI, PI + 0.45] {
            b.light(on(a, CEILING + 1.7), 0.9, 1.3);
        }
        top(b, k, ground);
    }
}

fn top(b: &mut Build, k: usize, ground: Ground) {
    let place = ground.tower(k) * Transform::from_xyz(0.0, HIGH[k], 0.0);
    let at = place.translation;
    let sides = if b.fine { 20 } else { 10 };
    let around = |far: f32, n: usize, of: usize| {
        let a = (n as f32 + 0.5) * TAU / of as f32;
        place.transform_point(Vec3::new(a.sin() * far, 0.0, a.cos() * far))
    };
    match k {
        BOAR => {
            // open to the sky: a great basket of fire, and wood for it
            b.drum(Of::Rough, at, (1.5, 1.3), (0.0, 0.9), (8, 0.0, TAU), AGED);
            b.drum(Of::Iron, at, (0.9, 1.35), (0.9, 1.75), (8, 0.0, TAU), PLAIN);
            b.floor(Of::Wood, at + Vec3::Y * 1.6, 1.25, 8, [0.2; 3]);
            for j in 0..if b.fine { 9 } else { 0 } {
                let (x, y) = (-4.4 + 0.42 * (j % 4) as f32, 0.2 + 0.36 * (j / 4) as f32);
                b.beam(Of::Wood, place.transform_point(Vec3::new(x, y, -1.4)), place.transform_point(Vec3::new(x, y, 1.0)), (0.36, 0.34), [WORN, DEAL][j % 2]);
            }
        }
        GENOA => {
            // a roof of tiles on posts, so that no string gets wet
            for j in 0..10 {
                let p = around(6.3, j, 10);
                b.beam(Of::Wood, p, p + Vec3::Y * 2.7, (0.28, 0.28), OAK);
            }
            b.drum(Of::Wood, at, (6.5, 6.5), (2.5, 2.85), (sides, 0.0, TAU), OAK);
            b.cone(Of::Tile, at + Vec3::Y * 2.5, 7.9, 6.0, sides, PLAIN);
            eaves(b, at + Vec3::Y * 2.5, 7.9, sides);
        }
        WHITE => {
            // a second, slender tower on the first, with a point of slate
            b.drum(Of::Stone, at, (4.6, 4.5), (0.0, 5.0), (sides, 0.0, TAU), PALE);
            b.drum(Of::Stone, at, (4.5, 5.0), (5.0, 5.5), (sides, 0.0, TAU), TRIM);
            b.cone(Of::Slate, at + Vec3::Y * 5.4, 5.3, 7.3, sides, PLAIN);
            eaves(b, at + Vec3::Y * 5.4, 5.3, sides);
            for a in 0..5 {
                let a = a as f32 * TAU / 5.0;
                let out = place.rotation * Vec3::new(a.sin(), 0.0, a.cos());
                b.window(facing(at + out * 4.52 + Vec3::Y * 1.3, out), 0.5, 1.5);
            }
        }
        GRIET => {
            // two guns that look out over the walls, and a crane for the stones
            for side in [-1.0f32, 1.0] {
                let gun = place * Transform::from_rotation(Quat::from_rotation_y(side * 0.36));
                let p = |y: f32, z: f32| gun.transform_point(Vec3::new(0.0, y, z));
                pipe(b, Of::Iron, p(1.15, 2.6), p(1.32, 7.9), (0.34, 0.3), 10, PLAIN);
                pipe(b, Of::Iron, p(1.31, 7.6), p(1.33, 8.1), (0.4, 0.4), 10, PLAIN);
                b.beam(Of::Wood, p(0.62, 2.2), p(0.72, 6.3), (0.95, 0.5), OAK);
                if b.fine {
                    for z in [3.1, 5.5] {
                        for x in [-0.62, 0.62] {
                            pipe(b, Of::Wood, gun.transform_point(Vec3::new(x - 0.08, 0.45, z)), gun.transform_point(Vec3::new(x + 0.08, 0.45, z)), (0.45, 0.45), 12, OAK);
                        }
                    }
                }
            }
            let post = place.transform_point(Vec3::new(3.0, 0.0, -2.8));
            let head = post + Vec3::Y * 6.0;
            let tip = head + place.rotation * Vec3::new(4.6, 1.4, -2.6);
            b.beam(Of::Wood, post, head, (0.4, 0.4), OAK);
            b.beam(Of::Wood, head - (tip - head) * 0.35, tip, (0.3, 0.34), OAK);
            b.beam(Of::Wood, post + Vec3::Y * 3.2, head.lerp(tip, 0.55), (0.2, 0.2), OAK);
            b.beam(Of::Wood, tip, tip - Vec3::Y * 9.0, (0.06, 0.06), WORN);
            b.block(Of::Rough, Transform::from_translation(tip - Vec3::Y * 9.9), Vec3::new(-0.5, 0.0, -0.4), Vec3::new(0.5, 0.9, 0.4), AGED);
        }
        _ => {
            // shingles down to the battlements, as on the farms where they come from
            for j in 0..10 {
                let p = around(5.9, j, 10);
                b.beam(Of::Wood, p, p + Vec3::Y * 2.3, (0.3, 0.3), OAK);
            }
            b.cone(Of::Wood, at + Vec3::Y * 2.0, 8.1, 8.8, sides, WORN);
            eaves(b, at + Vec3::Y * 2.0, 8.1, sides);
        }
    }
    let foot = ground.tower(k).translation + Vec3::Y * (mast(k) - 0.4);
    b.beam(Of::Wood, foot, foot + Vec3::Y * 7.4, (0.17, 0.17), OAK);
    b.block(Of::Gold, Transform::from_translation(foot + Vec3::Y * 7.4), Vec3::splat(-0.17), Vec3::splat(0.17), PLAIN);
}

/// The underside of a pointed roof.
fn eaves(b: &mut Build, at: Vec3, radius: f32, sides: usize) {
    let rim: Vec<Vec3> = (0..sides).map(|j| {
        let a = PI / sides as f32 + j as f32 * TAU / sides as f32;
        at + Vec3::new(a.cos() * (radius - 0.02), 0.01, a.sin() * (radius - 0.02))
    }).collect();
    b.face(Of::Planks, &rim, Vec3::NEG_Y, OAK);
}

/// The walls between the towers, with the walk along their top; two of them have a roof over it.
fn walls(b: &mut Build, ground: Ground) {
    for k in 0..CAPTAINS {
        let at = ground.wall(k);
        let runs = if k == 0 { vec![(-MEETS, -HOUSE), (HOUSE, MEETS)] } else { vec![(-MEETS, MEETS)] };
        for (x0, x1) in runs {
            let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
            let way = |x: f32, y: f32, z: f32| at.rotation * Vec3::new(x, y, z);
            let (inside, outside) = FACES;
            let parts = if b.fine { ((x1 - x0) / 6.0).round() as usize } else { 1 };
            for j in 0..parts {
                let x = |j: usize| x0 + (x1 - x0) * j as f32 / parts as f32;
                let (l, r) = (x(j), x(j + 1));
                b.face(Of::Rough, &[p(l, -1.0, inside), p(r, -1.0, inside), p(r, WALK, inside), p(l, WALK, inside)], way(0.0, 0.0, -1.0), AGED);
                b.face(Of::Rough, &[p(l, 2.2, outside), p(r, 2.2, outside), p(r, WALK, outside), p(l, WALK, outside)], way(0.0, 0.0, 1.0), AGED);
                b.face(Of::Rough, &[p(l, -2.0, outside + 1.2), p(r, -2.0, outside + 1.2), p(r, 2.2, outside), p(l, 2.2, outside)], way(0.0, 0.3, 1.0), AGED);
                b.face(Of::Stone, &[p(l, WALK, inside), p(r, WALK, inside), p(r, WALK, outside), p(l, WALK, outside)], Vec3::Y, AGED);
            }
            b.battlements(Of::Rough, at * Transform::from_xyz(0.0, 0.0, 1.12), (x0, x1), WALK, 0.2, AGED);
            let count = ((x1 - x0) / 6.0).round() as usize;
            for j in 0..count {
                let x = x0 + (x1 - x0) * (j as f32 + 0.5) / count as f32;
                slit(b, at * Transform::from_xyz(x, 3.7, outside));
                if j > 0 && k > 0 {
                    let x = x0 + (x1 - x0) * j as f32 / count as f32;
                    b.block(Of::Rough, at, Vec3::new(x - 0.5, -2.0, outside - 0.1), Vec3::new(x + 0.5, 6.0, outside + 0.75), AGED);
                    b.face(Of::Stone, &[p(x - 0.5, 6.0, outside + 0.75), p(x + 0.5, 6.0, outside + 0.75), p(x + 0.5, 6.9, outside), p(x - 0.5, 6.9, outside)], way(0.0, 0.7, 0.5), DARK);
                }
            }
            if b.fine {
                b.block(Of::Stone, at, Vec3::new(x0, WALK - 0.32, inside - 0.16), Vec3::new(x1, WALK - 0.02, inside), TRIM);
            }
            // the rail on the side of the yards; open where a stair comes up
            let (from, to) = if k > 0 { (x0, x1) } else if x0 < 0.0 { (-UP, x1) } else { (x0, UP) };
            let posts = ((to - from) / 2.4).round() as usize;
            for up in if b.fine { vec![0.55, 1.05] } else { vec![1.0] } {
                b.beam(Of::Wood, p(from, WALK + up, PATH.0), p(to, WALK + up, PATH.0), (0.09, 0.13), OAK);
            }
            let roofed = matches!(k, 2 | 3);
            for j in 0..=if b.fine || roofed { posts } else { 0 } {
                let x = from + 0.06 + (to - from - 0.12) * j as f32 / posts as f32;
                let high = if roofed && j % 2 == 0 { 2.75 } else { 1.12 };
                if b.fine || high > 2.0 {
                    b.beam(Of::Wood, p(x, WALK - 0.02, PATH.0), p(x, WALK + high, PATH.0), (0.15, 0.15), OAK);
                }
                if roofed && j % 2 == 0 {
                    b.beam(Of::Wood, p(x, WALK + 1.2, 1.12), p(x, WALK + 2.75, 1.12), (0.18, 0.18), OAK);
                    b.beam(Of::Wood, p(x, WALK + 2.75, -1.6), p(x, WALK + 2.75, 1.4), (0.16, 0.2), OAK);
                }
            }
            if roofed {
                let over = at * Transform::from_xyz(0.0, 0.0, -0.1);
                b.slopes(Of::Tile, over, (x0, x1), 1.6, (WALK + 2.85, WALK + 4.3));
                for z in [-1.95f32, 1.95] {
                    let low = WALK + 2.85 - 0.35 * 1.45 / 1.6;
                    let q = |x: f32, y: f32, z: f32| over.transform_point(Vec3::new(x, y, z));
                    b.face(Of::Planks, &[q(x0, low - 0.02, z), q(x1, low - 0.02, z), q(x1, WALK + 4.27, 0.0), q(x0, WALK + 4.27, 0.0)], way(0.0, -1.0, -z * 0.3), WORN);
                }
            }
        }
    }
}

/// The gatehouse: a deep passage between two round towers, with the sign of the free companies over it.
fn gate(b: &mut Build, ground: Ground) {
    let at = ground.wall(0);
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    let (deep, middle) = (FRONT - FACES.0, (FRONT + FACES.0) * 0.5);
    let line = masonry::arch(PASSAGE.0, PASSAGE.1, if b.fine { 6 } else { 2 });
    b.pierced(Of::Rough, at * Transform::from_xyz(0.0, 0.0, middle), (-HOUSE, HOUSE), 9.4, &line, deep, AGED);
    for z in [FACES.0, FRONT] {
        let out = if z > 0.0 { at } else { at * Transform::from_rotation(Quat::from_rotation_y(PI)) };
        b.band(Of::Stone, out * Transform::from_xyz(0.0, 0.0, z.abs()), PASSAGE, 0.5, (-0.1, 0.16), TRIM);
    }
    b.block(Of::Rough, at, Vec3::new(-HOUSE, 9.4, FACES.0), Vec3::new(HOUSE, 13.4, FRONT), AGED);
    for x in [-HOUSE, HOUSE] {
        b.face(Of::Rough, &[p(x, 0.0, FACES.0), p(x, 0.0, FRONT), p(x, 9.4, FRONT), p(x, 9.4, FACES.0)], at.rotation * Vec3::X * x, AGED);
    }
    // its roof, and under it the place from where things are thrown down
    let roof = at * Transform::from_xyz(0.0, 0.0, middle);
    b.slopes(Of::Slate, roof, (-HOUSE - 0.3, HOUSE + 0.3), deep * 0.5, (13.4, 17.6));
    for x in [-HOUSE, HOUSE] {
        let gable = [(13.4, -deep * 0.5), (13.4, deep * 0.5), (17.6, 0.0)].map(|(y, z)| roof.transform_point(Vec3::new(x, y, z)));
        b.face(Of::Rough, &gable, at.rotation * Vec3::X * x, AGED);
    }
    b.block(Of::Stone, at, Vec3::new(-2.9, 9.8, FRONT), Vec3::new(2.9, 11.6, FRONT + 0.85), PALE);
    b.battlements(Of::Stone, at * Transform::from_xyz(0.0, 0.0, FRONT + 0.6), (-2.9, 2.9), 11.6, 0.25, PALE);
    if b.fine {
        for j in 0..5 {
            let x = -2.6 + 1.3 * j as f32;
            b.block(Of::Stone, at, Vec3::new(x - 0.2, 8.9, FRONT), Vec3::new(x + 0.2, 9.8, FRONT + 0.75), TRIM);
        }
    }
    // the grating hangs ready, and the doors stand open
    let teeth = if b.fine { 9 } else { 0 };
    for j in 0..teeth {
        let x = -1.9 + 3.8 * j as f32 / (teeth - 1) as f32;
        b.beam(Of::Iron, p(x, 3.9, FRONT - 0.7), p(x, 6.6, FRONT - 0.7), (0.08, 0.08), PLAIN);
    }
    for y in [4.25, 4.95, 5.65] {
        b.beam(Of::Iron, p(-2.05, y, FRONT - 0.7), p(2.05, y, FRONT - 0.7), (0.07, 0.07), PLAIN);
    }
    for side in [-1.0f32, 1.0] {
        let (x0, x1) = (side * (PASSAGE.0 - 0.02), side * (PASSAGE.0 - 0.16));
        b.block(Of::Planks, at, Vec3::new(x0.min(x1), 0.05, -0.9), Vec3::new(x0.max(x1), 3.2, 1.25), OAK);
        // the two towers beside it
        let (x, z, r) = FLANKS;
        let foot = p(side * x, 0.0, z);
        let sides = if b.fine { 16 } else { 8 };
        let all = (sides, ground.gate, ground.gate + TAU);
        b.drum(Of::Rough, foot, (r + 0.8, r), (-3.0, 2.4), all, AGED);
        b.drum(Of::Rough, foot, (r, r), (2.4, 13.6), all, AGED);
        b.drum(Of::Stone, foot, (r, r + 0.5), (13.6, 14.2), all, TRIM);
        b.drum(Of::Stone, foot, (r + 0.5, r + 0.5), (14.2, 14.6), all, PALE);
        b.floor(Of::Stone, foot + Vec3::Y * 14.6, r + 0.3, sides, AGED);
        b.round_crown(Of::Rough, foot + Vec3::Y * 14.6, r + 0.65, if b.fine { 12 } else { 8 }, ground.gate, AGED);
        b.drum(Of::Stone, foot, (r - 0.7, r - 0.7), (14.6, 16.4), all, PALE);
        b.cone(Of::Slate, foot + Vec3::Y * 16.3, r - 0.1, 5.2, sides, PLAIN);
        eaves(b, foot + Vec3::Y * 16.3, r - 0.1, sides);
        for (turn, y) in [(0.0, 3.8), (side * 0.9, 5.2), (0.0, 7.6), (side * 0.9, 9.8), (0.0, 11.0)] {
            let out = at.rotation * Vec3::new(f32::sin(turn), 0.0, f32::cos(turn));
            slit(b, facing(foot + out * (r - 0.03) + Vec3::Y * y, out));
        }
        b.cresset(p(side * 3.1, 0.0, 9.4), 1.9);
    }
    swords(b, at * Transform::from_xyz(0.0, 6.9, FRONT + 0.1), 1.35);
}

/// The sign of the free companies: two swords across each other on a red shield.
fn swords(b: &mut Build, at: Transform, size: f32) {
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z) * size);
    let shield = [(-0.75, 1.75), (-0.75, 0.75), (-0.42, 0.25), (0.0, 0.0), (0.42, 0.25), (0.75, 0.75), (0.75, 1.75)];
    let wide = shield.map(|(x, y): (f32, f32)| p(x * 1.1, 0.9 + (y - 0.9) * 1.1, 0.02));
    b.face(Of::Gold, &wide, at.rotation * Vec3::Z, PLAIN);
    b.face(Of::Plaster, &shield.map(|(x, y)| p(x, y, 0.05)), at.rotation * Vec3::Z, RED);
    for side in [-1.0f32, 1.0] {
        let q = |t: f32, z: f32| p(side * (0.5 - 1.0 * t), 0.35 + 1.25 * t, z);
        b.beam(Of::Iron, q(0.2, 0.09), q(1.0, 0.09), (0.05 * size, 0.09 * size), [3.4, 3.4, 3.6]);
        b.beam(Of::Gold, q(0.0, 0.09), q(0.2, 0.09), (0.05 * size, 0.07 * size), PLAIN);
        let (hilt, across) = (q(0.2, 0.1), at.rotation * Vec3::new(1.25, side, 0.0).normalize() * 0.17 * size);
        b.beam(Of::Gold, hilt - across, hilt + across, (0.05 * size, 0.06 * size), PLAIN);
    }
}

/// The keep in the middle.
fn keep(b: &mut Build, ground: Ground) {
    let at = ground.keep();
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    let square = |b: &mut Build, of: Of, (r0, r1): (f32, f32), up: (f32, f32), tint: [f32; 3]| {
        let turn = ground.gate + FRAC_PI_4;
        b.drum(of, Vec3::ZERO, (r0 * std::f32::consts::SQRT_2, r1 * std::f32::consts::SQRT_2), up, (4, turn, turn + TAU), tint);
    };
    square(b, Of::Rough, (KEEP + 0.7, KEEP), (-1.5, 1.6), AGED);
    square(b, Of::Stone, (KEEP, KEEP), (1.6, KEEP_HIGH), AGED);
    for y in [7.9, 15.4] {
        square(b, Of::Stone, (KEEP + 0.2, KEEP + 0.2), (y, y + 0.35), TRIM);
        square(b, Of::Stone, (KEEP + 0.2, KEEP), (y + 0.35, y + 0.5), TRIM);
    }
    square(b, Of::Stone, (KEEP, KEEP + 0.45), (KEEP_HIGH - 0.7, KEEP_HIGH), TRIM);
    b.face(Of::Stone, &[p(-KEEP, KEEP_HIGH, -KEEP), p(KEEP, KEEP_HIGH, -KEEP), p(KEEP, KEEP_HIGH, KEEP), p(-KEEP, KEEP_HIGH, KEEP)], Vec3::Y, AGED);
    for k in 0..4 {
        let side = at * Transform::from_rotation(Quat::from_rotation_y(k as f32 * PI / 2.0)) * Transform::from_xyz(0.0, 0.0, KEEP);
        b.battlements(Of::Stone, side * Transform::from_xyz(0.0, 0.0, 0.15), (-5.4, 5.4), KEEP_HIGH, 0.3, PALE);
        for x in [-2.7, 2.7] {
            b.window(side * Transform::from_xyz(x, 9.3, 0.0), 0.6, 2.0);
            b.window(side * Transform::from_xyz(x, 17.0, 0.0), 0.75, 2.6);
            slit(b, side * Transform::from_xyz(x, 5.1, 0.0));
        }
        if b.fine && k > 0 {
            b.window(side * Transform::from_xyz(0.0, 17.0, 0.0), 0.75, 2.6);
        }
        // a turret on every corner; the stair goes up in the highest
        let (x, z) = [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)][k];
        let (foot, high) = (p(x * (KEEP - 0.25), 0.0, z * (KEEP - 0.25)), if k == 2 { 32.0 } else { 27.0 });
        let sides = if b.fine { 14 } else { 8 };
        let all = (sides, 0.0, TAU);
        b.drum(Of::Rough, foot, (2.6, 2.05), (-1.5, 2.0), all, AGED);
        b.drum(Of::Stone, foot, (2.05, 2.05), (2.0, high), all, AGED);
        b.drum(Of::Stone, foot, (2.05, 2.5), (high, high + 0.5), all, TRIM);
        b.drum(Of::Stone, foot, (2.5, 2.5), (high + 0.5, high + 0.9), all, PALE);
        b.cone(Of::Slate, foot + Vec3::Y * (high + 0.8), 2.75, 6.2, sides, PLAIN);
        eaves(b, foot + Vec3::Y * (high + 0.8), 2.75, sides);
        b.block(Of::Gold, Transform::from_translation(foot + Vec3::Y * (high + 6.8)), Vec3::new(-0.05, 0.0, -0.05), Vec3::new(0.05, 1.5, 0.05), PLAIN);
        let out = at.rotation * Vec3::new(x, 0.0, z).normalize();
        for y in [6.0, 12.5, 19.0, high - 3.0] {
            slit(b, facing(foot + out * 2.03 + Vec3::Y * y, out));
        }
    }
    // the hall of the companies on top, with its steep roof
    b.block(Of::Stone, at, Vec3::new(-4.9, KEEP_HIGH, -3.9), Vec3::new(4.9, KEEP_HIGH + 2.4, 3.9), PALE);
    b.slopes(Of::Slate, at, (-5.2, 5.2), 3.9, (KEEP_HIGH + 2.4, KEEP_HIGH + 9.4));
    for x in [-4.9f32, 4.9] {
        let gable = [(2.4, -3.9), (2.4, 3.9), (9.4, 0.0)].map(|(y, z)| p(x, KEEP_HIGH + y, z));
        b.face(Of::Stone, &gable, at.rotation * Vec3::X * x, PALE);
        b.block(Of::Brick, at, Vec3::new(x * 0.62 - 0.45, KEEP_HIGH + 5.0, -1.9), Vec3::new(x * 0.62 + 0.45, KEEP_HIGH + 11.0, -0.9), PLAIN);
    }
    let mast = p(0.0, KEEP_HIGH + 9.2, 0.0);
    b.beam(Of::Wood, mast, mast + Vec3::Y * 9.0, (0.2, 0.2), OAK);
    let (fly, down) = (at.rotation * Vec3::new(0.8, 0.0, 0.6), Vec3::NEG_Y);
    let hem = [Vec3::ZERO, fly * 6.4 + down * 0.7, fly * 5.0 + down * 1.3, fly * 6.0 + down * 2.1, down * 2.4].map(|v| mast + Vec3::Y * 8.8 + v);
    for out in [fly.cross(Vec3::Y), Vec3::Y.cross(fly)] {
        b.face(Of::Plaster, &hem, out, RED);
    }
    // the great cloth on its front
    let hang = at * Transform::from_xyz(0.0, 0.0, KEEP + 0.24);
    let q = |x: f32, y: f32| hang.transform_point(Vec3::new(x, y, 0.0));
    b.face(Of::Plaster, &[q(-1.25, 8.9), q(0.0, 8.1), q(1.25, 8.9), q(1.25, 15.2), q(-1.25, 15.2)], at.rotation * Vec3::Z, RED);
    for x in [-1.25, 1.09] {
        b.block(Of::Gold, hang, Vec3::new(x, 8.95, 0.0), Vec3::new(x + 0.16, 15.2, 0.03), PLAIN);
    }
    b.beam(Of::Wood, q(-1.6, 15.25), q(1.6, 15.25), (0.14, 0.14), OAK);
    swords(b, hang * Transform::from_xyz(0.0, 10.7, 0.02), 1.3);
    // the door, up the stair, under a small roof of its own
    let door = at * Transform::from_xyz(3.55, ground.flights()[2].top(), KEEP);
    b.pane(Of::Wood, door, (0.72, 1.6), 0.05);
    b.band(Of::Stone, door, (0.72, 1.6), 0.36, (0.0, 0.24), TRIM);
    for y in [0.4, 1.5] {
        b.block(Of::Iron, door, Vec3::new(-0.68, y, 0.05), Vec3::new(0.4, y + 0.1, 0.1), PLAIN);
    }
    for x in [-1.2, 1.2] {
        let post = door.transform_point(Vec3::new(x, 0.0, 1.95));
        b.beam(Of::Wood, post, post + Vec3::Y * 3.0, (0.18, 0.18), OAK);
    }
    let roof = [(-1.6, 3.0, 2.2), (1.6, 3.0, 2.2), (1.6, 4.4, 0.0), (-1.6, 4.4, 0.0)].map(|(x, y, z)| door.transform_point(Vec3::new(x, y, z)));
    b.face(Of::Tile, &roof, at.rotation * Vec3::new(0.0, 1.0, 0.6), PLAIN);
    b.face(Of::Planks, &roof.map(|v| v - Vec3::Y * 0.06), at.rotation * Vec3::new(0.0, -1.0, -0.6), WORN);
}

/// The stairs, by themselves: nobody is stopped by a step.
fn stairs(b: &mut Build, ground: Ground) {
    ground.flights().iter().for_each(|flight| flight.build(b));
}

/// What stands in the guard rooms of the towers.
fn rooms(b: &mut Build, ground: Ground) {
    if !b.fine {
        return;
    }
    for k in 0..CAPTAINS {
        let at = ground.tower(k) * Transform::from_xyz(0.0, WALK, 0.0);
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        // a table with a jug, a bench, spears along the wall and a chest
        b.block(Of::Planks, at, Vec3::new(-1.0, 0.72, 1.7), Vec3::new(1.0, 0.8, 2.6), DEAL);
        for (x, z) in [(-0.85, 1.85), (0.85, 1.85), (0.85, 2.45), (-0.85, 2.45)] {
            b.beam(Of::Wood, p(x, 0.0, z), p(x, 0.74, z), (0.1, 0.1), OAK);
        }
        b.block(Of::Planks, at, Vec3::new(-0.9, 0.4, 3.0), Vec3::new(0.9, 0.48, 3.35), OAK);
        for x in [-0.7, 0.7] {
            b.beam(Of::Wood, p(x, 0.0, 3.17), p(x, 0.42, 3.17), (0.1, 0.24), OAK);
        }
        b.drum(Of::Brick, p(0.35, 0.8, 2.1), (0.11, 0.13), (0.0, 0.24), (7, 0.0, TAU), PLAIN);
        for j in 0..3 {
            b.drum(Of::Wood, p(-0.6 + 0.3 * j as f32, 0.8, 2.0 + 0.14 * (j % 2) as f32), (0.05, 0.06), (0.0, 0.11), (6, 0.0, TAU), DEAL);
        }
        for j in 0..6 {
            let a = 1.05 + 0.13 * j as f32;
            let foot = Vec3::new(a.sin() * 4.1, 0.0, a.cos() * 4.1);
            let head = Vec3::new(a.sin() * 4.72, 2.7, a.cos() * 4.72);
            b.beam(Of::Wood, at.transform_point(foot), at.transform_point(head), (0.05, 0.05), DEAL);
            b.beam(Of::Iron, at.transform_point(head), at.transform_point(head + Vec3::new(0.0, 0.26, 0.0)), (0.09, 0.03), [2.2; 3]);
        }
        let chest = at * Transform::from_xyz(-3.6, 0.0, 1.5) * Transform::from_rotation(Quat::from_rotation_y(1.15));
        b.block(Of::Planks, chest, Vec3::new(-0.6, 0.0, -0.35), Vec3::new(0.6, 0.62, 0.35), OAK);
        b.block(Of::Iron, chest, Vec3::new(-0.62, 0.3, -0.37), Vec3::new(0.62, 0.38, 0.37), PLAIN);
    }
}

const PARTS: [Part<Ground>; 7] = [
    ("The towers of the captains", Vec3::new(0.0, 10.0, 0.0), towers),
    ("The walls of the fortress", Vec3::new(0.0, 6.0, 0.0), walls),
    ("The gate of the fortress", Vec3::new(0.0, 6.0, 0.0), gate),
    ("The stairs of the fortress", Vec3::new(0.0, 4.0, 0.0), stairs),
    ("The keep of the fortress", Vec3::new(0.0, 12.0, 0.0), keep),
    ("The guard rooms", Vec3::new(0.0, 8.0, 0.0), rooms),
    ("The yards of the companies", Vec3::new(0.0, 4.0, 0.0), yards::build),
];
/// Which of them stand in the way as they are drawn; for the others the walls are told apart (`FortWalk::new`).
const SOLID: [bool; 7] = [false, false, false, false, true, true, true];

/// What walks and halts somebody in the fortress of this world.
#[derive(Default)]
pub(crate) struct FortWalk {
    /// Its middle in the scene, how high the hilltop lies, and where the gate is.
    place: Option<(Vec2, f32, f32)>,
    pub walls: Barriers,
}

impl FortWalk {
    fn new(middle: Vec2, level: f32, gate: f32, cuts: &Cuts) -> Self {
        let mut walls = cuts.walls(middle);
        let ground = Ground { gate };
        let step = TAU / SIDES as f32;
        for k in 0..CAPTAINS {
            // the towers: open where the walk goes through them
            let (at, turn) = (middle + ground.tower(k).translation.xz(), gate + Ground::tower_angle(k));
            let p = |j: f32, r: f32| at + Vec2::from_angle(turn + j * step) * r;
            for j in 0..SIDES {
                let (a, c) = (j as f32 - 0.5, j as f32 + 0.5);
                if DOORS.contains(&j) {
                    for side in [a, c] {
                        walls.wall(p(side, ROOM), p(side, FORT_TOWER + 0.4), 0.05);
                    }
                } else {
                    walls.wall(p(a, ROOM), p(c, ROOM), 0.05);
                    walls.wall(p(a, FORT_TOWER + 0.5), p(c, FORT_TOWER + 0.5), 0.05);
                }
            }
            // the walls
            let on = ground.wall(k);
            let p = |x: f32, z: f32| middle + on.transform_point(Vec3::new(x, 0.0, z)).xz();
            let runs = if k == 0 { vec![(-MEETS, -HOUSE), (HOUSE, MEETS)] } else { vec![(-MEETS, MEETS)] };
            for (x0, x1) in runs {
                let (from, to) = if k > 0 { (x0, x1) } else if x0 < 0.0 { (-UP, x1) } else { (x0, UP) };
                walls.wall(p(from, PATH.0), p(to, PATH.0), 0.08);
                walls.wall(p(x0, PATH.1 + 0.1), p(x1, PATH.1 + 0.1), 0.08);
                walls.wall(p(x0, 2.0), p(x1, 2.0), 0.1);
            }
            if k == 0 {
                for side in [-1.0f32, 1.0] {
                    walls.wall(p(side * PASSAGE.0, FACES.0), p(side * PASSAGE.0, FRONT), 0.12);
                    walls.wall(p(side * PASSAGE.0, FACES.0), p(side * HOUSE, FACES.0), 0.05);
                    walls.wall(p(side * HOUSE, FACES.0), p(side * HOUSE, FRONT), 0.05);
                    walls.round(p(side * FLANKS.0, FLANKS.1), FLANKS.2 + 0.4);
                    walls.round(p(side * 3.1, 9.4), 0.2);
                }
            }
        }
        for flight in ground.flights() {
            flight.bar(&mut walls, middle);
        }
        Self { place: Some((middle, level, gate)), walls }
    }

    /// The fortress with all that stands in it.
    #[cfg(test)]
    pub(crate) fn whole(middle: Vec2, level: f32, gate: f32) -> Self {
        let ground = Ground { gate };
        let (_, cuts) = make(&PARTS, &SOLID, ground, |at| floor(ground, at).unwrap_or(0.0));
        Self::new(middle, level, gate, &cuts)
    }

    /// How high the walk on the walls, a guard room or a stair lies at a place in the scene.
    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        let (middle, level, gate) = self.place?;
        floor(Ground { gate }, at - middle).map(|up| level + up)
    }
}

pub(crate) struct MercenaryFortPlugin;

impl Plugin for MercenaryFortPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, raise).add_plugins((companies::CompaniesPlugin, hired::HiredPlugin));
    }
}

const NAME: &str = "The fortress of the free companies";

fn raise(
    mut raising: Raising,
    session: Option<NonSend<Session>>,
    scene: Option<Res<WorldScene>>,
    mut standing: ResMut<crate::barriers::Standing>,
    time: Res<Time<Real>>,
    (mut since, mut job): (Local<f32>, Local<Option<bevy::tasks::Task<Forms>>>),
) {
    if raising.stands(NAME) {
        *since = 0.0;
        return;
    }
    let (Some(session), Some(scene)) = (session, scene) else { return };
    if session.fortress().is_none() {
        return;
    }
    *since += time.delta_secs();
    if raising.paint.is_awaited(*since) {
        return;
    }
    let fort = game_core::mercenary_fort(session.world().map_seed());
    let ground = Ground { gate: fort.gate };
    let task = job.get_or_insert_with(|| {
        bevy::tasks::AsyncComputeTaskPool::get().spawn(async move { make(&PARTS, &SOLID, ground, |at| floor(ground, at).unwrap_or(0.0)) })
    });
    let Some((shapes, cuts)) = bevy::tasks::block_on(bevy::tasks::poll_once(task)) else { return };
    *job = None;
    let origin = scene.ground().origin();
    let middle = Vec3::new(fort.at.0 - origin.x, fort.floor, fort.at.1 - origin.y);
    standing.fort = FortWalk::new(middle.xz(), fort.floor, fort.gate, &cuts);
    standing.changes += 1;
    info!("The fortress of the free companies stands at {:.0} {:.0}, its gate at {:.2}", middle.x, middle.z, fort.gate);
    raising.put_up(NAME, (middle, origin), &PARTS, shapes, &fires(ground), (SIGHT, NEAR));
}

/// Where fires burn, and how large they are.
fn fires(ground: Ground) -> Vec<(Vec3, f32)> {
    let gate = ground.wall(0);
    let mut fires = vec![(ground.tower(BOAR).translation + Vec3::Y * (HIGH[BOAR] + 1.5), 2.6)];
    fires.extend([-3.1, 3.1].map(|x| (gate.transform_point(Vec3::new(x, 2.05, 9.4)), 0.9)));
    fires.extend([(BOAR, 1.5), (FERRAN, 1.7)].map(|(k, size)| (ground.yard(k).transform_point(yards::FIRE + Vec3::Y * 0.12), size)));
    fires
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_whole_and_looks_outwards() {
        let mut all = [0, 0];
        for (name, _, build) in PARTS {
            for fine in [true, false] {
                let mut b = Build::new(fine);
                build(&mut b, Ground { gate: 0.7 });
                let triangles: usize = b.parts.iter().map(|part| part.indices.len() / 3).sum();
                eprintln!("{name}: {triangles} triangles");
                all[usize::from(fine)] += triangles;
                for part in &b.parts {
                    for p in part.positions.iter().map(|p| Vec3::from(*p)) {
                        assert!(p.is_finite() && p.y < 48.0 && p.y > -4.0 && p.xz().length() < 54.0, "{name} at {p}");
                    }
                    for corner in part.indices.chunks_exact(3) {
                        let at = |i: usize| Vec3::from(part.positions[corner[i] as usize]);
                        let face = (at(1) - at(0)).cross(at(2) - at(0));
                        assert!(face.dot(Vec3::from(part.normals[corner[0] as usize])) >= -1e-3, "{name}: a face looks inwards at {}", at(0));
                    }
                }
            }
        }
        eprintln!("{all:?}");
        assert!(all[1] < 90_000 && all[0] < 18_000, "{all:?}");
    }

    /// Walks along these places and tells the height at which it ends.
    fn walk(fort: &FortWalk, middle: Vec2, from: f32, line: &[Vec2]) -> f32 {
        let mut last = from;
        for pair in line.windows(2) {
            let parts = (pair[0].distance(pair[1]) / 0.08).ceil() as usize;
            for k in 0..=parts {
                let at = middle + pair[0].lerp(pair[1], k as f32 / parts as f32);
                let y = fort.floor(at).unwrap_or(4.0);
                assert!((y - last).abs() < 0.48, "{last} then {y} at {}", at - middle);
                assert!(!fort.walls.block(at, 0.3), "something stands at {} ({:?})", at - middle, pair);
                last = y;
            }
        }
        last
    }

    #[test]
    fn one_goes_in_up_the_stair_and_all_the_way_round_the_walls() {
        let (gate, middle) = (0.7, Vec2::new(30.0, -8.0));
        let fort = FortWalk::whole(middle, 4.0, gate);
        let ground = Ground { gate };
        let on = |k: usize, x: f32, z: f32| ground.wall(k).transform_point(Vec3::new(x, 0.0, z)).xz();
        let z = -0.15;
        // from outside through the gate, and up on its right
        let mut line = vec![on(0, 0.0, 16.0), on(0, 0.0, -2.3), on(0, 4.6, -2.3), on(0, 17.0, -2.3), on(0, 17.0, z), on(0, HALF, z)];
        // (x grows the way the angles go down: from wall 0 to tower 4, and so round to tower 0)
        for k in [4, 3, 2, 1] {
            line.extend([on(k, -HALF + 0.1, z), on(k, HALF - 0.1, z)]);
        }
        line.extend([on(0, -HALF, z), on(0, -17.0, z)]);
        assert!((walk(&fort, middle, 4.0, &line) - 4.0 - WALK).abs() < 0.01);
        // and down again on the other side, to the keep and up to its door
        let keep = |x: f32, z: f32| ground.keep().transform_point(Vec3::new(x, 0.0, z)).xz();
        let down = [on(0, -17.0, z), on(0, -17.0, -2.3), on(0, -4.6, -2.3), on(0, -3.0, -4.0), keep(-6.2, KEEP + 3.6)];
        assert!((walk(&fort, middle, 4.0 + WALK, &down) - 4.0).abs() < 0.01);
        let up = [keep(-6.2, KEEP + 3.6), keep(-4.75, KEEP + 1.4), keep(3.4, KEEP + 1.4)];
        assert!(walk(&fort, middle, 4.0, &up) > 8.0);
    }

    #[test]
    fn nobody_walks_through_a_wall_or_falls_off_one() {
        let (gate, middle) = (0.7, Vec2::ZERO);
        let fort = FortWalk::whole(middle, 4.0, gate);
        let ground = Ground { gate };
        for k in 0..CAPTAINS {
            for x in [-17.0f32, -9.0, 9.0, 16.0] {
                // (a step at a time, from outside in: somewhere it ends)
                let at = |z: f32| ground.wall(k).transform_point(Vec3::new(x, 0.0, z)).xz();
                assert!((0..60).any(|n| fort.walls.block(at(6.0 - n as f32 * 0.1), 0.3)), "{k} {x}");
                assert!(fort.walls.block(at(PATH.1), 0.3), "{k} {x}");
                if k > 0 || x.abs() < 15.0 {
                    assert!(fort.walls.block(at(PATH.0), 0.3), "{k} {x}");
                }
            }
            let tower = ground.tower(k).translation.xz();
            for j in (0..SIDES).filter(|j| !DOORS.contains(j)) {
                let out = Vec2::from_angle(gate + Ground::tower_angle(k) + j as f32 * TAU / SIDES as f32);
                assert!(fort.walls.block(tower + out * (FORT_TOWER + 0.4), 0.3) && fort.walls.block(tower + out * ROOM, 0.3), "{k} {j}");
            }
        }
        // the great gun looks out over the land
        assert!(fort.walls.block(ground.gun().translation.xz(), 0.3));
    }
}
