//! What stands on the field of the Great Fair, made in code: stalls with their wares, the platform of the auction and
//! what is sold there, the mast of the popinjay, the ring of the wrestlers, and the gates and banners of the town.
//!
//! Every piece has its foot at y = 0 and looks towards +z.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;
use game_core::fair;

use crate::{
    camp_art::Piece,
    camp_layout::Store,
    figure::Geo,
    joinery::{FRAME, SAWN},
};

pub(crate) const CREAM: u32 = 0xe9dfc6;
const GOLD: u32 = 0xc79a3a;
const IRON: u32 = 0x3b3a3c;
const ROPE: u32 = 0x9a8560;

/// The platform of the auction: half its width and depth, and how high it is.
pub(crate) const PLATFORM: Vec3 = Vec3::new(3.8, 0.9, 2.3);
/// Its steps, on its left: how far each reaches and how high it is.
pub(crate) const STEPS: [(f32, f32); 2] = [(4.25, 0.6), (4.7, 0.3)];
/// The mast of the popinjay, and where its birds sit: beside the mast, and how high.
pub(crate) const MAST: f32 = 14.0;
pub(crate) const PERCHES: [Vec2; 5] = [Vec2::new(0.0, 14.3), Vec2::new(-1.15, 13.05), Vec2::new(1.15, 13.05), Vec2::new(-1.9, 11.85), Vec2::new(1.9, 11.85)];
/// The rope round the wrestlers.
pub(crate) const RING: f32 = 3.5;

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z)
}

fn round(k: usize, of: usize) -> Vec2 {
    Vec2::from_angle(k as f32 * TAU / of as f32)
}

fn quad(piece: &mut Piece, place: Transform, [a, b, c, d]: [Vec3; 4], hex: u32) {
    piece.add_plain(place, Geo::triangles(&[[a, b, c], [a, c, d]], hex));
}

fn board(piece: &mut Piece, place: Transform, middle: [f32; 3], size: [f32; 3], tint: [f32; 3]) {
    piece.wood.board(place * Transform::from_translation(middle.into()), size.into(), tint);
}

fn lying(radius: f32, long: f32, hex: u32) -> Geo {
    Geo::cylinder(radius, radius, long, 10, hex).turned(Quat::from_rotation_x(FRAC_PI_2))
}

/// A lantern that hangs here: dark by day, and lit at night like the inside of a tent.
fn lantern(piece: &mut Piece, place: Transform, hook: Vec3) {
    let geo = Geo::boxed(Vec3::new(0.15, 0.2, 0.15), 0xffffff, hook - Vec3::Y * 0.3).turned(place.rotation).moved(place.translation);
    piece.inside = std::mem::take(&mut piece.inside).with(geo);
    piece.add_plain(place, Geo::cone(0.14, 0.12, 6, IRON).moved(hook - Vec3::Y * 0.14).with(Geo::boxed(Vec3::new(0.19, 0.03, 0.19), IRON, hook - Vec3::Y * 0.41)));
}

/// A market stall with a striped cloth over it. `kind`: what is sold.
pub(crate) fn stall(piece: &mut Piece, place: Transform, hex: u32, kind: usize) {
    const HALF: f32 = 1.65;
    for x in [-HALF, HALF] {
        for (z, high) in [(1.2, 2.2), (-1.1, 2.1)] {
            piece.pole(place, [Vec3::new(x, -0.5, z), Vec3::new(x, high, z)], [0.05, 0.042], FRAME);
        }
        piece.pole(place, [Vec3::new(x, 2.18, 1.3), Vec3::new(x, 2.72, 0.05)], [0.035, 0.035], FRAME);
        piece.pole(place, [Vec3::new(x, 2.06, -1.2), Vec3::new(x, 2.72, 0.05)], [0.035, 0.035], FRAME);
    }
    piece.pole(place, [Vec3::new(-HALF - 0.1, 2.72, 0.05), Vec3::new(HALF + 0.1, 2.72, 0.05)], [0.04, 0.04], FRAME);
    // the counter, its front of planks, and a shelf at the back
    board(piece, place, [0.0, 0.92, 0.85], [3.2, 0.06, 0.66], SAWN);
    for k in 0..3 {
        board(piece, place, [0.0, 0.2 + 0.26 * k as f32, 1.12], [3.18, 0.24, 0.035], SAWN);
    }
    board(piece, place, [0.0, 0.78, -0.86], [3.0, 0.05, 0.42], SAWN);
    for x in [-1.35, 1.35] {
        board(piece, place, [x, 0.38, -0.86], [0.07, 0.78, 0.38], FRAME);
    }
    let wide = 2.0 * (HALF + 0.16) / 8.0;
    for i in 0..8 {
        let x = |k: f32| -HALF - 0.16 + wide * (i as f32 + k);
        let tint = if i % 2 == 0 { hex } else { CREAM };
        // (the cloth falls in a little between the ridge and its hem)
        let (ridge, belly, hem) = (Vec2::new(2.78, 0.05), Vec2::new(2.42, 0.85), Vec2::new(2.12, 1.55));
        let (rear, low) = (Vec2::new(2.38, -0.7), Vec2::new(2.06, -1.3));
        for (a, b) in [(ridge, belly), (belly, hem), (ridge, rear), (rear, low)] {
            quad(piece, place, [Vec3::new(x(0.0), a.x, a.y), Vec3::new(x(1.0), a.x, a.y), Vec3::new(x(1.0), b.x, b.y), Vec3::new(x(0.0), b.x, b.y)], tint);
        }
        let hang = |k: f32, y: f32| Vec3::new(x(k), y, 1.57);
        quad(piece, place, [hang(0.0, 2.12), hang(1.0, 2.12), hang(1.0, 1.98), hang(0.0, 1.98)], tint);
        piece.add_plain(place, Geo::triangles(&[[hang(0.0, 1.98), hang(1.0, 1.98), hang(0.5, 1.84)]], tint));
    }
    lantern(piece, place, Vec3::new(1.2, 2.2, 1.3));
    wares(piece, place, hex, kind);
}

