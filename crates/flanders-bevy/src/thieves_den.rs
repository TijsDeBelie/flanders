//! The den of the thieves' guild at the edge of the old land (docs/THIEVES.md): the stump of a great round tower, with a gallery that winds up round it, huts that hang on its walls and rope bridges
//! to what is left of its ring wall. The huts, stalls and fences round it are ordinary buildings of its own world (game-core's `thieves_den.rs`).
//!
//! Built in code like the cathedral and the harbour, with the same masonry. The middle of the tower is the middle of everything here, y = 0 is the floor of the den, and angles go round from the way
//! in. It has a form for near by and one for afar.

use std::f32::consts::{PI, TAU};

use bevy::{light::NotShadowCaster, prelude::*};
use game_core::DEN_RING;

use crate::{
    atmosphere::SceneMotion,
    barriers::{Barriers, Cuts},
    building_surfaces::BuildingMaterial,
    great_harbour::{DEAL, OAK, WORN, chance, facing, halo, panes},
    masonry::{self, AGED, Build, Of, PALE, PLAIN},
    scene::WorldScene,
    session::Session,
};

const SIGHT: f32 = 1100.0;
const NEAR: f32 = 190.0;

/// The tower: how thick it is at its foot and high up, and how thick its wall.
const FOOT: f32 = 8.6;
const TOP: (f32, f32) = (7.8, 28.0);
const WALL: f32 = 1.7;
const SIDES: usize = 26;
/// How high the floor inside it lies, on which the guild master's house stands.
const INSIDE: f32 = 10.5;

/// The gallery: from which angle to which it winds up, how high, and how wide it is.
const WINDS: (f32, f32) = (0.9, 5.3);
const UP: f32 = 8.6;
const GALLERY: (f32, f32) = (8.75, 11.1);
const STEPS: usize = 46;
/// The landing at its upper end.
const LANDING: (f32, f32) = (5.3, 5.78);
const LANDING_OUT: f32 = 12.6;

/// The rope bridges: at which angle, and how high they hang at the tower and at the ring wall.
const BRIDGES: [(f32, f32, f32); 3] = [(1.72, 13.5, 7.6), (3.55, 15.5, 8.4), (-1.95, 12.2, 6.8)];
const RING_PIECES: usize = 46;

const DARK: [f32; 3] = [0.55, 0.52, 0.5];
const RAG: [f32; 3] = [0.34, 0.05, 0.05];
/// Fires: at which angle, how far out, how high and how large.
const FIRES: [(f32, f32, f32, f32); 4] = [(0.62, 18.5, 0.25, 2.1), (0.115, 32.6, 1.75, 0.9), (-0.115, 32.6, 1.75, 0.9), (2.4, 5.0, 29.6, 1.0)];

/// Places round the tower, told by the angle from the way in.
#[derive(Clone, Copy)]
struct Round {
    gate: f32,
}

impl Round {
    fn out(self, a: f32) -> Vec3 {
        let a = self.gate + a;
        Vec3::new(a.cos(), 0.0, a.sin())
    }

    fn at(self, a: f32, far: f32, y: f32) -> Vec3 {
        self.out(a) * far + Vec3::Y * y
    }

    /// A place that looks outwards: x along the wall, y up, z out.
    fn on(self, a: f32, far: f32, y: f32) -> Transform {
        facing(self.at(a, far, y), self.out(a))
    }
}

/// How far the wall of the tower is from its middle at this height.
fn girth(y: f32) -> f32 {
    FOOT + (TOP.0 - FOOT) * (y / TOP.1).clamp(0.0, 1.0)
}

/// How high what is left of the tower is, piece by piece: highest at the back.
fn ruin(k: usize) -> f32 {
    let a = (k as f32 + 0.5) * TAU / SIDES as f32;
    19.5 + 7.5 * (a - 2.4).cos() + 3.4 * (chance(k, 21) - 0.5)
}

/// How high the gallery lies at a place, if it goes there.
fn gallery(round: Round, at: Vec2) -> Option<f32> {
    let far = at.length();
    let a = (at.y.atan2(at.x) - round.gate).rem_euclid(TAU);
    if (GALLERY.0..=GALLERY.1 - 0.1).contains(&far) && (WINDS.0..WINDS.1).contains(&a) {
        let step = ((a - WINDS.0) / (WINDS.1 - WINDS.0) * STEPS as f32).floor();
        return Some((step + 1.0) * UP / STEPS as f32);
    }
    ((GALLERY.0..=LANDING_OUT - 0.1).contains(&far) && (LANDING.0..=LANDING.1).contains(&a)).then_some(UP)
}

/// A hut of planks with a roof that has seen better days. `at`: the middle of its floor, looking to z.
fn hut(b: &mut Build, at: Transform, size: Vec3, own: usize, lit: bool) {
    let half = Vec3::new(size.x * 0.5, 0.0, size.z * 0.5);
    let tint = [DEAL, WORN, [1.1, 1.02, 0.96]][own % 3];
    b.block(Of::Planks, at, -half, half + Vec3::Y * size.y, tint);
    let below = [(-half.x, -half.z), (half.x, -half.z), (half.x, half.z), (-half.x, half.z)].map(|(x, z)| at.transform_point(Vec3::new(x, 0.0, z)));
    b.face(Of::Wood, &below, Vec3::NEG_Y, OAK);
    // the roof leans a little, as everything here does
    let wall = Transform::from_xyz(0.0, size.y, 0.0);
    let lean = at * wall * Transform::from_rotation(Quat::from_rotation_z((chance(own, 31) - 0.5) * 0.09)) * Transform::from_xyz(0.0, -size.y, 0.0);
    let ridge = size.y + size.z * (0.42 + 0.2 * chance(own, 32));
    b.slopes(if own.is_multiple_of(3) { Of::Tile } else { Of::Wood }, lean, (-half.x - 0.35, half.x + 0.35), half.z, (size.y, ridge));
    for (x, out) in [(-half.x, Vec3::NEG_X), (half.x, Vec3::X)] {
        // (it comes down over the wall, or there would be a gap where the roof leans up)
        let gable = [(size.y - 0.25, -half.z), (size.y - 0.25, half.z), (size.y, half.z), (ridge, 0.0), (size.y, -half.z)];
        let gable = gable.map(|(y, z)| lean.transform_point(Vec3::new(x, y, z) + out * 0.02));
        b.face(Of::Planks, &gable, at.rotation * out, tint);
    }
    if b.fine {
        for x in [-half.x, half.x] {
            for z in [-half.z, half.z] {
                b.beam(Of::Wood, at.transform_point(Vec3::new(x, 0.0, z)), at.transform_point(Vec3::new(x, size.y + 0.05, z)), (0.2, 0.2), OAK);
            }
        }
    }
    if lit {
        b.light(at * Transform::from_xyz(size.x * 0.2 * (chance(own, 33) - 0.5), size.y * 0.42, half.z), 0.9, 0.85);
    }
}

