//! The cloth hall with its belfry, and the house of the weavers, made in code (see code_models.rs). The hall comes first,
//! then the tower, the bell and the golden dragon on top.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use bevy::prelude::*;
use game_core::{CLOTH_HALL, WEAVER};

use crate::{
    code_models::Kit,
    great_harbour::{DEAL, OAK, WORN, chance, facing},
    masonry::{AGED, Build, Of, PLAIN, arch},
};

/// The stone of the hall, and that of its frames: sandstone, a little darker than the limestone of the great cathedral.
const PALE: [f32; 3] = [0.8, 0.765, 0.7];
const TRIM: [f32; 3] = [0.92, 0.885, 0.81];

const TIERS: usize = 4;
pub(crate) const HALL: Kit = Kit { kind: CLOTH_HALL, tiers: TIERS, raise: hall, names, smoke: |_| None };
pub(crate) const HOUSE: Kit = Kit { kind: WEAVER, tiers: TIERS, raise: weaver, names, smoke };

const RED_BRICK: [f32; 3] = [1.0, 0.93, 0.88];
/// Madder, woad, weld, both of these over each other, walnut, and wool as it comes from the sheep.
const DYES: [[f32; 3]; 6] = [[0.95, 0.17, 0.12], [0.16, 0.3, 0.66], [1.12, 0.8, 0.2], [0.24, 0.46, 0.2], [0.42, 0.26, 0.18], [1.15, 1.1, 0.98]];

/// Half as wide as the hall, its front and its back, the foot and the ridge of its roof.
const W: f32 = 8.5;
const FRONT: f32 = 3.2;
const BACK: f32 = -5.2;
const MID: f32 = (FRONT + BACK) * 0.5;
const DEEP: f32 = (FRONT - BACK) * 0.5;
const EAVES: f32 = 6.8;
const RIDGE: f32 = 12.0;
/// Half as wide as the tower, where its middle is, and how high its walls are once it stands.
const T: f32 = 2.5;
const TOWER: Vec3 = Vec3::new(0.0, 0.0, 1.75);
const WALK: f32 = 16.6;
/// The foot of the dragon.
const PERCH: Vec3 = Vec3::new(0.0, 31.35, TOWER.z);

/// What nobody walks through: the middle and half the size of each block, with the front to +y.
pub(crate) fn solid(kind: u8, tier: u8) -> Vec<(Vec2, Vec2)> {
    if kind == CLOTH_HALL {
        return vec![
            (Vec2::new(0.0, MID), Vec2::new(W + 0.1, DEEP + 0.05)),
            (Vec2::new(0.0, TOWER.z), Vec2::splat(T + 0.1)),
            (Vec2::new(-5.6, FRONT + 1.35), Vec2::new(1.4, 0.4)),
            (Vec2::new(5.6, FRONT + 1.35), Vec2::new(1.4, 0.4)),
        ];
    }
    let tier = usize::from(tier).min(TIERS - 1);
    let mut out = vec![(Vec2::new(HOUSE_X, HOUSE_Z), Vec2::new(HOUSES[tier].0, HOUSE_D))];
    out.extend((0..FRAMES[tier]).map(|k| (Vec2::new(2.8, frame_z(k)), Vec2::new(1.1, 0.12))));
    out
}

fn names(part: usize) -> &'static [&'static str] {
    match part {
        k if k == Of::Stone as usize => &["limestone", "ashlar", "stone"],
        k if k == Of::Rough as usize => &["ashlar", "stone", "darkstone"],
        k if k == Of::Slate as usize => &["slate"],
        k if k == Of::Copper as usize => &["copper"],
        k if k == Of::Wood as usize => &["darkwood", "timber"],
        k if k == Of::Brick as usize => &["brick"],
        k if k == Of::Tile as usize => &["tile"],
        k if k == Of::Planks as usize => &["wood", "timber"],
        k if k == Of::Plaster as usize => &["plaster"],
        _ => &[],
    }
}

/// A narrow pointed window in a frame of stone. `at`: the middle of its sill on the wall.
fn lancet(b: &mut Build, at: Transform, half: f32, spring: f32) {
    b.pane(Of::Glass, at, (half, spring), 0.03);
    if !b.fine {
        return;
    }
    b.band(Of::Stone, at, (half, spring), 0.15, (0.0, 0.14), TRIM);
    b.block(Of::Stone, at, Vec3::new(-half - 0.2, -0.14, 0.0), Vec3::new(half + 0.2, 0.0, 0.2), TRIM);
    b.block(Of::Stone, at, Vec3::new(-0.045, 0.0, 0.03), Vec3::new(0.045, spring + half * 1.3, 0.1), TRIM);
    b.block(Of::Stone, at, Vec3::new(-half, spring * 0.62, 0.03), Vec3::new(half, spring * 0.62 + 0.07, 0.09), TRIM);
}

/// An opening with slanting boards, as the bell chambers of towers have.
fn louvre(b: &mut Build, at: Transform, half: f32, spring: f32) {
    b.pane(Of::Iron, at, (half, spring), 0.02);
    b.band(Of::Stone, at, (half, spring), 0.18, (0.0, 0.16), TRIM);
    let n = if b.fine { (spring / 0.36) as usize } else { 0 };
    for k in 0..n {
        let y = 0.1 + 0.36 * k as f32;
        b.block(Of::Wood, at, Vec3::new(-half, y, 0.02), Vec3::new(half, y + 0.17, 0.1), WORN);
    }
}