fn wares(piece: &mut Piece, place: Transform, hex: u32, kind: usize) {
    const DYES: [u32; 7] = [0x8f2f2b, 0x2b4f8f, 0x3f6b3a, 0xb98a2e, 0x5a3566, 0xd8cdb2, 0x7a4a2a];
    let top = 0.95;
    let along = |k: usize, of: usize| -1.35 + 2.7 * (k as f32 + 0.5) / of as f32;
    let dye = |k: usize| DYES[(k * 3 + kind + (hex & 7) as usize) % DYES.len()];
    match kind % 6 {
        // cloth: rolls on the counter, and lengths of it that hang at the back
        0 => {
            for k in 0..9 {
                let (row, x) = (k / 6, along(k % 6, 6) + if k >= 6 { 0.22 } else { 0.0 });
                piece.add_plain(place, lying(0.115, 0.58, dye(k)).moved(Vec3::new(x, top + 0.115 + 0.19 * row as f32, 0.85)));
            }
            for k in 0..5 {
                let x = along(k, 5);
                quad(piece, place, [Vec3::new(x - 0.24, 2.02, -1.06), Vec3::new(x + 0.24, 2.02, -1.06), Vec3::new(x + 0.21, 0.9, -1.0), Vec3::new(x - 0.21, 0.96, -1.0)], dye(k + 2));
            }
        }
        // spices: heaps in bowls, and sacks
        1 => {
            for k in 0..8 {
                let spot = Vec3::new(along(k % 4, 4) + 0.12 * (k / 4) as f32, top, 0.68 + 0.36 * (k / 4) as f32);
                let heap = [0xc2571f, 0xd9a21f, 0x8a3b1a, 0x5b3a1e, 0xb5202a, 0x9c8a3a, 0xe0c56a, 0x40301f][k];
                piece.add_plain(place, Geo::lathe(&[&[(0.08, 0.0), (0.16, 0.05), (0.19, 0.11)]], 10, 0x8a6a48).moved(spot));
                piece.add_plain(place, Geo::cone(0.165, 0.15, 10, heap).moved(spot + Vec3::Y * 0.17));
            }
            piece.store(place * at(-2.35, 0.0, 0.3), Store::Sacks);
        }
        // pots and jugs
        2 => {
            for k in 0..11 {
                let shelf = k >= 7;
                let spot = if shelf { Vec3::new(along(k - 7, 4), 0.81, -0.86) } else { Vec3::new(along(k, 7), top, 0.72 + 0.24 * (k % 2) as f32) };
                let (r, high) = (0.10 + 0.02 * (k % 3) as f32, 0.24 + 0.05 * ((k * 5) % 4) as f32);
                let glaze = [0x9a5a34, 0xb57a48, 0x6e7a4a, 0x8a4a30][k % 4];
                piece.add_plain(place, Geo::lathe(&[&[(r * 0.6, 0.0), (r, high * 0.35), (r * 0.9, high * 0.6), (r * 0.42, high * 0.86), (r * 0.52, high)]], 10, glaze).moved(spot));
            }
            piece.store(place * at(2.3, 0.0, 0.4), Store::Crate);
        }
        // cheese and bread
        3 => {
            for k in 0..8 {
                let (row, x) = (k / 5, along(k % 5, 5));
                piece.add_plain(place, Geo::cylinder(0.19, 0.19, 0.13, 14, if k % 3 == 0 { 0xb23a22 } else { 0xd9ac4a }).moved(Vec3::new(x + 0.1 * row as f32, top + 0.065 + 0.13 * row as f32, 0.95)));
            }
            for k in 0..7 {
                piece.add_plain(place, Geo::ellipsoid(Vec3::new(0.15, 0.075, 0.10), 0xa9713a, Vec3::new(along(k, 7), top + 0.06, 0.62), 0.0, 1));
            }
        }
        // fish from the coast, and barrels of it
        4 => {
            for k in 0..14 {
                let spot = Vec3::new(along(k % 7, 7), top + 0.035, 0.68 + 0.3 * (k / 7) as f32);
                piece.add_plain(place, Geo::ellipsoid(Vec3::new(0.055, 0.035, 0.17), 0x9aa6ad, spot, 0.0, 1).with(Geo::triangles(&[[spot + Vec3::new(0.0, 0.0, -0.14), spot + Vec3::new(0.06, 0.0, -0.25), spot + Vec3::new(-0.06, 0.0, -0.25)]], 0x7d8a92)));
            }
            piece.store(place * at(-2.3, 0.0, 0.5), Store::Barrel);
            piece.store(place * at(-2.35, 0.0, -0.4), Store::Barrel);
        }
        // iron: kettles, and shields on the back wall
        _ => {
            for k in 0..5 {
                let r = 0.13 + 0.03 * (k % 2) as f32;
                piece.add_plain(place, Geo::lathe(&[&[(0.0, 0.0), (r * 0.8, 0.02), (r, r * 0.8), (r * 0.8, r * 1.5), (r * 0.95, r * 1.7)]], 12, if k == 2 { 0x9a6a30 } else { IRON }).moved(Vec3::new(along(k, 5), top, 0.8)));
            }
            for k in 0..3 {
                let shield = Geo::cylinder(0.27, 0.27, 0.04, 16, dye(k)).with(Geo::sphere(0.07, 8, 5, IRON).moved(Vec3::Y * 0.03)).turned(Quat::from_rotation_x(FRAC_PI_2));
                piece.add_plain(place, shield.moved(Vec3::new(along(k, 3), 1.5, -1.0)));
            }
            piece.store(place * at(2.3, 0.0, 0.2), Store::Crate);
        }
    }
}