/// Ladders, posts and other plain timber from here to there.
fn ladder(b: &mut Build, foot: Vec3, head: Vec3, side: Vec3) {
    for s in [-0.24, 0.24] {
        b.beam(Of::Wood, foot + side * s, head + side * s, (0.08, 0.1), OAK);
    }
    if b.fine {
        let rungs = (foot.distance(head) / 0.36) as usize;
        for k in 1..rungs {
            let p = foot.lerp(head, k as f32 / rungs as f32);
            b.beam(Of::Wood, p - side * 0.24, p + side * 0.24, (0.05, 0.05), OAK);
        }
    }
}

/// The stump of the tower, the house in it and all that hangs on it.
fn tower(b: &mut Build, round: Round) {
    let angle = |k: usize| k as f32 * TAU / SIDES as f32;
    for k in 0..SIDES {
        let (a0, a1, high) = (angle(k), angle(k + 1), ruin(k));
        let own = 0.93 + 0.06 * chance(k, 22);
        let tint = AGED.map(|c| c * own);
        b.drum(Of::Rough, Vec3::ZERO, (FOOT + 0.5, girth(1.1)), (-1.5, 1.1), (1, round.gate + a0, round.gate + a1), tint);
        b.drum(Of::Rough, Vec3::ZERO, (girth(1.1), girth(high)), (1.1, high), (1, round.gate + a0, round.gate + a1), tint);
        // (inside it is straight, whatever is left of a piece: else one looks out between two of them)
        let (outer, inner) = (girth(high), TOP.0 - WALL);
        let p = |a: f32, far: f32, y: f32| round.at(a, far, y);
        b.face(Of::Rough, &[p(a0, outer, high), p(a1, outer, high), p(a1, inner, high), p(a0, inner, high)], Vec3::Y, PALE);
        b.face(Of::Rough, &[p(a0, inner, INSIDE), p(a1, inner, INSIDE), p(a1, inner, high), p(a0, inner, high)], -round.out((a0 + a1) * 0.5), DARK);
        // where the next piece is lower or higher
        let next = ruin((k + 1) % SIDES);
        let (low, top) = (high.min(next), high.max(next));
        let way = round.out(a1 + 0.1) - round.out(a1);
        b.face(Of::Rough, &[p(a1, inner, low), p(a1, girth(low), low), p(a1, girth(top), top), p(a1, inner, top)], if high > next { way } else { -way }, tint);
    }
    b.floor(Of::Planks, Vec3::Y * INSIDE, girth(INSIDE) - WALL + 0.1, 16, WORN);
    // the door at the foot, slits for bows, and a few windows where somebody lives
    let door = round.on(0.0, FOOT * (PI / SIDES as f32).cos() + 0.02, 0.0);
    b.pane(Of::Wood, door, (1.15, 2.0), 0.12);
    b.band(Of::Stone, door, (1.15, 2.0), 0.42, (-0.2, 0.42), AGED);
    for k in 0..11 {
        let (a, y) = (0.35 + k as f32 * 0.571, 3.2 + 9.0 * chance(k, 24));
        let slit = round.on(a, girth(y) - 0.02, y);
        b.block(Of::Iron, slit, Vec3::new(-0.13, 0.0, -0.4), Vec3::new(0.13, 1.5, 0.03), [0.3; 3]);
        if b.fine {
            b.block(Of::Stone, slit, Vec3::new(-0.42, -0.3, -0.4), Vec3::new(0.42, 0.0, 0.12), AGED);
            b.block(Of::Stone, slit, Vec3::new(-0.42, 1.5, -0.4), Vec3::new(0.42, 1.78, 0.12), AGED);
        }
    }
    // the master's house looks out over the low side of the wall
    let house = round.on(2.4 + PI, 0.6, INSIDE);
    b.block(Of::Plaster, house, Vec3::new(-3.6, 0.0, -3.3), Vec3::new(3.6, 6.2, 3.3), [0.92, 0.86, 0.76]);
    b.slopes(Of::Tile, house, (-4.0, 4.0), 3.3, (6.2, 11.6));
    for (x, out) in [(-3.6, Vec3::NEG_X), (3.6, Vec3::X)] {
        let gable = [Vec3::new(x, 6.2, -3.3), Vec3::new(x, 6.2, 3.3), Vec3::new(x, 11.6, 0.0)].map(|p| house.transform_point(p));
        b.face(Of::Plaster, &gable, house.rotation * out, [0.92, 0.86, 0.76]);
    }
    let timber = |b: &mut Build, from: Vec3, to: Vec3| b.beam(Of::Wood, house.transform_point(from), house.transform_point(to), (0.26, 0.26), OAK);
    for x in [-3.6, -1.2, 1.2, 3.6] {
        timber(b, Vec3::new(x, 0.0, 3.34), Vec3::new(x, 6.2, 3.34));
    }
    for y in [3.0, 6.1] {
        timber(b, Vec3::new(-3.6, y, 3.34), Vec3::new(3.6, y, 3.34));
    }
    if b.fine {
        timber(b, Vec3::new(-3.6, 3.1, 3.34), Vec3::new(-1.2, 6.0, 3.34));
        timber(b, Vec3::new(3.6, 3.1, 3.34), Vec3::new(1.2, 6.0, 3.34));
    }
    for x in [-2.4, 0.0, 2.4] {
        b.light(house * Transform::from_xyz(x, 3.9, 3.3), 1.1, 1.3);
    }
    b.block(Of::Brick, house, Vec3::new(1.6, 9.0, -1.4), Vec3::new(2.6, 13.4, -0.5), [0.8, 0.72, 0.7]);
    winding(b, round);
    // the huts on the wall, each on struts of its own
    for (k, &(a, y, size)) in HUTS.iter().enumerate() {
        let far = girth(y) + size.z * 0.5 - 0.35;
        let at = round.on(a, far, y) * Transform::from_rotation(Quat::from_rotation_z((chance(k, 25) - 0.5) * 0.08));
        hut(b, at, size, k, true);
        for x in [-size.x * 0.4, size.x * 0.4] {
            let wall = round.on(a, girth(y - 2.4) - 0.1, y - 2.4).transform_point(Vec3::new(x, 0.0, 0.0));
            b.beam(Of::Wood, wall, at.transform_point(Vec3::new(x, 0.0, size.z * 0.42)), (0.22, 0.22), OAK);
        }
    }
    let side = |a: f32| round.on(a, 1.0, 0.0).rotation * Vec3::X;
    for (a, y0, y1) in [(5.45, UP, 14.4), (4.45, 11.9, 17.4), (2.72, 13.4, 19.2), (1.1, 11.0, 15.6)] {
        ladder(b, round.at(a, girth(y0) + 0.75, y0), round.at(a, girth(y1) + 0.35, y1), side(a));
    }
    // a hoist on the highest hut, with a sack on its rope
    let hoist = round.on(3.1, girth(20.5) + 2.0, 21.6);
    b.beam(Of::Wood, hoist.transform_point(Vec3::new(0.0, 0.0, -2.4)), hoist.transform_point(Vec3::new(0.0, 0.3, 2.2)), (0.24, 0.26), OAK);
    let hook = hoist.transform_point(Vec3::new(0.0, 0.2, 2.0));
    b.beam(Of::Wood, hook, hook - Vec3::Y * 11.0, (0.05, 0.05), WORN);
    b.drum(Of::Plaster, hook - Vec3::Y * 12.1, (0.42, 0.16), (0.0, 1.15), (7, 0.0, TAU), [0.72, 0.6, 0.42]);
    // the lookout on what is left of the top, its fire basket and the rag that is their flag
    let top = ruin(((2.4 / TAU) * SIDES as f32) as usize) - 0.6;
    let perch = round.on(2.4, girth(top) - 1.0, top + 2.2);
    b.block(Of::Planks, perch, Vec3::new(-1.7, -0.16, -1.7), Vec3::new(1.7, 0.0, 1.7), WORN);
    for (x, z) in [(-1.5, -1.5), (1.5, -1.5), (1.5, 1.5), (-1.5, 1.5)] {
        b.beam(Of::Wood, perch.transform_point(Vec3::new(x * 0.8, -3.6, z * 0.4)), perch.transform_point(Vec3::new(x, 2.5, z)), (0.18, 0.18), OAK);
    }
    for y in [0.55, 1.05] {
        for (from, to) in [((-1.5, -1.5), (1.5, -1.5)), ((1.5, -1.5), (1.5, 1.5)), ((1.5, 1.5), (-1.5, 1.5)), ((-1.5, 1.5), (-1.5, -1.5))] {
            b.beam(Of::Wood, perch.transform_point(Vec3::new(from.0, y, from.1)), perch.transform_point(Vec3::new(to.0, y, to.1)), (0.09, 0.12), OAK);
        }
    }
    b.cone(Of::Wood, perch.translation + Vec3::Y * 2.4, 2.7, 2.6, 7, WORN);
    let mast = perch.translation + Vec3::Y * 4.8;
    b.beam(Of::Wood, mast, mast + Vec3::Y * 4.2, (0.12, 0.12), OAK);
    let (fly, down) = (round.out(2.4 + 1.2), Vec3::NEG_Y);
    let hem = [Vec3::ZERO, fly * 2.6 + down * 0.35, fly * 2.1 + down * 0.95, fly * 2.8 + down * 1.6, down * 1.5].map(|p| mast + Vec3::Y * 4.1 + p);
    b.face(Of::Plaster, &hem, fly.cross(Vec3::Y), RAG);
    b.face(Of::Plaster, &hem, Vec3::Y.cross(fly), RAG);
}