/// Doors in an arch. `at`: the middle of the threshold.
fn doors(b: &mut Build, at: Transform, half: f32, spring: f32, rims: usize) {
    b.pane(Of::Wood, at, (half, spring), 0.05);
    for k in 0..if b.fine { rims } else { 1 } {
        let k = k as f32;
        b.band(Of::Stone, at, (half + k * 0.2, spring), 0.22, (0.0, 0.16 + k * 0.13), if k as usize % 2 == 0 { TRIM } else { PALE });
    }
    if b.fine {
        b.block(Of::Iron, at, Vec3::new(-0.02, 0.05, 0.05), Vec3::new(0.02, spring + half * 1.4, 0.07), PLAIN);
        for y in [0.25, 0.75] {
            for side in [-1.0f32, 1.0] {
                let (x0, x1) = (side * half * 0.95, side * half * 0.2);
                b.block(Of::Iron, at, Vec3::new(x0.min(x1), spring * y, 0.05), Vec3::new(x0.max(x1), spring * y + 0.08, 0.08), PLAIN);
            }
        }
    }
    b.block(Of::Rough, at, Vec3::new(-half - 0.35, 0.0, 0.0), Vec3::new(half + 0.35, 0.12, 0.62), TRIM);
}

/// Something round on a tower's corner, with a pointed roof and a flag.
fn turret(b: &mut Build, at: Vec3, radius: f32, (foot, top, point): (f32, f32, f32), flag: Option<[f32; 3]>) {
    let sides = if b.fine { 8 } else { 5 };
    let ring = (sides, PI / sides as f32, TAU + PI / sides as f32);
    b.drum(Of::Stone, at, (0.08, radius), (foot - radius * 1.6, foot), ring, AGED);
    b.drum(Of::Stone, at, (radius, radius), (foot, top), ring, PALE);
    b.drum(Of::Stone, at, (radius + 0.09, radius + 0.09), (top - 0.22, top), ring, TRIM);
    b.cone(Of::Slate, at + Vec3::Y * top, radius + 0.17, point - top, sides, PLAIN);
    if b.fine {
        for k in (0..sides).step_by(2) {
            let a = (k as f32 + 0.5) * TAU / sides as f32 + PI / sides as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let slit = facing(at + out * (radius * (PI / sides as f32).cos() + 0.005) + Vec3::Y * (foot + (top - foot) * 0.4), out);
            b.block(Of::Iron, slit, Vec3::new(-0.05, 0.0, -0.02), Vec3::new(0.05, 0.6, 0.01), PLAIN);
        }
    }
    let tip = at + Vec3::Y * (point - 0.1);
    b.block(Of::Gold, Transform::from_translation(tip), Vec3::splat(-0.09), Vec3::splat(0.09), PLAIN);
    if let Some(dye) = flag {
        b.block(Of::Iron, Transform::from_translation(tip), Vec3::new(-0.02, 0.0, -0.02), Vec3::new(0.02, 1.15, 0.02), PLAIN);
        let cloth = [Vec3::new(0.02, 1.12, 0.0), Vec3::new(0.02, 0.62, 0.0), Vec3::new(1.0, 0.86, 0.12)].map(|p| tip + p);
        b.face(Of::Plaster, &cloth, Vec3::Z, dye);
        b.face(Of::Plaster, &cloth, Vec3::NEG_Z, dye);
    }
}

/// A table with cloth for sale, under an awning. `at`: the ground under its middle.
fn counter(b: &mut Build, at: Transform, first: usize) {
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    b.block(Of::Planks, at, Vec3::new(-1.35, 0.76, -0.38), Vec3::new(1.35, 0.84, 0.38), DEAL);
    for (x, z) in [(-1.25, -0.3), (1.25, -0.3), (-1.25, 0.3), (1.25, 0.3)] {
        b.beam(Of::Wood, p(x, 0.0, z), p(x, 0.78, z), (0.08, 0.08), OAK);
    }
    // rolls on their side, and lengths that hang over the edge
    let n = if b.fine { 7 } else { 3 };
    for k in 0..n {
        let x = -1.12 + 2.24 * k as f32 / (n - 1) as f32;
        let (dye, thick) = (DYES[(k + first) % DYES.len()], 0.2 + 0.07 * chance(k + first, 201));
        b.beam(Of::Plaster, p(x, 0.84 + thick * 0.5, -0.33), p(x, 0.84 + thick * 0.5, 0.27), (thick, thick), dye);
        if b.fine && k % 2 == 0 {
            b.block(Of::Plaster, at, Vec3::new(x - 0.12, 0.36, 0.385), Vec3::new(x + 0.12, 0.86, 0.41), dye);
            b.beam(Of::Plaster, p(x + 0.17, 0.96 + thick, -0.3), p(x + 0.17, 0.96 + thick, 0.22), (0.17, 0.17), DYES[(k + first + 2) % DYES.len()]);
        }
    }
    // the awning, striped
    let stripes = if b.fine { 8 } else { 2 };
    for k in 0..stripes {
        let (x0, x1) = (-1.55 + 3.1 * k as f32 / stripes as f32, -1.55 + 3.1 * (k + 1) as f32 / stripes as f32);
        let dye = if k % 2 == 0 { DYES[first % 4] } else { DYES[5] };
        let sheet = [p(x0, 2.5, -0.75), p(x1, 2.5, -0.75), p(x1, 2.05, 0.75), p(x0, 2.05, 0.75)];
        b.face(Of::Plaster, &sheet, Vec3::Y, dye);
        b.face(Of::Plaster, &sheet, Vec3::NEG_Y, dye.map(|c| c * 0.7));
        b.face(Of::Plaster, &[p(x0, 2.05, 0.75), p(x1, 2.05, 0.75), p((x0 + x1) * 0.5, 1.83, 0.76)], at.rotation * Vec3::Z, dye);
    }
    for x in [-1.5, 1.5] {
        b.beam(Of::Wood, p(x, 0.0, 0.72), p(x, 2.07, 0.72), (0.08, 0.08), OAK);
        b.beam(Of::Wood, p(x, 0.0, -0.72), p(x, 2.5, -0.72), (0.08, 0.08), OAK);
    }
}