/// The platform of the auction, with the colours of the town behind it. Its floor is at `PLATFORM.y`.
pub(crate) fn platform(piece: &mut Piece, place: Transform, hex: u32) {
    let Vec3 { x: half, y: high, z: deep } = PLATFORM;
    let planks = 15;
    let wide = 2.0 * half / planks as f32;
    for k in 0..planks {
        board(piece, place, [-half + wide * (k as f32 + 0.5), high - 0.04, 0.0], [wide - 0.02, 0.08, deep * 2.0], SAWN);
    }
    for x in [-half + 0.1, 0.0, half - 0.1] {
        for z in [-deep + 0.1, deep - 0.1] {
            piece.pole(place, [Vec3::new(x, -1.2, z), Vec3::new(x, high - 0.06, z)], [0.09, 0.09], FRAME);
        }
    }
    for k in 0..10 {
        // a cloth along its front and its right side
        let part = |j: f32| -half + 2.0 * half * (k as f32 + j) / 10.0;
        let tint = if k % 2 == 0 { hex } else { CREAM };
        let front = |j: f32, y: f32| Vec3::new(part(j), y, deep + 0.03);
        quad(piece, place, [front(0.0, high), front(1.0, high), front(1.0, -0.25), front(0.0, -0.25)], tint);
        let side = |j: f32, y: f32| Vec3::new(half + 0.03, y, part(j) * deep / half);
        quad(piece, place, [side(0.0, high), side(1.0, high), side(1.0, -0.25), side(0.0, -0.25)], tint);
    }
    let mut from = half;
    for (to, up) in STEPS {
        board(piece, place, [-(from + to) * 0.5, up - 0.05, 0.0], [to - from + 0.04, 0.1, 1.7], SAWN);
        board(piece, place, [-to + 0.03, up * 0.5 - 0.3, 0.0], [0.05, up + 0.5, 1.66], FRAME);
        from = to;
    }
    // the wall of cloth behind it
    for x in [-half + 0.15, half - 0.15] {
        piece.pole(place, [Vec3::new(x, high, -deep + 0.15), Vec3::new(x, high + 3.6, -deep + 0.15)], [0.08, 0.06], FRAME);
        piece.add_plain(place, Geo::sphere(0.11, 8, 6, GOLD).moved(Vec3::new(x, high + 3.68, -deep + 0.15)));
        lantern(piece, place, Vec3::new(x, high + 2.9, -deep + 0.4));
    }
    piece.pole(place, [Vec3::new(-half, high + 3.3, -deep + 0.15), Vec3::new(half, high + 3.3, -deep + 0.15)], [0.05, 0.05], FRAME);
    let strips = 9;
    for k in 0..strips {
        let x = |j: f32| (-1.0 + 2.0 * (k as f32 + j) / strips as f32) * (half - 0.2);
        let tint = if k % 2 == 0 { hex } else { CREAM };
        let fold = |j: f32| -deep + 0.17 + 0.05 * (j * PI).sin();
        for (a, b) in [(0.0, 0.5), (0.5, 1.0)] {
            quad(piece, place, [Vec3::new(x(a), high + 3.3, fold(a)), Vec3::new(x(b), high + 3.3, fold(b)), Vec3::new(x(b), high + 0.7, fold(b)), Vec3::new(x(a), high + 0.7, fold(a))], tint);
        }
        let hem = [Vec3::new(x(0.0), high + 0.7, fold(0.0)), Vec3::new(x(1.0), high + 0.7, fold(1.0)), Vec3::new(x(0.5), high + 0.42, fold(0.5))];
        piece.add_plain(place, Geo::triangles(&[hem], tint));
    }
    // the table of the clerk, with his book
    board(piece, place, [2.75, high + 0.74, -0.7], [1.3, 0.05, 0.6], SAWN);
    for x in [2.2, 3.3] {
        board(piece, place, [x, high + 0.36, -0.7], [0.06, 0.72, 0.5], FRAME);
    }
    piece.add_plain(place, Geo::boxed(Vec3::new(0.42, 0.05, 0.3), 0xe9ddbd, Vec3::new(2.7, high + 0.79, -0.7)));
}