/// The huts that hang on the tower: at which angle, how high their floor is, and how large they are.
const HUTS: [(f32, f32, Vec3); 8] = [
    (5.45, 14.4, Vec3::new(4.4, 2.7, 3.4)),
    (4.55, 11.6, Vec3::new(3.6, 2.5, 3.0)),
    (4.35, 17.4, Vec3::new(3.0, 2.4, 2.6)),
    (3.12, 19.0, Vec3::new(3.8, 2.6, 3.0)),
    (2.62, 13.2, Vec3::new(3.4, 2.5, 3.1)),
    (1.05, 15.4, Vec3::new(3.6, 2.5, 2.9)),
    (0.42, 10.4, Vec3::new(4.0, 2.6, 3.2)),
    (1.95, 21.2, Vec3::new(2.8, 2.3, 2.4)),
];

/// The gallery that winds up round the tower, and the store under its landing.
fn winding(b: &mut Build, round: Round) {
    let spread = (WINDS.1 - WINDS.0) / STEPS as f32;
    let deck = (GALLERY.0 - 0.3, GALLERY.1 + 0.12);
    for k in 0..STEPS {
        let a = WINDS.0 + spread * (k as f32 + 0.5);
        let y = (k + 1) as f32 * UP / STEPS as f32 - 0.07;
        let wide = spread * GALLERY.1 + 0.03;
        b.beam(Of::Planks, round.at(a, deck.0, y), round.at(a, deck.1, y), (wide, 0.14), if k % 5 == 3 { DEAL } else { WORN });
        if k % 4 == 0 {
            // a post down to the ground and up to the rail
            b.beam(Of::Wood, round.at(a, GALLERY.1, -0.5), round.at(a, GALLERY.1, y + 1.2), (0.2, 0.2), OAK);
            let next = (a + spread * 4.0).min(WINDS.1);
            let rise = UP / STEPS as f32 * (next - a) / spread;
            for high in [0.55, 1.08] {
                b.beam(Of::Wood, round.at(a, GALLERY.1, y + high), round.at(next, GALLERY.1, y + rise + high), (0.08, 0.13), OAK);
            }
            if b.fine && y > 2.2 {
                b.beam(Of::Wood, round.at(a, GALLERY.1, y - 1.6), round.at(a, GALLERY.0 + 0.4, y - 0.1), (0.14, 0.14), OAK);
            }
        }
    }
    // the landing
    let middle = (LANDING.0 + LANDING.1) * 0.5;
    let corners = |far: f32, y: f32| [LANDING.0, LANDING.1].map(|a| round.at(a, far, y));
    let ([a, d], [e, c]) = (corners(GALLERY.0 - 0.3, UP), corners(LANDING_OUT, UP));
    b.face(Of::Planks, &[a, d, c, e], Vec3::Y, DEAL);
    b.beam(Of::Wood, e - Vec3::Y * 0.12, c - Vec3::Y * 0.12, (0.2, 0.24), OAK);
    for at in [LANDING.0, middle, LANDING.1] {
        b.beam(Of::Wood, round.at(at, LANDING_OUT, UP - 0.1), round.at(at, LANDING_OUT, UP + 1.2), (0.16, 0.16), OAK);
    }
    for high in [0.55, 1.08] {
        b.beam(Of::Wood, e + Vec3::Y * high, c + Vec3::Y * high, (0.08, 0.13), OAK);
        b.beam(Of::Wood, d + Vec3::Y * high, c + Vec3::Y * high, (0.08, 0.13), OAK);
        b.beam(Of::Wood, round.at(LANDING.0, GALLERY.1, UP + high), e + Vec3::Y * high, (0.08, 0.13), OAK);
    }
    b.pane(Of::Wood, round.on(middle, girth(UP) * (PI / SIDES as f32).cos() + 0.02, UP), (0.8, 1.6), 0.1);
    // boards all round under it: what is kept there is nobody's business
    let foot = Vec3::Y * (UP + 0.6);
    let walls = [(a, e, -1.0f32), (e, c, 0.0), (c, d, 1.0)];
    for (from, to, turn) in walls {
        let out = if turn == 0.0 { round.out(middle) } else { round.out(middle + turn * 1.4) };
        b.face(Of::Planks, &[from - foot, to - foot, to, from], out, WORN);
    }
    let gate = round.on(middle, LANDING_OUT * ((LANDING.1 - LANDING.0) * 0.5).cos() + 0.02, 0.0);
    b.block(Of::Wood, gate, Vec3::new(-1.1, 0.0, 0.0), Vec3::new(1.1, 2.5, 0.09), OAK);
    if b.fine {
        for y in [0.4, 1.9] {
            b.block(Of::Iron, gate, Vec3::new(-1.0, y, 0.09), Vec3::new(1.0, y + 0.14, 0.13), PLAIN);
        }
    }
}