/// Low battlements along x on top of a wall.
fn parapet(b: &mut Build, at: Transform, (x0, x1): (f32, f32), y: f32) {
    b.block(Of::Brick, at, Vec3::new(x0, y, -0.32), Vec3::new(x1, y + 0.42, 0.0), RED_BRICK);
    let n = if b.fine { ((x1 - x0) / 0.92).round() as usize } else { 0 };
    for k in 0..n {
        let x = x0 + (x1 - x0) * (k as f32 + 0.5) / n as f32;
        b.block(Of::Brick, at, Vec3::new(x - 0.27, y + 0.42, -0.32), Vec3::new(x + 0.27, y + 0.9, 0.0), RED_BRICK);
        b.block(Of::Stone, at, Vec3::new(x - 0.31, y + 0.9, -0.37), Vec3::new(x + 0.31, y + 1.0, 0.05), TRIM);
    }
}

/// One of the long halls beside the tower.
fn wing(b: &mut Build, side: f32) {
    let wall = |x: f32, y: f32| Transform::from_xyz(side * x, y, FRONT);
    let bay = (W - T) / 4.0;
    for k in 0..4 {
        let x = T + bay * (k as f32 + 0.5);
        lancet(b, wall(x, 4.15), 0.4, 1.35);
        match k {
            1 | 3 => doors(b, wall(x, 0.0), 0.5, 1.35, 1),
            _ => lancet(b, wall(x, 1.05), 0.4, 0.9),
        }
        if b.fine {
            // flat pillars between the bays
            let x = T + bay * (k + 1) as f32;
            b.block(Of::Stone, wall(x.min(W - 0.16), 0.0), Vec3::new(-0.16, 0.7, 0.0), Vec3::new(0.16, EAVES - 0.2, 0.12), PALE);
        }
    }
    parapet(b, Transform::from_xyz(0.0, 0.0, FRONT + 0.16), if side < 0.0 { (-W, -T) } else { (T, W) }, EAVES);
    turret(b, Vec3::new(side * W, 0.0, FRONT), 0.62, (5.6, 9.3, 12.1), Some(DYES[if side < 0.0 { 0 } else { 2 }]));
    turret(b, Vec3::new(side * W, 0.0, BACK), 0.5, (5.9, 8.5, 10.7), None);
    counter(b, Transform::from_xyz(side * 5.6, 0.0, FRONT + 1.35), if side < 0.0 { 0 } else { 1 });
    // little windows in the roof
    for k in 0..if b.fine { 3 } else { 0 } {
        let x = side * (3.9 + 1.75 * k as f32);
        let at = Transform::from_xyz(x, 8.05, 1.55);
        b.block(Of::Wood, at, Vec3::new(-0.34, 0.0, -1.2), Vec3::new(0.34, 0.8, 0.62), WORN);
        b.block(Of::Glass, at, Vec3::new(-0.2, 0.14, 0.6), Vec3::new(0.2, 0.66, 0.64), PLAIN);
        for s in [-1.0, 1.0] {
            b.face(Of::Slate, &[at * Vec3::new(s * 0.46, 0.72, 0.76), at * Vec3::new(s * 0.46, 0.72, -1.4), at * Vec3::new(0.0, 1.3, -1.6), at * Vec3::new(0.0, 1.3, 0.76)], Vec3::new(s, 1.0, 0.0), PLAIN);
        }
        b.face(Of::Wood, &[at * Vec3::new(-0.36, 0.78, 0.62), at * Vec3::new(0.36, 0.78, 0.62), at * Vec3::new(0.0, 1.27, 0.62)], Vec3::Z, WORN);
    }
    // the gable goes up in steps
    let end = facing(Vec3::new(side * W, 0.0, MID), Vec3::X * side);
    b.stepped(Of::Brick, end, DEEP, (EAVES, RIDGE), 6, RED_BRICK);
    for x in [-2.4, 0.0, 2.4] {
        lancet(b, end * Transform::from_xyz(x, 4.15, 0.0), 0.42, 1.35);
        lancet(b, end * Transform::from_xyz(x, 1.05, 0.0), 0.4, 0.9);
    }
    for (x, y) in [(-1.05, 7.7), (1.05, 7.7), (0.0, 9.9)] {
        lancet(b, end * Transform::from_xyz(x, y, 0.0), 0.3, 0.85);
    }
}