/// The mast of the popinjay. Its bars lie along x.
pub(crate) fn mast(piece: &mut Piece, place: Transform, hex: u32) {
    piece.pole(place, [Vec3::Y * -0.6, Vec3::Y * (MAST * 0.55)], [0.17, 0.13], FRAME);
    piece.pole(place, [Vec3::Y * (MAST * 0.55), Vec3::Y * MAST], [0.13, 0.06], FRAME);
    for (half, y) in [(1.35, PERCHES[1].y - 0.27), (2.1, PERCHES[3].y - 0.27)] {
        piece.pole(place, [Vec3::new(-half, y, 0.0), Vec3::new(half, y, 0.0)], [0.045, 0.045], SAWN);
        for side in [-1.0, 1.0] {
            piece.add_plain(place, Geo::taper(Vec3::new(side * half * 0.92, y, 0.0), Vec3::new(0.0, y + 0.85, 0.0), 0.012, 0.012, ROPE));
        }
    }
    for k in 0..4 {
        let out = Vec2::from_angle((k as f32 + 0.5) * FRAC_PI_2) * 4.2;
        piece.add_plain(place, Geo::taper(Vec3::new(out.x, 0.0, out.y), Vec3::Y * 8.4, 0.016, 0.016, ROPE));
        piece.pole(place, [Vec3::new(out.x * 1.03, -0.4, out.y * 1.03), Vec3::new(out.x * 0.98, 0.28, out.y * 0.98)], [0.05, 0.04], FRAME);
    }
    // cloth wound round its foot
    for k in 0..7 {
        let y = 0.4 + 0.5 * k as f32;
        piece.add_plain(place, Geo::cylinder(0.185, 0.19, 0.25, 10, if k % 2 == 0 { hex } else { CREAM }).moved(Vec3::Y * y));
    }
}

/// One of the wooden birds, with its beak towards +z; its perch is 0.27 below its middle.
pub(crate) fn bird(k: usize) -> Geo {
    let hex = [0xd9a21f, 0x3f7a3a, 0xb5302a, 0x2b5f9f, 0xc2571f][k % 5];
    let large = if k == 0 { 1.25 } else { 1.0 };
    let body = Geo::ellipsoid(Vec3::new(0.12, 0.14, 0.24), hex, Vec3::ZERO, 0.35, 1);
    let head = Geo::sphere(0.10, 8, 6, hex).moved(Vec3::new(0.0, 0.17, 0.17));
    let beak = Geo::cone(0.045, 0.14, 6, 0x3a2a1a).turned(Quat::from_rotation_x(FRAC_PI_2)).moved(Vec3::new(0.0, 0.16, 0.31));
    let tail = Geo::ellipsoid(Vec3::new(0.09, 0.025, 0.21), hex, Vec3::new(0.0, -0.1, -0.34), 0.35, 1);
    let wings = [-1.0, 1.0].map(|side| Geo::ellipsoid(Vec3::new(0.03, 0.09, 0.19), 0xe9dfc6, Vec3::new(side * 0.115, 0.02, -0.03), 0.4, 1));
    let foot = Geo::cylinder(0.02, 0.02, 0.2, 5, 0x3a2a1a).moved(Vec3::Y * -0.18);
    wings.into_iter().fold(body.with(head).with(beak).with(tail).with(foot), Geo::with).scaled(Vec3::splat(large))
}

/// The ring of the wrestlers, open towards +z.
pub(crate) fn ring(piece: &mut Piece, foot: impl Fn(f32, f32) -> Vec3, hex: u32) {
    let posts = 12;
    let still = Transform::IDENTITY;
    let post = |k: usize| {
        let out = Vec2::from_angle(FRAC_PI_2 + (k as f32 + 0.5) * TAU / posts as f32) * RING;
        foot(out.x, out.y)
    };
    for k in 0..posts {
        let here = post(k);
        piece.pole(still, [here - Vec3::Y * 0.3, here + Vec3::Y * 1.1], [0.055, 0.045], FRAME);
        piece.add_plain(still, Geo::cylinder(0.065, 0.065, 0.16, 8, if k % 2 == 0 { hex } else { CREAM }).moved(here + Vec3::Y * 1.0));
        if k + 1 < posts {
            let next = post(k + 1);
            for high in [0.55, 0.95] {
                let (a, b) = (here + Vec3::Y * high, next + Vec3::Y * high);
                let middle = a.midpoint(b) - Vec3::Y * 0.06;
                piece.add_plain(still, Geo::taper(a, middle, 0.018, 0.018, ROPE).with(Geo::taper(middle, b, 0.018, 0.018, ROPE)));
            }
        }
    }
}