/// What is left of the ring wall, its gate, and the bridges that hang between it and the tower.
fn ring(b: &mut Build, round: Round) {
    let half = DEN_RING * (PI / RING_PIECES as f32).sin() + 0.06;
    for k in 0..RING_PIECES {
        let a = (k as f32 + 0.5) * TAU / RING_PIECES as f32;
        let from_gate = a.min(TAU - a);
        if from_gate < 0.17 {
            continue;
        }
        let own = 0.93 + 0.06 * chance(k, 41);
        let tint = AGED.map(|c| c * own);
        let at = round.on(a, DEN_RING, 0.0);
        if chance(k / 3, 42) < 0.26 && from_gate > 0.4 {
            // fallen: a heap, and stones that rolled away
            b.block(Of::Rough, at, Vec3::new(-half, -1.0, -0.8), Vec3::new(half, 0.35 + 0.9 * chance(k, 43), 0.7), tint);
            for j in 0..if b.fine { 6 } else { 2 } {
                let (i, size) = (k * 9 + j, 0.28 + 0.4 * chance(k * 9 + j, 44));
                let spot = at * Transform::from_xyz((chance(i, 45) - 0.5) * 4.0, size * 0.25, (chance(i, 46) - 0.4) * 6.0) * Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, 6.0 * chance(i, 47), 0.5 * chance(i, 48), 0.4 * chance(i, 49)));
                b.block(Of::Rough, spot, Vec3::splat(-size), Vec3::splat(size), tint);
            }
            continue;
        }
        let high = 3.4 + 3.6 * chance(k, 50);
        b.block(Of::Rough, at, Vec3::new(-half, -1.0, -0.75), Vec3::new(half, high, 0.75), tint);
        // a course or two that held on longer than the rest
        let (x, more) = (half * (chance(k, 51) - 0.6), 0.5 + 1.2 * chance(k, 52));
        b.block(Of::Rough, at, Vec3::new(x, high, -0.7), Vec3::new((x + half * 0.9).min(half), high + more, 0.7), tint);
    }
    gate(b, round);
    for (k, &(a, y0, y1)) in BRIDGES.iter().enumerate() {
        bridge(b, round, k, (a, y0, y1));
    }
    yard(b, round);
}