/// The square tower, up to where one walks round.
fn tower(b: &mut Build, tier: usize) {
    let high = if tier == 0 { 8.3 } else { WALK };
    let here = Transform::from_translation(TOWER);
    b.block(Of::Brick, here, Vec3::new(-T, -0.3, -T), Vec3::new(T, high, T), RED_BRICK);
    b.block(Of::Rough, here, Vec3::new(-T - 0.12, -0.3, -T - 0.12), Vec3::new(T + 0.12, 0.8, T + 0.12), PALE);
    // stone on its corners, thinner as it goes up
    let steps: &[(f32, f32, f32)] = if tier == 0 { &[(0.0, 8.3, 0.2)] } else { &[(0.0, 6.9, 0.3), (6.9, 11.6, 0.2), (11.6, WALK - 0.6, 0.12)] };
    for &(y0, y1, out) in steps {
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let at = here * Transform::from_xyz(x * (T - 0.3), 0.0, z * (T - 0.3));
            b.block(Of::Stone, at, Vec3::new(-0.32 - out, y0, -0.32 - out), Vec3::new(0.32 + out, y1, 0.32 + out), PALE);
        }
    }
    let front = here * Transform::from_xyz(0.0, 0.0, T);
    doors(b, front, 0.95, 1.75, 3);
    // the arms of the town over the door
    b.block(Of::Stone, front, Vec3::new(-0.75, 4.15, 0.0), Vec3::new(0.75, 5.95, 0.12), TRIM);
    let shield: Vec<Vec3> = [(-0.5, 5.7), (-0.5, 4.95), (-0.28, 4.55), (0.0, 4.35), (0.28, 4.55), (0.5, 4.95), (0.5, 5.7)].map(|(x, y)| front * Vec3::new(x, y, 0.15)).to_vec();
    b.face(Of::Plaster, &shield, Vec3::Z, DYES[2]);
    b.block(Of::Iron, front, Vec3::new(-0.1, 4.6, 0.14), Vec3::new(0.1, 5.5, 0.18), PLAIN);
    b.block(Of::Iron, front, Vec3::new(-0.34, 5.1, 0.14), Vec3::new(0.34, 5.28, 0.18), PLAIN);
    if tier == 0 {
        // a roof of boards until it goes on, and the hoist of the masons
        b.drum(Of::Planks, TOWER, ((T + 0.35) * 2f32.sqrt(), 0.05), (high, high + 2.1), (4, FRAC_PI_4, TAU + FRAC_PI_4), WORN);
        b.beam(Of::Wood, Vec3::new(1.5, high + 0.2, TOWER.z), Vec3::new(1.5, high + 2.5, TOWER.z), (0.2, 0.2), OAK);
        b.beam(Of::Wood, Vec3::new(1.5, high + 2.4, TOWER.z - 0.8), Vec3::new(1.5, high + 2.75, TOWER.z + 3.6), (0.16, 0.2), OAK);
        b.beam(Of::Planks, Vec3::new(1.5, 3.2, TOWER.z + 3.5), Vec3::new(1.5, high + 2.7, TOWER.z + 3.5), (0.04, 0.04), [2.3, 1.95, 1.35]);
        b.block(Of::Stone, Transform::from_xyz(1.5, 2.7, TOWER.z + 3.5), Vec3::splat(-0.28), Vec3::new(0.28, 0.24, 0.28), PALE);
        return;
    }
    for (k, out) in [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X].into_iter().enumerate() {
        let side = facing(TOWER + out * T, out);
        for x in [-0.85, 0.85] {
            louvre(b, side * Transform::from_xyz(x, 12.2, 0.0), 0.42, 2.1);
        }
        for y in [11.35, WALK - 0.75] {
            b.block(Of::Stone, side, Vec3::new(-T - 0.14, y, -0.1), Vec3::new(T + 0.14, y + 0.24, 0.2), TRIM);
        }
        if k == 0 && tier == 3 {
            dial(b, side * Transform::from_xyz(0.0, 8.75, 0.0));
        } else {
            for x in [-0.85, 0.85] {
                lancet(b, side * Transform::from_xyz(x, if k == 0 { 7.1 } else { 8.4 }, 0.0), 0.36, if k == 0 { 2.5 } else { 1.6 });
            }
        }
    }
    b.crown(TOWER, T, WALK);
    b.face(Of::Rough, &[(-T, -T), (T, -T), (T, T), (-T, T)].map(|(x, z)| TOWER + Vec3::new(x, WALK + 0.02, z)), Vec3::Y, PALE);
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        turret(b, TOWER + Vec3::new(x * (T + 0.1), 0.0, z * (T + 0.1)), 0.5, (15.6, 19.1, 21.4), None);
    }
}

/// The great clock, with one hand.
fn dial(b: &mut Build, at: Transform) {
    let n = if b.fine { 24 } else { 10 };
    let rim: Vec<Vec3> = (0..n).map(|k| at * Vec3::new((k as f32 * TAU / n as f32).cos() * 1.2, (k as f32 * TAU / n as f32).sin() * 1.2, 0.06)).collect();
    b.face(Of::Plaster, &rim, at.rotation * Vec3::Z, [0.09, 0.14, 0.32]);
    b.ring(Of::Gold, at, (1.18, 1.36), (0.0, 0.16), n, PLAIN);
    for k in 0..if b.fine { 12 } else { 0 } {
        let tick = at * Transform::from_rotation(Quat::from_rotation_z(k as f32 * TAU / 12.0));
        b.block(Of::Gold, tick, Vec3::new(-0.04, 0.86, 0.06), Vec3::new(0.04, 1.1, 0.1), PLAIN);
    }
    let hand = at * Transform::from_rotation(Quat::from_rotation_z(-0.9));
    b.block(Of::Gold, hand, Vec3::new(-0.05, -0.25, 0.1), Vec3::new(0.05, 0.86, 0.14), PLAIN);
}