/// A gate at an end of the street: one goes through it along z.
pub(crate) fn gate(piece: &mut Piece, place: Transform, hex: u32) {
    for x in [-2.6, 2.6] {
        piece.pole(place, [Vec3::new(x, -0.5, 0.0), Vec3::new(x, 5.3, 0.0)], [0.10, 0.07], FRAME);
        piece.add_plain(place, Geo::sphere(0.12, 8, 6, GOLD).moved(Vec3::new(x, 5.36, 0.0)));
        lantern(piece, place, Vec3::new(x * 0.86, 3.5, 0.0));
        // a long narrow banner outside each post
        let out = x.signum();
        let cloth = |across: f32, y: f32| Vec3::new(x + out * (0.1 + 0.62 * across), y, 0.0);
        piece.pole(place, [Vec3::new(x, 5.0, 0.0), Vec3::new(x + out * 0.8, 5.0, 0.0)], [0.03, 0.025], FRAME);
        quad(piece, place, [cloth(0.0, 4.98), cloth(0.5, 4.98), cloth(0.5, 2.6), cloth(0.0, 2.9)], hex);
        quad(piece, place, [cloth(0.5, 4.98), cloth(1.0, 4.98), cloth(1.0, 2.9), cloth(0.5, 2.6)], CREAM);
    }
    piece.pole(place, [Vec3::new(-2.7, 4.35, 0.0), Vec3::new(2.7, 4.35, 0.0)], [0.06, 0.06], FRAME);
    for k in 0..10 {
        let x = |j: f32| -2.5 + 0.5 * (k as f32 + j);
        let tint = if k % 2 == 0 { hex } else { CREAM };
        quad(piece, place, [Vec3::new(x(0.0), 4.35, 0.02), Vec3::new(x(1.0), 4.35, 0.02), Vec3::new(x(1.0), 3.95, 0.02), Vec3::new(x(0.0), 3.95, 0.02)], tint);
        piece.add_plain(place, Geo::triangles(&[[Vec3::new(x(0.0), 3.95, 0.02), Vec3::new(x(1.0), 3.95, 0.02), Vec3::new(x(0.5), 3.68, 0.02)]], tint));
    }
}

/// How high the tall pole in the middle is where the lines of pennants hang from it.
pub(crate) const POLE: f32 = 8.2;

/// The tall pole in the middle of the fair, on stone steps, with the banners of the town.
pub(crate) fn pole(piece: &mut Piece, place: Transform, hex: u32) {
    for (r, y, high) in [(1.25, -0.05, 0.5), (0.8, 0.32, 0.3)] {
        piece.add_plain(place, Geo::cylinder(r - 0.05, r, high, 8, 0xa59d8f).faceted().moved(Vec3::Y * y));
    }
    piece.pole(place, [Vec3::Y * 0.3, Vec3::Y * 9.6], [0.13, 0.07], FRAME);
    piece.add_plain(place, Geo::sphere(0.19, 10, 8, GOLD).moved(Vec3::Y * 9.75));
    for k in 0..4 {
        let out = Vec2::from_angle(k as f32 * FRAC_PI_2);
        let on = |far: f32, y: f32| Vec3::new(out.x * far, y, out.y * far);
        piece.pole(place, [on(0.0, 7.3), on(1.15, 7.3)], [0.035, 0.03], FRAME);
        quad(piece, place, [on(0.15, 7.28), on(0.62, 7.28), on(0.62, 4.5), on(0.15, 4.8)], if k % 2 == 0 { hex } else { GOLD });
        quad(piece, place, [on(0.62, 7.28), on(1.1, 7.28), on(1.1, 4.8), on(0.62, 4.5)], if k % 2 == 0 { GOLD } else { hex });
        lantern(piece, place, on(0.85, 3.6));
        piece.pole(place, [on(0.0, 3.62), on(0.95, 3.62)], [0.025, 0.02], FRAME);
    }
}

/// A line of pennants from here to there.
pub(crate) fn pennants(piece: &mut Piece, from: Vec3, to: Vec3, hexes: [u32; 2]) {
    let count = (from.distance(to) / 0.62) as usize;
    let sag = from.distance(to) * 0.09;
    let point = |k: f32| {
        let t = k / count as f32;
        from.lerp(to, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t)
    };
    for k in 0..count {
        let (a, b) = (point(k as f32), point(k as f32 + 1.0));
        piece.add_plain(Transform::IDENTITY, Geo::taper(a, b, 0.012, 0.012, ROPE));
        let (left, right) = (a.lerp(b, 0.14), a.lerp(b, 0.86));
        piece.add_plain(Transform::IDENTITY, Geo::triangles(&[[left, right, a.midpoint(b) - Vec3::Y * 0.42]], hexes[k % 2]));
    }
}