/// Two broken towers with an arch between them.
fn gate(b: &mut Build, round: Round) {
    for (side, high) in [(-1.0f32, 8.2), (1.0, 6.1)] {
        let at = round.at(side * 0.135, DEN_RING, 0.0);
        let left = |k: usize| high + 2.0 * (chance(k % 10, if side > 0.0 { 61 } else { 62 }) - 0.5);
        let (outer, inner, floor) = (2.3, 1.55, high - 1.7);
        for k in 0..10 {
            let (a0, a1, own, next) = (k as f32 * TAU / 10.0, (k + 1) as f32 * TAU / 10.0, left(k), left(k + 1));
            b.drum(Of::Rough, at, (2.5, outer), (-1.0, 0.9), (1, a0, a1), AGED);
            b.drum(Of::Rough, at, (outer, outer), (0.9, own), (1, a0, a1), AGED);
            let p = |a: f32, r: f32, y: f32| at + Vec3::new(a.cos() * r, y, a.sin() * r);
            b.face(Of::Rough, &[p(a0, outer, own), p(a1, outer, own), p(a1, inner, own), p(a0, inner, own)], Vec3::Y, PALE);
            let half = (a0 + a1) * 0.5;
            b.face(Of::Rough, &[p(a0, inner, floor), p(a1, inner, floor), p(a1, inner, own), p(a0, inner, own)], -Vec3::new(half.cos(), 0.0, half.sin()), DARK);
            // where the next piece is lower or higher
            let (low, top, way) = (own.min(next), own.max(next), Vec3::new(-a1.sin(), 0.0, a1.cos()));
            b.face(Of::Rough, &[p(a1, inner, low), p(a1, outer, low), p(a1, outer, top), p(a1, inner, top)], if own > next { way } else { -way }, AGED);
        }
        b.floor(Of::Planks, at + Vec3::Y * floor, inner + 0.1, 10, WORN);
    }
    let arch = masonry::arch(1.35, 2.4, if b.fine { 5 } else { 2 });
    b.pierced(Of::Rough, round.on(0.0, DEN_RING, 0.0), (-2.4, 2.4), 5.7, &arch, 1.5, AGED);
    // the grating hangs askew and will never close again
    if b.fine {
        let hung = round.on(0.0, DEN_RING, 3.2) * Transform::from_rotation(Quat::from_rotation_z(0.07));
        for x in [-1.0f32, -0.6, -0.2, 0.2, 0.6, 1.0] {
            b.beam(Of::Iron, hung.transform_point(Vec3::new(x, -0.35, 0.0)), hung.transform_point(Vec3::new(x, 1.7, 0.0)), (0.07, 0.07), PLAIN);
        }
        b.beam(Of::Iron, hung.transform_point(Vec3::new(-1.1, 0.1, 0.0)), hung.transform_point(Vec3::new(1.1, 0.1, 0.0)), (0.07, 0.07), PLAIN);
    }
    for side in [-1.0f32, 1.0] {
        b.cresset(round.at(side * 0.115, 32.6, 0.0), 1.5);
    }
}

/// A bridge of ropes and planks from the tower to a lookout on stilts behind the ring wall.
fn bridge(b: &mut Build, round: Round, own: usize, (a, y0, y1): (f32, f32, f32)) {
    let (from, to) = (round.at(a, girth(y0) + 0.2, y0), round.at(a, DEN_RING - 3.4, y1));
    let side = round.on(a, 1.0, 0.0).rotation * Vec3::X * 0.62;
    let hang = |t: f32| from.lerp(to, t) - Vec3::Y * 1.5 * 4.0 * t * (1.0 - t);
    let boards = if b.fine { 26 } else { 7 };
    for k in 0..boards {
        // (one board has gone)
        if b.fine && k == 9 + own * 3 {
            continue;
        }
        let t = (k as f32 + 0.5) / boards as f32;
        b.beam(Of::Planks, hang(t) - side, hang(t) + side, (from.distance(to) / boards as f32 * if b.fine { 0.72 } else { 1.0 }, 0.07), WORN);
    }
    let parts = if b.fine { 9 } else { 4 };
    for k in 0..parts {
        let (p, q) = (hang(k as f32 / parts as f32), hang((k + 1) as f32 / parts as f32));
        for s in [-1.0, 1.0] {
            let up = Vec3::Y * 1.0 + side * s * 1.1;
            b.beam(Of::Wood, p + up, q + up, (0.06, 0.06), WORN);
            if b.fine {
                b.beam(Of::Wood, q + up, q + side * s, (0.035, 0.035), WORN);
            }
        }
    }
    // the lookout
    let post = round.on(a, DEN_RING - 4.9, y1);
    b.block(Of::Planks, post, Vec3::new(-1.7, -0.18, -1.6), Vec3::new(1.7, 0.0, 1.6), WORN);
    for (x, z) in [(-1.5, -1.4), (1.5, -1.4), (1.5, 1.4), (-1.5, 1.4)] {
        b.beam(Of::Wood, post.transform_point(Vec3::new(x * 1.15, -y1 - 0.5, z * 1.15)), post.transform_point(Vec3::new(x, 2.2, z)), (0.22, 0.22), OAK);
    }
    for (p, q) in [((-1.5, 1.4), (1.5, 1.4)), ((1.5, 1.4), (1.5, -1.4)), ((-1.5, -1.4), (-1.5, 1.4))] {
        b.beam(Of::Wood, post.transform_point(Vec3::new(p.0, 0.95, p.1)), post.transform_point(Vec3::new(q.0, 0.95, q.1)), (0.09, 0.12), OAK);
    }
    b.slopes(Of::Wood, post, (-2.1, 2.1), 1.9, (2.1, 3.5));
    let ladder_at = post * Transform::from_xyz(1.9, 0.0, 0.0);
    ladder(b, ladder_at.transform_point(Vec3::new(1.2, -y1, 0.0)), ladder_at.transform_point(Vec3::new(-0.1, 0.6, 0.0)), post.rotation * Vec3::Z);
}