/// The open chamber of the great bell on top of the tower, and its roof.
fn belfry(b: &mut Build, tier: usize) {
    const R: f32 = 1.8;
    let (foot, top) = (WALK + 1.2, WALK + 5.9);
    let eight = (8, PI / 8.0, TAU + PI / 8.0);
    b.drum(Of::Stone, TOWER, (R + 0.1, R + 0.1), (WALK, foot), eight, PALE);
    b.drum(Of::Stone, TOWER, (R + 0.2, R + 0.2), (foot - 0.2, foot), eight, TRIM);
    b.floor(Of::Rough, TOWER + Vec3::Y * foot, R + 0.2, 16, PALE);
    let (flat, half) = (R * (PI / 8.0).cos(), R * (PI / 8.0).sin());
    let line = arch(0.42, 2.9, if b.fine { 4 } else { 1 });
    for k in 0..8 {
        let a = k as f32 * FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.pierced(Of::Stone, facing(TOWER + out * flat + Vec3::Y * foot, out), (-half, half), top - foot, &line, 0.26, PALE);
    }
    b.drum(Of::Stone, TOWER, (R + 0.14, R + 0.24), (top, top + 0.3), eight, TRIM);
    b.face(Of::Wood, &(0..8).map(|k| TOWER + Vec3::new((k as f32 * FRAC_PI_4).cos() * R, top - 0.05, (k as f32 * FRAC_PI_4).sin() * R)).collect::<Vec<_>>(), Vec3::NEG_Y, WORN);
    // the bell, of bronze, on its beam
    let n = if b.fine { 14 } else { 7 };
    let hung = TOWER + Vec3::Y * (foot + 1.1);
    for (r0, r1, y0, y1) in [(0.98, 0.84, 0.0, 0.22), (0.84, 0.66, 0.22, 0.8), (0.66, 0.55, 0.8, 1.35), (0.55, 0.12, 1.35, 1.62)] {
        b.drum(Of::Gold, hung, (r0, r1), (y0, y1), (n, 0.0, TAU), [0.6, 0.47, 0.36]);
    }
    b.beam(Of::Wood, hung + Vec3::new(-1.7, 1.75, 0.0), hung + Vec3::new(1.7, 1.75, 0.0), (0.26, 0.3), OAK);
    let roof = top + 0.3;
    if tier == 2 {
        b.cone(Of::Slate, TOWER + Vec3::Y * roof, R + 0.45, 3.4, 8, PLAIN);
        b.block(Of::Gold, Transform::from_translation(TOWER + Vec3::Y * (roof + 3.3)), Vec3::splat(-0.13), Vec3::splat(0.13), PLAIN);
        return;
    }
    // a tall point in two parts, with golden edges
    let (waist, second) = (roof + 1.7, roof + 3.0);
    b.drum(Of::Slate, TOWER, (R + 0.45, 1.0), (roof, waist), eight, PLAIN);
    b.drum(Of::Copper, TOWER, (0.85, 0.85), (waist, second), eight, PLAIN);
    b.drum(Of::Gold, TOWER, (1.05, 1.25), (second - 0.16, second), eight, PLAIN);
    b.drum(Of::Slate, TOWER, (1.22, 0.05), (second, PERCH.y - 0.85), eight, PLAIN);
    for k in 0..if b.fine { 8 } else { 0 } {
        let a = PI / 8.0 + k as f32 * FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.beam(Of::Gold, TOWER + out * 1.22 + Vec3::Y * second, TOWER + out * 0.06 + Vec3::Y * (PERCH.y - 0.9), (0.07, 0.07), PLAIN);
        b.beam(Of::Gold, TOWER + out * (R + 0.45) + Vec3::Y * roof, TOWER + out + Vec3::Y * waist, (0.07, 0.07), PLAIN);
        b.pinnacle(TOWER + out * (R + 0.42) + Vec3::Y * roof, 0.12, 0.5, 0.9);
    }
    b.block(Of::Gold, Transform::from_translation(PERCH - Vec3::Y * 0.7), Vec3::splat(-0.24), Vec3::splat(0.24), PLAIN);
    b.block(Of::Iron, Transform::from_translation(PERCH), Vec3::new(-0.05, -0.6, -0.05), Vec3::new(0.05, 0.1, 0.05), PLAIN);
}

/// The whole of it, the front to z.
fn hall(tier: usize, fine: bool) -> Build {
    let mut own = Build::new(fine);
    let b = &mut own;
    let here = Transform::IDENTITY;
    b.block(Of::Brick, here, Vec3::new(-W, -0.3, BACK), Vec3::new(W, EAVES, FRONT), RED_BRICK);
    b.block(Of::Rough, here, Vec3::new(-W - 0.1, -0.3, BACK - 0.1), Vec3::new(W + 0.1, 0.7, FRONT + 0.1), PALE);
    for (y, high, out) in [(3.45, 0.22, 0.14), (EAVES - 0.2, 0.22, 0.2)] {
        b.block(Of::Stone, here, Vec3::new(-W - out, y, BACK - out), Vec3::new(W + out, y + high, FRONT + out), TRIM);
    }
    b.slopes(Of::Slate, Transform::from_xyz(0.0, 0.0, MID), (-W + 0.1, W - 0.1), DEEP - 0.12, (EAVES, RIDGE));
    for side in [-1.0, 1.0] {
        wing(b, side);
    }
    let behind = |x: f32, y: f32| facing(Vec3::new(x, y, BACK), Vec3::NEG_Z);
    for k in 0..if fine { 8 } else { 4 } {
        let n = if fine { 8.0 } else { 4.0 };
        lancet(b, behind(-W + 2.0 * W * (k as f32 + 0.5) / n, 4.15), 0.4, 1.35);
    }
    doors(b, behind(-4.2, 0.0), 0.8, 1.45, 2);
    doors(b, behind(4.2, 0.0), 0.8, 1.45, 2);
    tower(b, tier);
    if tier >= 2 {
        belfry(b, tier);
    }
    if tier == 3 {
        dragon(b, Transform::from_translation(PERCH));
    }
    own
}