/// What is under the hammer, on the floor of the platform. (Horses and the mason are living beings: they are drawn as such.)
pub(crate) fn lot(piece: &mut Piece, place: Transform, kind: u8) {
    match kind {
        fair::L_ENGINE => catapult(piece, place),
        fair::L_SPICES => {
            piece.store(place * at(-1.0, 0.0, -0.3), Store::Sacks);
            piece.store(place * at(0.9, 0.0, -0.5), Store::Barrel);
            for k in 0..5 {
                let spot = Vec3::new(-0.8 + 0.42 * k as f32, 0.0, 0.75 + 0.12 * (k % 2) as f32);
                piece.add_plain(place, Geo::lathe(&[&[(0.12, 0.0), (0.18, 0.12), (0.2, 0.3)]], 10, 0x8a6a48).moved(spot));
                piece.add_plain(place, Geo::cone(0.185, 0.2, 10, [0xc2571f, 0xd9a21f, 0x8a3b1a, 0xb5202a, 0x5b3a1e][k]).moved(spot + Vec3::Y * 0.38));
            }
        }
        fair::L_RELIC => relic(piece, place),
        fair::L_TAPESTRY => tapestry(piece, place),
        fair::L_LION => {
            cage(piece, place);
            piece.add_plain(place * at(0.0, 0.75, 0.0), lion());
        }
        fair::L_MAP => {
            // a slanting desk with the map on it
            board(piece, place, [0.0, 0.5, -0.1], [0.12, 1.0, 0.12], FRAME);
            board(piece, place, [0.0, 0.04, -0.1], [0.9, 0.08, 0.6], FRAME);
            let desk = place * at(0.0, 1.08, 0.0) * Transform::from_rotation(Quat::from_rotation_x(0.6));
            board(piece, desk, [0.0, 0.0, 0.0], [1.7, 0.05, 1.1], SAWN);
            piece.add_plain(desk, Geo::boxed(Vec3::new(1.5, 0.012, 0.95), 0xe5d3a4, Vec3::Y * 0.035));
            for (k, line) in [(-0.5, -0.2, 0.1, 0.1), (0.1, 0.1, 0.5, -0.25), (-0.3, 0.3, 0.3, 0.2)].into_iter().enumerate() {
                let (ax, az, bx, bz) = line;
                piece.add_plain(desk, Geo::taper(Vec3::new(ax, 0.045, az), Vec3::new(bx, 0.045, bz), 0.012, 0.02, [0x4a6a8a, 0x6a4a2a, 0x8f2f2b][k]));
            }
            piece.add_plain(desk, lying(0.05, 1.0, 0xd8c38c).turned(Quat::from_rotation_y(FRAC_PI_2)).moved(Vec3::new(0.0, 0.07, -0.52)));
        }
        fair::L_TOOLS => {
            piece.store(place * at(-0.6, 0.0, -0.2), Store::Cart);
            for k in 0..6 {
                piece.add_plain(place, Geo::boxed(Vec3::new(0.9, 0.09, 0.09), 0x55565a, Vec3::new(1.6, 0.05 + 0.095 * (k / 3) as f32, 0.6 + 0.12 * (k % 3) as f32)));
            }
        }
        _ => {}
    }
}

fn catapult(piece: &mut Piece, place: Transform) {
    for x in [-0.62, 0.62] {
        board(piece, place, [x, 0.5, 0.0], [0.16, 0.2, 3.0], SAWN);
        for z in [-1.1, 1.1] {
            piece.add_plain(place, Geo::cylinder(0.42, 0.42, 0.12, 14, 0x6a4a30).turned(Quat::from_rotation_z(FRAC_PI_2)).moved(Vec3::new(x * 1.32, 0.42, z)));
            piece.add_plain(place, Geo::cylinder(0.09, 0.09, 0.16, 8, IRON).turned(Quat::from_rotation_z(FRAC_PI_2)).moved(Vec3::new(x * 1.35, 0.42, z)));
        }
        board(piece, place, [x, 1.15, 0.35], [0.14, 1.2, 0.16], FRAME);
        piece.wood.beam(place.transform_point(Vec3::new(x, 0.6, 1.35)), place.transform_point(Vec3::new(x, 1.6, 0.4)), 0.11, FRAME);
    }
    for (y, z) in [(0.5, -1.4), (0.5, 1.4), (1.72, 0.35)] {
        board(piece, place, [0.0, y, z], [1.42, 0.17, 0.17], FRAME);
    }
    // the arm, its bowl, and the rope that throws it
    piece.add_plain(place, Geo::cylinder(0.13, 0.13, 1.1, 10, ROPE).turned(Quat::from_rotation_z(FRAC_PI_2)).moved(Vec3::new(0.0, 0.62, 0.1)));
    let tip = Vec3::new(0.0, 1.25, -1.75);
    piece.pole(place, [Vec3::new(0.0, 0.62, 0.15), tip], [0.085, 0.06], SAWN);
    piece.add_plain(place, Geo::lathe(&[&[(0.03, 0.0), (0.2, 0.06), (0.27, 0.2)]], 12, 0x7a5a3a).moved(tip));
    piece.add_plain(place, Geo::sphere(0.17, 8, 6, 0x8b8780).moved(tip + Vec3::Y * 0.2));
}

fn relic(piece: &mut Piece, place: Transform) {
    // a table with a cloth over it
    piece.add_plain(place, Geo::boxed(Vec3::new(1.5, 0.9, 0.9), 0x7a2436, Vec3::Y * 0.45).with(Geo::boxed(Vec3::new(1.54, 0.06, 0.94), CREAM, Vec3::Y * 0.9)));
    // the shrine: a little house of gold
    let (half, deep, wall, ridge) = (0.46, 0.2, 1.34, 1.66);
    piece.add_plain(place, Geo::boxed(Vec3::new(half * 2.0, 0.42, deep * 2.0), GOLD, Vec3::Y * (wall - 0.21)));
    for side in [-1.0, 1.0] {
        let z = side * (deep + 0.03);
        quad(piece, place, [Vec3::new(-half - 0.03, wall - 0.02, z), Vec3::new(half + 0.03, wall - 0.02, z), Vec3::new(half + 0.03, ridge, 0.0), Vec3::new(-half - 0.03, ridge, 0.0)], 0xe0b84a);
        piece.add_plain(place, Geo::triangles(&[[Vec3::new(side * half, wall - 0.02, -deep), Vec3::new(side * half, wall - 0.02, deep), Vec3::new(side * half, ridge, 0.0)]], GOLD));
        for k in 0..5 {
            let gem = [0xa01828, 0x1f5f8f, 0x2f7a4a][k % 3];
            piece.add_plain(place, Geo::sphere(0.035, 6, 5, gem).moved(Vec3::new(-0.34 + 0.17 * k as f32, wall - 0.2, side * (deep + 0.005))));
        }
        // a candle on each side
        let x = side * 0.62;
        piece.add_plain(place, Geo::lathe(&[&[(0.08, 0.0), (0.03, 0.05), (0.03, 0.22), (0.07, 0.25)]], 8, GOLD).with(Geo::cylinder(0.025, 0.025, 0.24, 6, 0xf3ead2).moved(Vec3::Y * 0.36)).moved(Vec3::new(x, 0.93, 0.15)));
        let flame = Geo::boxed(Vec3::new(0.03, 0.07, 0.03), 0xffffff, Vec3::new(x, 1.45, 0.15)).turned(place.rotation).moved(place.translation);
        piece.inside = std::mem::take(&mut piece.inside).with(flame);
    }
    piece.add_plain(place, Geo::boxed(Vec3::new(0.04, 0.26, 0.04), GOLD, Vec3::Y * (ridge + 0.12)).with(Geo::boxed(Vec3::new(0.17, 0.04, 0.04), GOLD, Vec3::Y * (ridge + 0.15))));
}