/// What lies about in the yard: the fire, what was brought in last night, and a warning to who talks.
fn yard(b: &mut Build, round: Round) {
    let fire = round.at(FIRES[0].0, FIRES[0].1, 0.0);
    for k in 0..if b.fine { 11 } else { 5 } {
        let a = k as f32 * TAU / if b.fine { 11.0 } else { 5.0 };
        let stone = Transform::from_translation(fire + Vec3::new(a.cos() * 1.25, 0.05, a.sin() * 1.25)).with_rotation(Quat::from_rotation_y(-a));
        b.block(Of::Rough, stone, Vec3::new(-0.2, -0.2, -0.3), Vec3::new(0.24, 0.26, 0.3), AGED);
    }
    for k in 0..3 {
        // logs to sit on, and those that burn
        let a = 0.7 + k as f32 * 2.1;
        let (out, along) = (Vec3::new(a.cos(), 0.0, a.sin()), Vec3::new(-a.sin(), 0.0, a.cos()));
        b.beam(Of::Wood, fire + out * 3.0 - along * 1.3 + Vec3::Y * 0.24, fire + out * 3.0 + along * 1.3 + Vec3::Y * 0.24, (0.46, 0.46), OAK);
        b.beam(Of::Wood, fire - out * 0.8 + Vec3::Y * 0.1, fire + out * 0.8 + Vec3::Y * 0.3, (0.2, 0.2), DARK);
    }
    if b.fine {
        for k in 0..15 {
            // chests, barrels and sacks along the foot of the ring wall
            let a = 0.55 + k as f32 * 0.375;
            let at = round.on(a, DEN_RING - 2.6 - 1.4 * chance(k, 72), 0.0) * Transform::from_rotation(Quat::from_rotation_y(chance(k, 73) * 1.4));
            match k % 4 {
                0 => {
                    for (x, z) in [(0.0, 0.0), (0.8, 0.15), (0.35, 0.75)] {
                        let foot = at.transform_point(Vec3::new(x, 0.0, z));
                        b.drum(Of::Planks, foot, (0.29, 0.35), (0.0, 0.47), (8, 0.0, TAU), WORN);
                        b.drum(Of::Planks, foot, (0.35, 0.29), (0.47, 0.94), (8, 0.0, TAU), WORN);
                        b.floor(Of::Planks, foot + Vec3::Y * 0.92, 0.29, 8, WORN);
                    }
                }
                1 => {
                    // an open chest, and what is in it
                    b.block(Of::Planks, at, Vec3::new(-0.6, 0.0, -0.36), Vec3::new(0.6, 0.5, 0.36), DEAL);
                    b.block(Of::Gold, at, Vec3::new(-0.52, 0.5, -0.28), Vec3::new(0.52, 0.56, 0.28), PLAIN);
                    let lid = at * Transform::from_xyz(0.0, 0.5, -0.36) * Transform::from_rotation(Quat::from_rotation_x(-1.9));
                    b.block(Of::Planks, lid, Vec3::new(-0.6, 0.0, 0.0), Vec3::new(0.6, 0.1, 0.72), DEAL);
                    b.block(Of::Iron, at, Vec3::new(-0.62, 0.2, -0.38), Vec3::new(0.62, 0.28, 0.38), PLAIN);
                }
                2 => {
                    for j in 0..4 {
                        let sack = at.transform_point(Vec3::new((j % 2) as f32 * 0.8, (j / 3) as f32 * 0.5, (j / 2 % 2) as f32 * 0.7));
                        b.drum(Of::Plaster, sack, (0.4, 0.34), (0.0, 0.5), (7, 0.0, TAU), [0.7, 0.58, 0.4]);
                        b.drum(Of::Plaster, sack, (0.34, 0.08), (0.5, 0.78), (7, 0.0, TAU), [0.7, 0.58, 0.4]);
                    }
                }
                _ => {
                    b.block(Of::Planks, at, Vec3::new(-0.55, 0.0, -0.55), Vec3::new(0.55, 1.0, 0.55), DEAL);
                    b.block(Of::Wood, at, Vec3::new(-0.57, 0.42, -0.57), Vec3::new(0.57, 0.56, 0.57), OAK);
                }
            }
        }
    }
    // cages on a beam beside the way in
    let beam = round.on(0.16, 45.0, 0.0);
    for x in [-2.2, 2.2] {
        b.beam(Of::Wood, beam.transform_point(Vec3::new(x, -0.6, 0.0)), beam.transform_point(Vec3::new(x, 5.0, 0.0)), (0.3, 0.3), OAK);
        b.beam(Of::Wood, beam.transform_point(Vec3::new(x, 3.8, 0.0)), beam.transform_point(Vec3::new(x * 0.5, 4.9, 0.0)), (0.18, 0.18), OAK);
    }
    b.beam(Of::Wood, beam.transform_point(Vec3::new(-2.8, 5.0, 0.0)), beam.transform_point(Vec3::new(2.8, 5.0, 0.0)), (0.32, 0.32), OAK);
    for (x, low) in [(-1.0, 2.1), (1.05, 1.7)] {
        let cage = beam.transform_point(Vec3::new(x, low, 0.0));
        b.beam(Of::Iron, cage + Vec3::Y * 1.7, Vec3::new(cage.x, 4.9, cage.z), (0.05, 0.05), PLAIN);
        b.drum(Of::Iron, cage, (0.42, 0.42), (0.0, 0.09), (8, 0.0, TAU), PLAIN);
        b.floor(Of::Iron, cage + Vec3::Y * 0.08, 0.42, 8, PLAIN);
        b.drum(Of::Iron, cage, (0.42, 0.05), (1.35, 1.75), (8, 0.0, TAU), PLAIN);
        if b.fine {
            for k in 0..8 {
                let a = k as f32 * TAU / 8.0;
                let p = cage + Vec3::new(a.cos() * 0.4, 0.05, a.sin() * 0.4);
                b.beam(Of::Iron, p, p + Vec3::Y * 1.35, (0.035, 0.035), PLAIN);
            }
        }
    }
}