/// The dragon of gilded copper that crusaders are said to have brought home. It stands at `at` and looks along x.
fn dragon(b: &mut Build, at: Transform) {
    let sides = if b.fine { 8 } else { 4 };
    // from the tip of the tail over the back to the snout: where, and how thick
    let spine: [(Vec3, f32); 13] = [
        (Vec3::new(-2.1, 1.35, 0.1), 0.015), (Vec3::new(-2.0, 0.98, 0.16), 0.05), (Vec3::new(-1.72, 0.62, 0.05), 0.085), (Vec3::new(-1.32, 0.48, -0.1), 0.13), (Vec3::new(-0.86, 0.52, -0.04), 0.2),
        (Vec3::new(-0.36, 0.62, 0.0), 0.29), (Vec3::new(0.12, 0.72, 0.0), 0.32), (Vec3::new(0.52, 0.95, 0.0), 0.24), (Vec3::new(0.72, 1.32, 0.0), 0.165), (Vec3::new(0.82, 1.68, 0.0), 0.14),
        (Vec3::new(1.06, 1.93, 0.0), 0.19), (Vec3::new(1.34, 1.88, 0.0), 0.13), (Vec3::new(1.58, 1.8, 0.0), 0.05),
    ];
    let ring = |k: usize| {
        let along = (spine[(k + 1).min(12)].0 - spine[k.max(1) - 1].0).normalize();
        let side = along.cross(Vec3::Y).normalize_or(Vec3::Z);
        let up = side.cross(along);
        let turn = |j: usize| j as f32 * TAU / sides as f32;
        (0..sides).map(|j| spine[k].0 + (side * turn(j).cos() + up * turn(j).sin() * 1.12) * spine[k].1).collect::<Vec<Vec3>>()
    };
    for k in 0..12 {
        let (a, c, middle) = (ring(k), ring(k + 1), (spine[k].0 + spine[k + 1].0) * 0.5);
        for j in 0..sides {
            let n = (j + 1) % sides;
            b.face(Of::Gold, &[a[j], c[j], c[n], a[n]].map(|p| at * p), (a[j] + c[n]) * 0.5 - middle, PLAIN);
        }
        // the comb on its back
        if b.fine && (2..10).contains(&k) {
            let along = (spine[k + 1].0 - spine[k].0).normalize();
            let up = Vec3::Z.cross(along).normalize();
            let foot = middle + up * (spine[k].1 + spine[k + 1].1) * 0.54;
            let tooth = [foot - along * 0.13, foot + along * 0.13, foot + up * 0.24 - along * 0.1].map(|p| at * p);
            b.face(Of::Gold, &tooth, Vec3::Z, PLAIN);
            b.face(Of::Gold, &tooth, Vec3::NEG_Z, PLAIN);
        }
    }
    // the lower jaw, the tongue and the ears
    let p = |x: f32, y: f32, z: f32| at * Vec3::new(x, y, z);
    b.beam(Of::Gold, p(1.12, 1.76, 0.0), p(1.5, 1.62, 0.0), (0.13, 0.06), PLAIN);
    b.beam(Of::Gold, p(1.4, 1.71, 0.0), p(1.86, 1.68, 0.0), (0.05, 0.03), PLAIN);
    for side in [-1.0f32, 1.0] {
        b.beam(Of::Gold, p(1.0, 2.02, side * 0.1), p(0.76, 2.32, side * 0.17), (0.06, 0.05), PLAIN);
        // a leg before and one behind
        for (x, lean) in [(0.3, 0.12), (-0.42, -0.1)] {
            b.beam(Of::Gold, p(x, 0.55, side * 0.2), p(x + lean, 0.24, side * 0.3), (0.15, 0.15), PLAIN);
            b.beam(Of::Gold, p(x + lean, 0.27, side * 0.3), p(x + lean * 0.4, 0.04, side * 0.22), (0.09, 0.09), PLAIN);
            b.beam(Of::Gold, p(x + lean * 0.4 - 0.05, 0.03, side * 0.22), p(x + lean * 0.4 + 0.24, 0.03, side * 0.24), (0.13, 0.06), PLAIN);
        }
        // a wing: fingers of bone with skin between them
        let root = p(0.2, 0.98, side * 0.2);
        let tips = [p(0.62, 2.35, side * 0.95), p(-0.12, 2.42, side * 1.35), p(-0.78, 2.0, side * 1.4), p(-1.12, 1.42, side * 1.05), p(-0.62, 0.86, side * 0.3)];
        for pair in tips.windows(2) {
            let hollow = (pair[0] + pair[1]) * 0.5 + (root - (pair[0] + pair[1]) * 0.5) * 0.2;
            for skin in [[root, pair[0], hollow], [root, hollow, pair[1]]] {
                b.face(Of::Gold, &skin, Vec3::Z * side, [0.86; 3]);
                b.face(Of::Gold, &skin, Vec3::Z * -side, [0.86; 3]);
            }
        }
        for tip in &tips[..4] {
            b.beam(Of::Gold, root, *tip, (0.055, 0.055), PLAIN);
        }
    }
    b.block(Of::Gold, at, Vec3::new(-0.5, -0.06, -0.3), Vec3::new(0.62, 0.02, 0.3), PLAIN);
}

/// The weavers' house: half its width, how high its walls are, and how much its roof adds.
const HOUSES: [(f32, f32, f32); TIERS] = [(1.65, 2.35, 1.7), (1.95, 2.55, 1.85), (2.2, 4.5, 2.1), (2.4, 4.8, 2.5)];
const HOUSE_X: f32 = -0.9;
const HOUSE_Z: f32 = 0.05;
const HOUSE_D: f32 = 1.5;
/// How many frames with cloth stand beside it.
const FRAMES: [usize; TIERS] = [1, 2, 3, 3];
fn frame_z(k: usize) -> f32 {
    0.9 - 1.05 * k as f32
}

fn smoke(tier: usize) -> Option<Vec3> {
    let (w, high, rise) = HOUSES[tier];
    Some(Vec3::new(HOUSE_X - w + 0.5, high + rise + 0.95, HOUSE_Z - 0.35))
}

/// A long frame on which cloth is stretched to dry.
fn tenter(b: &mut Build, z: f32, dye: [f32; 3]) {
    let (x0, x1) = (1.8, 3.8);
    for k in 0..3 {
        let x = x0 + (x1 - x0) * k as f32 / 2.0;
        b.beam(Of::Wood, Vec3::new(x, 0.0, z), Vec3::new(x, 1.92, z), (0.09, 0.09), OAK);
    }
    for y in [0.42, 1.82] {
        b.beam(Of::Wood, Vec3::new(x0 - 0.12, y, z), Vec3::new(x1 + 0.12, y, z), (0.06, 0.07), DEAL);
    }
    // it sags a little between the hooks
    let n = if b.fine { 9 } else { 1 };
    let fine = b.fine;
    let belly = |k: usize| if fine { 0.05 * ((k as f32 * 1.9).sin() + 0.4) } else { 0.0 };
    for k in 0..n {
        let x = |k: usize| x0 + 0.06 + (x1 - x0 - 0.12) * k as f32 / n as f32;
        let row = |y: f32, out: f32| [Vec3::new(x(k), y, z + out * belly(k)), Vec3::new(x(k + 1), y, z + out * belly(k + 1))];
        let (top, middle, low) = (row(1.78, 0.0), row(1.1, 1.0), row(0.46, 0.0));
        for side in [-1.0f32, 1.0] {
            let off = Vec3::Z * side * 0.05;
            for (up, down) in [(top, middle), (middle, low)] {
                b.face(Of::Plaster, &[down[0] + off, down[1] + off, up[1] + off, up[0] + off], Vec3::Z * side, dye);
            }
        }
    }
}