fn tapestry(piece: &mut Piece, place: Transform) {
    const WIDE: f32 = 3.4;
    const HIGH: f32 = 2.0;
    for x in [-WIDE * 0.5 - 0.1, WIDE * 0.5 + 0.1] {
        piece.pole(place, [Vec3::new(x, 0.0, 0.0), Vec3::new(x, 2.75, 0.0)], [0.06, 0.05], FRAME);
        board(piece, place, [x, 0.05, 0.0], [0.12, 0.1, 0.9], FRAME);
    }
    piece.pole(place, [Vec3::new(-WIDE * 0.5 - 0.25, 2.62, 0.0), Vec3::new(WIDE * 0.5 + 0.25, 2.62, 0.0)], [0.045, 0.045], FRAME);
    // a patch of it, at a depth of its own
    let mut patch = |x: f32, y: f32, w: f32, h: f32, z: f32, hex: u32| {
        let (x, y) = (-WIDE * 0.5 + x * WIDE, 0.55 + y * HIGH);
        let (w, h) = (w * WIDE * 0.5, h * HIGH * 0.5);
        for side in [-1.0, 1.0] {
            quad(piece, place, [Vec3::new(x - w, y - h, z * side), Vec3::new(x + w, y - h, z * side), Vec3::new(x + w, y + h, z * side), Vec3::new(x - w, y + h, z * side)], hex);
        }
    };
    patch(0.5, 0.5, 1.0, 1.0, 0.012, 0x5a1f24);
    patch(0.5, 0.5, 0.955, 0.925, 0.016, 0xb98a2e);
    patch(0.5, 0.5, 0.93, 0.885, 0.020, 0x24405f);
    patch(0.5, 0.14, 0.93, 0.17, 0.024, 0x3f5f34);
    // three knights on horseback, and trees between them
    for k in 0..3 {
        let x = 0.2 + 0.3 * k as f32;
        let hex = [0xa8322c, 0xe6dcc4, 0xc79a3a][k];
        patch(x, 0.34, 0.15, 0.13, 0.028, [0x8a6a48, 0xd8cdb2, 0x5a4030][k]);
        patch(x + 0.075, 0.44, 0.035, 0.13, 0.028, [0x8a6a48, 0xd8cdb2, 0x5a4030][k]);
        for leg in [-0.055, 0.055] {
            patch(x + leg, 0.24, 0.018, 0.11, 0.028, 0x3a2a1a);
        }
        patch(x, 0.52, 0.05, 0.22, 0.032, hex);
        patch(x, 0.67, 0.03, 0.07, 0.032, 0xe0b48c);
        patch(x + 0.045, 0.62, 0.008, 0.46, 0.034, 0xe9dfc6);
        patch(x + 0.15, 0.36, 0.012, 0.3, 0.028, 0x5a4030);
        patch(x + 0.15, 0.6, 0.07, 0.22, 0.030, 0x4f7a3f);
    }
}

/// A cage on wheels, 2.6 long.
fn cage(piece: &mut Piece, place: Transform) {
    let (half, deep) = (1.35, 0.75);
    board(piece, place, [0.0, 0.68, 0.0], [half * 2.0, 0.1, deep * 2.0], SAWN);
    board(piece, place, [0.0, 2.22, 0.0], [half * 2.0 + 0.1, 0.09, deep * 2.0 + 0.1], SAWN);
    for x in [-half, half] {
        for z in [-deep, deep] {
            board(piece, place, [x, 1.45, z], [0.11, 1.55, 0.11], FRAME);
        }
    }
    for k in 1..12 {
        let x = -half + 2.0 * half * k as f32 / 12.0;
        for z in [-deep, deep] {
            piece.add_plain(place, Geo::cylinder(0.02, 0.02, 1.5, 5, IRON).moved(Vec3::new(x, 1.45, z)));
        }
    }
    for k in 1..6 {
        let z = -deep + 2.0 * deep * k as f32 / 6.0;
        for x in [-half, half] {
            piece.add_plain(place, Geo::cylinder(0.02, 0.02, 1.5, 5, IRON).moved(Vec3::new(x, 1.45, z)));
        }
    }
    for x in [-0.85, 0.85] {
        for z in [-deep - 0.1, deep + 0.1] {
            let wheel = Geo::cylinder(0.36, 0.36, 0.09, 14, 0x6a4a30).with(Geo::cylinder(0.08, 0.08, 0.13, 8, IRON)).turned(Quat::from_rotation_x(FRAC_PI_2));
            piece.add_plain(place, wheel.moved(Vec3::new(x, 0.36, z)));
        }
    }
}