/// How high one stands here, over the floor of the den.
fn stands(round: Round, at: Vec2) -> f32 {
    gallery(round, at).unwrap_or(0.0)
}

type Part = (&'static str, Vec3, fn(&mut Build, Round));
const PARTS: [Part; 2] = [("The thieves' tower", Vec3::new(0.0, 12.0, 0.0), tower), ("The thieves' ring wall", Vec3::new(0.0, 4.0, 0.0), ring)];

/// What walks and halts somebody in the den of this world.
#[derive(Default)]
pub(crate) struct DenWalk {
    /// Its middle in the scene, how high its floor lies, and where the way in is.
    place: Option<(Vec2, f32, f32)>,
    pub walls: Barriers,
}

impl DenWalk {
    fn new(middle: Vec2, floor: f32, gate: f32, cuts: &Cuts) -> Self {
        let mut walls = cuts.walls(middle);
        let round = Round { gate };
        // the rail of the gallery and of its landing; nobody gets in below them
        let spread = (WINDS.1 - WINDS.0) / 40.0;
        let rail = |a: f32, far: f32| middle + round.at(a, far, 0.0).xz();
        for k in 0..40 {
            walls.wall(rail(WINDS.0 + spread * k as f32, GALLERY.1), rail(WINDS.0 + spread * (k + 1) as f32, GALLERY.1), 0.08);
        }
        walls.wall(rail(LANDING.0, GALLERY.1), rail(LANDING.0, LANDING_OUT), 0.08);
        walls.wall(rail(LANDING.0, LANDING_OUT), rail(LANDING.1, LANDING_OUT), 0.08);
        walls.wall(rail(LANDING.1, LANDING_OUT), rail(LANDING.1, GALLERY.0 - 0.4), 0.08);
        walls.round(middle, FOOT - 0.1);
        Self { place: Some((middle, floor, gate)), walls }
    }

    /// The den with all that stands in it.
    #[cfg(test)]
    pub(crate) fn whole(middle: Vec2, floor: f32, gate: f32) -> Self {
        let mut cuts = Cuts::default();
        for part in PARTS {
            let mut b = Build::new(true);
            part.2(&mut b, Round { gate });
            b.parts.iter().for_each(|shape| cuts.add(shape, |at| stands(Round { gate }, at)));
        }
        cuts.fill();
        Self::new(middle, floor, gate, &cuts)
    }

    /// The height of the gallery at a place in the scene.
    pub(crate) fn floor(&self, at: Vec2) -> Option<f32> {
        let (middle, floor, gate) = self.place?;
        gallery(Round { gate }, at - middle).map(|up| floor + up)
    }
}

pub(crate) struct ThievesDenPlugin;

impl Plugin for ThievesDenPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (raise, show, burn).chain());
    }
}

#[derive(Component)]
struct Section {
    fine: bool,
    /// Where its middle is in the scene.
    at: Vec3,
}

#[derive(Component)]
enum Blaze {
    Flame(f32, f32),
    Glow,
}

#[derive(Resource)]
struct Lights {
    glass: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    last: f32,
}

type Forms = (Vec<[Vec<Option<Mesh>>; 2]>, Cuts);