/// A loom in the open air, with a piece of cloth on it. `at`: the ground under its middle.
fn loom(b: &mut Build, at: Transform, dye: [f32; 3]) {
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    for x in [-0.62, 0.62] {
        b.beam(Of::Wood, p(x, 0.0, -0.4), p(x, 1.65, -0.4), (0.1, 0.1), OAK);
        b.beam(Of::Wood, p(x, 0.0, 0.4), p(x, 0.95, 0.4), (0.1, 0.1), OAK);
        b.beam(Of::Wood, p(x, 0.75, -0.45), p(x, 0.75, 0.45), (0.08, 0.1), OAK);
        b.beam(Of::Wood, p(x, 1.6, -0.45), p(x, 1.6, 0.25), (0.08, 0.1), OAK);
    }
    for (y, z, thick) in [(1.6, -0.4, 0.12), (0.84, 0.4, 0.17), (0.82, -0.4, 0.2), (1.58, 0.1, 0.07)] {
        b.beam(Of::Planks, p(-0.72, y, z), p(0.72, y, z), (thick, thick), DEAL);
    }
    b.face(Of::Plaster, &[p(-0.5, 0.92, -0.4), p(0.5, 0.92, -0.4), p(0.5, 0.94, 0.05), p(-0.5, 0.94, 0.05)], Vec3::Y, DYES[5]);
    b.face(Of::Plaster, &[p(-0.5, 0.94, 0.05), p(0.5, 0.94, 0.05), p(0.5, 0.94, 0.42), p(-0.5, 0.94, 0.42)], Vec3::Y, dye);
    b.block(Of::Plaster, at, Vec3::new(-0.5, 0.35, 0.49), Vec3::new(0.5, 0.92, 0.5), dye);
    b.block(Of::Planks, at, Vec3::new(-0.54, 0.98, 0.04), Vec3::new(0.54, 1.42, 0.09), WORN);
    b.block(Of::Planks, at, Vec3::new(-0.5, 0.4, 0.68), Vec3::new(0.5, 0.47, 0.95), DEAL);
}