/// A lion that stands, its head towards +x and turned to who looks.
fn lion() -> Geo {
    const COAT: u32 = 0xc4935a;
    const MANE: u32 = 0x7a4a24;
    let mut body = Geo::ellipsoid(Vec3::new(0.55, 0.23, 0.2), COAT, Vec3::new(-0.1, 0.62, 0.0), 0.0, 2)
        .with(Geo::ellipsoid(Vec3::new(0.27, 0.27, 0.22), COAT, Vec3::new(0.25, 0.64, 0.0), 0.0, 2))
        .with(Geo::ellipsoid(Vec3::new(0.22, 0.24, 0.2), COAT, Vec3::new(-0.5, 0.6, 0.0), 0.0, 2));
    for (x, z) in [(0.32, 0.12), (0.22, -0.12), (-0.5, 0.12), (-0.4, -0.12)] {
        body = body
            .with(Geo::taper(Vec3::new(x, 0.52, z), Vec3::new(x + 0.02, 0.05, z), 0.085, 0.055, COAT))
            .with(Geo::ellipsoid(Vec3::new(0.10, 0.05, 0.07), COAT, Vec3::new(x + 0.06, 0.05, z), 0.0, 1));
    }
    let tail = Geo::rod(&[Vec3::new(-0.7, 0.68, 0.0), Vec3::new(-0.92, 0.5, 0.05), Vec3::new(-1.0, 0.25, 0.1), Vec3::new(-1.12, 0.2, 0.12)], &[0.035, 0.028, 0.022, 0.02], 6, COAT)
        .with(Geo::ellipsoid(Vec3::new(0.08, 0.05, 0.05), MANE, Vec3::new(-1.16, 0.21, 0.12), 0.0, 1));
    // the head, turned a little towards the front
    let mut head = Geo::ellipsoid(Vec3::new(0.17, 0.16, 0.15), COAT, Vec3::new(0.12, 0.0, 0.0), 0.0, 2)
        .with(Geo::ellipsoid(Vec3::new(0.11, 0.085, 0.09), 0xd9b98a, Vec3::new(0.27, -0.05, 0.0), 0.0, 1))
        .with(Geo::ellipsoid(Vec3::new(0.03, 0.025, 0.04), 0x2a1a14, Vec3::new(0.37, -0.015, 0.0), 0.0, 1));
    for z in [-0.075, 0.075] {
        head = head
            .with(Geo::sphere(0.02, 6, 5, 0x1c1410).moved(Vec3::new(0.265, 0.05, z)))
            .with(Geo::sphere(0.05, 7, 5, COAT).moved(Vec3::new(0.08, 0.16, z * 1.5)));
    }
    for ring in 0..3 {
        for k in 0..11 {
            let out = round(k, 11);
            let (far, back) = (0.17 + 0.045 * ring as f32, -0.02 - 0.12 * ring as f32);
            let tuft = Geo::ellipsoid(Vec3::new(0.13, 0.085, 0.085), if (k + ring) % 3 == 0 { 0x8f5a2c } else { MANE }, Vec3::new(back, out.x * far, out.y * far), 0.0, 1);
            head = head.with(tuft);
        }
    }
    body.with(tail).with(head.turned(Quat::from_rotation_y(-0.65)).moved(Vec3::new(0.5, 0.88, 0.05)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_can_be_made_and_stands_where_it_should() {
        let mut all = Vec::new();
        for kind in 0..6 {
            let mut piece = Piece::default();
            stall(&mut piece, Transform::IDENTITY, 0xa8322c, kind);
            all.push((format!("stall {kind}"), piece, 3.2));
        }
        for kind in 0..fair::N_LOTS as u8 {
            let mut piece = Piece::default();
            lot(&mut piece, Transform::IDENTITY, kind);
            all.push((format!("lot {kind}"), piece, 3.0));
        }
        let mut piece = Piece::default();
        platform(&mut piece, Transform::IDENTITY, 0x2b4f8f);
        all.push(("platform".into(), piece, 5.0));
        let mut piece = Piece::default();
        mast(&mut piece, Transform::IDENTITY, 0x2b4f8f);
        all.push(("mast".into(), piece, 14.6));
        let mut total = 0;
        for (name, piece, reach) in all {
            let parts = piece.mesh_parts();
            let empty = matches!(name.as_str(), "lot 0" | "lot 2");
            assert_eq!(parts.iter().all(Option::is_none), empty, "{name}");
            for mesh in parts.iter().flatten() {
                total += mesh.indices().map_or(0, |indices| indices.len() / 3);
                let Some(bevy::mesh::VertexAttributeValues::Float32x3(at)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("{name}") };
                assert!(at.iter().all(|p| Vec3::from(*p).is_finite() && Vec3::from(*p).length() < reach + 1.5), "{name}");
            }
        }
        eprintln!("{total} triangles");
        assert!(total < 60_000, "{total}");
    }
}