#[allow(clippy::too_many_arguments)]
fn raise(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Option<Res<WorldScene>>,
    there: Query<(), With<Section>>,
    paint: masonry::Paint,
    (mut meshes, mut materials, mut plain, mut images): (ResMut<Assets<Mesh>>, ResMut<Assets<BuildingMaterial>>, ResMut<Assets<StandardMaterial>>, ResMut<Assets<Image>>),
    mut standing: ResMut<crate::barriers::Standing>,
    time: Res<Time<Real>>,
    (mut since, mut job): (Local<f32>, Local<Option<bevy::tasks::Task<Forms>>>),
) {
    if !there.is_empty() {
        *since = 0.0;
        return;
    }
    let (Some(session), Some(scene)) = (session, scene) else { return };
    if session.thieves_den().is_none() {
        return;
    }
    *since += time.delta_secs();
    if paint.is_awaited(*since) {
        return;
    }
    let den = game_core::thieves_den(session.world().map_seed());
    let round = Round { gate: den.gate };
    let task = job.get_or_insert_with(|| {
        bevy::tasks::AsyncComputeTaskPool::get().spawn(async move {
            let mut cuts = Cuts::default();
            let forms = PARTS.iter().map(|part| [true, false].map(|fine| {
                let mut b = Build::new(fine);
                part.2(&mut b, round);
                if fine {
                    b.parts.iter().for_each(|shape| cuts.add(shape, |at| stands(round, at)));
                }
                b.parts.into_iter().map(|part| (!part.indices.is_empty()).then(|| part.mesh())).collect()
            })).collect();
            cuts.fill();
            (forms, cuts)
        })
    });
    let Some((shapes, cuts)) = bevy::tasks::block_on(bevy::tasks::poll_once(task)) else { return };
    *job = None;
    let origin = scene.ground().origin();
    let middle = Vec3::new(den.at.0 - origin.x, den.floor, den.at.1 - origin.y);
    standing.den = DenWalk::new(middle.xz(), den.floor, den.gate, &cuts);
    standing.changes += 1;
    let solid = paint.materials(&mut materials, origin);
    let picture = images.add(panes());
    let glass = plain.add(StandardMaterial {
        base_color_texture: Some(picture.clone()),
        emissive_texture: Some(picture),
        perceptual_roughness: 0.3,
        ..default()
    });
    for (&(name, high, _), forms) in PARTS.iter().zip(shapes) {
        for (fine, parts) in [true, false].into_iter().zip(forms) {
            let root = commands.spawn((Name::new(name), Section { fine, at: middle + high }, Transform::from_translation(middle), Visibility::Hidden)).id();
            for (index, mesh) in parts.into_iter().enumerate() {
                let Some(mesh) = mesh else { continue };
                let part = (Mesh3d(meshes.add(mesh)), ChildOf(root));
                match solid.get(index) {
                    Some(material) => commands.spawn((part, material.clone())),
                    None => commands.spawn((part, MeshMaterial3d(glass.clone()), NotShadowCaster)),
                };
            }
        }
    }
    let flame = plain.add(StandardMaterial {
        base_color: Color::linear_rgb(5.2, 4.2, 3.4),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let glow = plain.add(StandardMaterial {
        base_color: Color::BLACK,
        base_color_texture: Some(images.add(halo())),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        fog_enabled: false,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let (tongues, disc) = (meshes.add(crate::camp_art::flame()), meshes.add(Rectangle::new(1.0, 1.0)));
    for (k, &(a, far, y, size)) in FIRES.iter().enumerate() {
        let at = middle + round.at(a, far, y);
        commands.spawn((Blaze::Flame(k as f32 * 2.3, size), Mesh3d(tongues.clone()), MeshMaterial3d(flame.clone()), Transform::from_translation(at), NotShadowCaster));
        commands.spawn((Blaze::Glow, Mesh3d(disc.clone()), MeshMaterial3d(glow.clone()), Transform::from_translation(at + Vec3::Y * size * 0.5).with_scale(Vec3::splat(size * 9.0)), NotShadowCaster));
    }
    commands.insert_resource(Lights { glass, glow, last: -1.0 });
}

fn show(
    camera: Single<&Transform, With<Camera3d>>,
    mut forms: Query<(&Section, &mut Visibility), Without<Blaze>>,
    mut fires: Query<(&Transform, &mut Visibility), (With<Blaze>, Without<Camera3d>)>,
) {
    for (form, mut visibility) in &mut forms {
        let away = camera.translation.distance(form.at);
        let shown = away < SIGHT && (away < NEAR) == form.fine;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (place, mut visibility) in &mut fires {
        let shown = camera.translation.distance(place.translation) < SIGHT * 0.6;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// The fires leap, and at night they and the windows give light.
fn burn(
    motion: Res<SceneMotion>,
    camera: Single<&Transform, (With<Camera3d>, Without<Blaze>)>,
    lights: Option<ResMut<Lights>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fires: Query<(&Blaze, &mut Transform, &Visibility)>,
) {
    let Some(mut lights) = lights else { return };
    let t = motion.elapsed_seconds();
    for (blaze, mut place, visible) in &mut fires {
        if *visible == Visibility::Hidden {
            continue;
        }
        match blaze {
            Blaze::Flame(own, size) => {
                let leap = 0.9 + 0.16 * (t * 8.0 + own).sin() * (t * 5.1 + own * 3.0).sin();
                place.scale = Vec3::new(*size, size * 1.3 * leap, *size);
                place.rotation = Quat::from_rotation_y(own + 0.5 * (t * 1.3 + own).sin());
            }
            Blaze::Glow => {
                let facing = Transform::from_translation(place.translation).looking_at(camera.translation, Vec3::Y).rotation;
                place.set_if_neq(Transform { rotation: facing, ..*place });
            }
        }
    }
    let night = motion.night();
    if (lights.last - night).abs() < 0.02 {
        return;
    }
    lights.last = night;
    let glow = 0.02 + night * 2.0;
    if let Some(mut material) = materials.get_mut(&lights.glass) {
        material.emissive = LinearRgba::rgb(glow, glow * 0.55, glow * 0.22);
    }
    if let Some(mut material) = materials.get_mut(&lights.glow) {
        let level = night * 0.8;
        material.base_color = LinearRgba::rgb(level, level * 0.48, level * 0.17).into();
    }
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
                build(&mut b, Round { gate: 0.7 });
                let triangles: usize = b.parts.iter().map(|part| part.indices.len() / 3).sum();
                eprintln!("{name}: {triangles} triangles");
                all[usize::from(fine)] += triangles;
                for part in &b.parts {
                    for p in part.positions.iter().map(|p| Vec3::from(*p)) {
                        assert!(p.is_finite() && p.y < 45.0 && p.y > -2.0 && p.xz().length() < 50.0, "{name} at {p}");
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
        assert!(all[1] < 60_000 && all[0] < 14_000, "{all:?}");
    }

    #[test]
    fn one_climbs_the_gallery_to_its_landing() {
        let (gate, floor) = (0.7, 4.0);
        let den = DenWalk::whole(Vec2::new(30.0, -8.0), floor, gate);
        let round = Round { gate };
        let far = (GALLERY.0 + GALLERY.1) * 0.5 + 0.1;
        let place = |a: f32| Vec2::new(30.0, -8.0) + round.at(a, far, 0.0).xz();
        let mut last = floor;
        for k in 0..=400 {
            let a = WINDS.0 - 0.12 + (LANDING.1 - 0.1 - WINDS.0 + 0.12) * k as f32 / 400.0;
            let y = den.floor(place(a)).unwrap_or(floor);
            assert!(y >= last - 0.01 && y < last + 0.48, "{last} then {y} at {a}");
            assert!(!den.walls.block(place(a), 0.3), "something stands on the gallery at {a}");
            last = y;
        }
        assert!((last - floor - UP).abs() < 0.01);
        // and nobody steps off it, walks under it or through the tower
        assert!(den.walls.block(Vec2::new(30.0, -8.0) + round.at(3.0, GALLERY.1, 0.0).xz(), 0.2) && den.walls.block(Vec2::new(30.0, -8.0) + round.at(0.0, FOOT - 0.3, 0.0).xz(), 0.2));
        // the way in is open
        for k in 0..60 {
            assert!(!den.walls.block(Vec2::new(30.0, -8.0) + round.at(0.0, 38.0 - k as f32 * 0.45, 0.0).xz(), 0.35), "{k}");
        }
    }
}