fn weaver(tier: usize, fine: bool) -> Build {
    let mut own = Build::new(fine);
    let b = &mut own;
    let (w, high, rise) = HOUSES[tier];
    let house = Transform::from_xyz(HOUSE_X, 0.0, HOUSE_Z);
    let d = HOUSE_D;
    let guild = tier == 3;
    let (walls, tint) = if guild { (Of::Brick, RED_BRICK) } else { (Of::Plaster, [1.12, 1.07, 0.96]) };
    b.block(walls, house, Vec3::new(-w, -0.3, -d), Vec3::new(w, high, d), tint);
    b.block(Of::Rough, house, Vec3::new(-w - 0.07, -0.3, -d - 0.07), Vec3::new(w + 0.07, 0.38, d + 0.07), PALE);
    b.slopes(if guild { Of::Slate } else { Of::Tile }, house, if guild { (-w + 0.1, w - 0.1) } else { (-w - 0.3, w + 0.3) }, d, (high, high + rise));
    for side in [-1.0f32, 1.0] {
        let end = facing(house * Vec3::new(side * w, 0.0, 0.0), Vec3::X * side);
        if guild {
            b.stepped(Of::Brick, end, d, (high, high + rise), 4, tint);
        } else {
            b.face(walls, &[end * Vec3::new(-d, high, 0.0), end * Vec3::new(d, high, 0.0), end * Vec3::new(0.0, high + rise, 0.0)], Vec3::X * side, tint);
        }
        b.light(end * Transform::from_xyz(0.0, 1.0, 0.0), 0.8, 0.8);
        if tier >= 2 {
            for x in [-0.7, 0.7] {
                b.light(end * Transform::from_xyz(x, 2.95, 0.0), 0.7, 0.9);
            }
        }
    }
    if !guild {
        // timbers in the walls: posts, rails and braces
        let floors: &[(f32, f32)] = if tier == 2 { &[(0.38, 2.35), (2.35, high)] } else { &[(0.38, high)] };
        for (out, half, far) in [(Vec3::Z, w, d), (Vec3::NEG_Z, w, d), (Vec3::X, d, w), (Vec3::NEG_X, d, w)] {
            let side = facing(house * (out * far), out);
            let posts = if fine { (half * 2.0 / 0.95).round() as usize } else { 1 };
            for &(y0, y1) in floors {
                for y in [y0, y1 - 0.14] {
                    b.block(Of::Wood, side, Vec3::new(-half - 0.04, y, -0.02), Vec3::new(half + 0.04, y + 0.14, 0.05), OAK);
                }
                for k in 0..=posts {
                    let x = -half + 2.0 * half * k as f32 / posts as f32;
                    b.block(Of::Wood, side, Vec3::new(x - 0.07, y0, -0.02), Vec3::new(x + 0.07, y1, 0.045), OAK);
                }
                for s in if fine { [-1.0f32, 1.0].as_slice() } else { &[] } {
                    b.beam(Of::Wood, side * Vec3::new(s * half, y0 + 0.1, 0.01), side * Vec3::new(s * (half - 0.8), y1 - 0.1, 0.01), (0.11, 0.05), OAK);
                }
            }
        }
    }
    // the front: a door left of the middle, and wide windows for the light on the looms
    let front = |x: f32, y: f32| Transform::from_xyz(x, y, HOUSE_Z + d);
    b.block(Of::Wood, front(-0.9, 0.0), Vec3::new(-0.45, 0.0, -0.04), Vec3::new(0.45, 1.85, 0.08), WORN);
    for (x0, x1, y0, y1) in [(-0.56, -0.45, 0.0, 1.95), (0.45, 0.56, 0.0, 1.95), (-0.56, 0.56, 1.85, 1.98)] {
        b.block(Of::Wood, front(-0.9, 0.0), Vec3::new(x0, y0, -0.04), Vec3::new(x1, y1, 0.13), OAK);
    }
    b.block(Of::Rough, front(-0.9, 0.0), Vec3::new(-0.6, 0.0, 0.0), Vec3::new(0.6, 0.13, 0.5), PALE);
    let right = HOUSE_X + w;
    b.light(front((right - 0.45) * 0.5, 0.95), (right + 0.45 - 0.55).min(1.35), 0.9);
    if tier > 0 {
        b.light(front(HOUSE_X - w + 0.55, 0.95), 0.6, 0.9);
    }
    if tier >= 2 {
        let n = 4;
        for k in 0..n {
            b.light(front(HOUSE_X - w + 2.0 * w * (k as f32 + 0.5) / n as f32, 2.9), 0.68, 1.1);
        }
    }
    b.block(Of::Brick, house, Vec3::new(-w + 0.25, high, -0.65), Vec3::new(-w + 0.75, high + rise + 0.85, -0.1), [0.82, 0.76, 0.72]);
    // the sign: a golden shuttle
    b.beam(Of::Iron, front(-0.1, 2.12).translation, front(-0.1, 2.12).translation + Vec3::Z * 0.75, (0.04, 0.04), PLAIN);
    let sign = front(-0.1, 1.78) * Transform::from_xyz(0.0, 0.0, 0.45);
    b.drum(Of::Gold, sign.translation, (0.02, 0.09), (0.0, 0.16), (6, 0.0, TAU), PLAIN);
    b.drum(Of::Gold, sign.translation, (0.09, 0.02), (0.16, 0.32), (6, 0.0, TAU), PLAIN);
    for k in 0..FRAMES[tier] {
        tenter(b, frame_z(k), DYES[[0, 1, 2][k]]);
    }
    loom(b, Transform::from_xyz(1.15, 0.0, 2.75) * Transform::from_rotation(Quat::from_rotation_y(0.25)), DYES[1]);
    // sacks of wool by the door
    for (k, (x, z)) in [(-2.1, 2.15), (-2.55, 2.3), (-2.3, 2.75), (-2.95, 2.0)].into_iter().take(tier + 1).enumerate() {
        let turn = Transform::from_xyz(x, 0.0, z) * Transform::from_rotation(Quat::from_rotation_y(chance(k, 203) * 3.0));
        let sides = if fine { 8 } else { 5 };
        b.drum(Of::Plaster, turn.translation, (0.24, 0.29), (0.0, 0.42), (sides, 0.0, TAU), [0.8, 0.7, 0.52]);
        b.drum(Of::Plaster, turn.translation, (0.29, 0.12), (0.42, 0.66), (sides, 0.0, TAU), DYES[5]);
        b.floor(Of::Plaster, turn.translation + Vec3::Y * 0.66, 0.12, sides, DYES[5]);
    }
    if tier >= 2 {
        // vats of dye
        for (k, x) in [-3.35, -3.4].into_iter().enumerate().take(tier - 1) {
            let at = Vec3::new(x, 0.0, 0.9 - 1.25 * k as f32);
            let sides = if fine { 12 } else { 6 };
            b.drum(Of::Wood, at, (0.42, 0.47), (0.0, 0.72), (sides, 0.0, TAU), WORN);
            b.drum(Of::Iron, at, (0.47, 0.48), (0.5, 0.56), (sides, 0.0, TAU), PLAIN);
            b.floor(Of::Plaster, at + Vec3::Y * 0.64, 0.45, sides, DYES[k].map(|c| c * 0.55));
            b.beam(Of::Wood, at + Vec3::new(0.1, 0.5, 0.0), at + Vec3::new(0.35, 1.35, 0.2), (0.05, 0.05), DEAL);
        }
    }
    own
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stage_stands_on_its_ground_and_is_not_too_heavy() {
        let corners = |b: &Build| b.parts.iter().map(|shape| shape.indices.len() / 3).sum::<usize>();
        for (raise, reach, most) in [(hall as fn(usize, bool) -> Build, 9.6, 17_000), (weaver, 4.4, 5_000)] {
            let mut top = 0.0;
            for tier in 0..TIERS {
                let [near, far] = [true, false].map(|fine| raise(tier, fine));
                assert!((600..most).contains(&corners(&near)), "{tier}: {}", corners(&near));
                // (the smallest house has little to leave out)
                assert!(corners(&far) * 2 < corners(&near).max(1_200), "{tier}: {} of {}", corners(&far), corners(&near));
                let mut high = 0.0f32;
                for at in near.parts.iter().flat_map(|shape| &shape.positions) {
                    assert!(at[0].abs() < reach && at[2].abs() < reach && at[1] > -0.35, "{tier}: {at:?}");
                    high = high.max(at[1]);
                }
                assert!(high >= top, "each stage is higher than the last: {tier}");
                top = high;
            }
        }
    }

    #[test]
    fn the_dragon_stands_on_the_point() {
        let mut alone = Build::new(true);
        dragon(&mut alone, Transform::IDENTITY);
        let foot = alone.parts.iter().flat_map(|shape| &shape.positions).map(|p| p[1]).fold(9.0, f32::min);
        assert!(foot.abs() < 0.1, "{foot}");
        let top = |tier: usize| hall(tier, true).parts.iter().flat_map(|shape| &shape.positions).map(|p| p[1]).fold(0.0, f32::max);
        assert!(top(3) > PERCH.y + 2.0 && top(2) < PERCH.y - 3.0);
    }

    #[test]
    fn the_doors_are_free() {
        for (kind, door) in [(CLOTH_HALL, Vec2::new(0.0, 4.6)), (WEAVER, Vec2::new(-0.9, 1.9))] {
            for tier in 0..TIERS as u8 {
                for k in 0..6 {
                    let at = door + Vec2::new(0.0, 0.1 + 0.4 * k as f32);
                    assert!(solid(kind, tier).iter().all(|(middle, half)| ((at - *middle).abs() - *half).max_element() > 0.2), "{kind} {tier}: {at}");
                }
            }
        }
    }
}
