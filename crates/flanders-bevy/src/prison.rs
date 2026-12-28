//! The prison, from a lock-up of logs to a dungeon with towers, with a pillory and a gallows in its yard. It came to the
//! game after the models were drawn, so it is made in code, of the same stone, wood and tiles, and joins the models when
//! they are read: from then on it is a building like the others.

use std::{collections::HashMap, f32::consts::{PI, TAU}};

use bevy::{
    asset::RenderAssetUsages,
    gltf::{Gltf, GltfMaterial},
    prelude::*,
    world_serialization::WorldAsset,
};
use game_core::PRISON;

use crate::{
    great_harbour::{DEAL, OAK, WORN, chance, facing},
    masonry::{Build, Of, PLAIN},
};

const TIERS: usize = 4;
const ROPE: [f32; 3] = [2.3, 1.95, 1.35];
const DARK: [f32; 3] = [0.35, 0.34, 0.33];
/// Dark stone, and the darker foot of the walls.
const GRIM: [f32; 3] = [0.86, 0.84, 0.8];
const GRIMMER: [f32; 3] = [0.66, 0.64, 0.61];
const BARS: [f32; 3] = [3.4, 3.3, 3.1];

/// The house at the back of each: half its width, half its depth, where its middle is, and how high its walls are.
const HOUSES: [(f32, f32, f32, f32); TIERS] = [(1.9, 1.35, -2.0, 2.3), (2.5, 1.6, -2.0, 2.9), (3.0, 1.75, -1.95, 4.9), (2.7, 2.0, -1.8, 7.6)];
/// Half the width of the yard before it, and how far it goes to the front.
const YARD: (f32, f32) = (3.75, 3.5);
/// The way in, right of the middle.
const GATE: (f32, f32) = (0.15, 1.75);

/// What nobody walks through: the middle and half the size of each block, with the front to +y.
pub(crate) fn solid(tier: u8) -> Vec<(Vec2, Vec2)> {
    let (w, d, z, _) = HOUSES[usize::from(tier).min(TIERS - 1)];
    let mut out = vec![(Vec2::new(0.0, z), Vec2::new(w, d)), (Vec2::new(-2.15, 1.75), Vec2::new(1.1, 0.75)), (Vec2::new(2.7, 1.3), Vec2::new(0.5, 0.15))];
    let front = YARD.1;
    out.push((Vec2::new((GATE.0 - YARD.0) * 0.5, front), Vec2::new((GATE.0 + YARD.0) * 0.5, 0.12)));
    out.push((Vec2::new((GATE.1 + YARD.0) * 0.5, front), Vec2::new((YARD.0 - GATE.1) * 0.5, 0.12)));
    let back = z + d;
    for side in [-1.0, 1.0] {
        out.push((Vec2::new(side * YARD.0, (front + back) * 0.5), Vec2::new(0.12, (front - back) * 0.5)));
    }
    out
}

/// A window with iron bars, dark behind. `at`: the middle of its sill on the wall.
fn bars(b: &mut Build, at: Transform, wide: f32, high: f32) {
    let w = wide * 0.5;
    b.block(Of::Iron, at, Vec3::new(-w, 0.0, -0.1), Vec3::new(w, high, 0.02), [0.25; 3]);
    let frame = [(Vec2::new(-w - 0.16, -0.16), Vec2::new(w + 0.16, 0.0)), (Vec2::new(-w - 0.16, high), Vec2::new(w + 0.16, high + 0.18)), (Vec2::new(-w - 0.16, 0.0), Vec2::new(-w, high)), (Vec2::new(w, 0.0), Vec2::new(w + 0.16, high))];
    for (low, top) in frame {
        b.block(Of::Rough, at, low.extend(-0.1), top.extend(0.1), GRIM.map(|c| c * 1.35));
    }
    let n = if b.fine { ((wide / 0.17) as usize).max(3) } else { 1 };
    for k in 0..n {
        let x = -w + wide * (k as f32 + 0.5) / n as f32;
        b.block(Of::Iron, at, Vec3::new(x - 0.018, 0.0, 0.03), Vec3::new(x + 0.018, high, 0.066), BARS);
    }
    if b.fine {
        b.block(Of::Iron, at, Vec3::new(-w, high * 0.5 - 0.02, 0.025), Vec3::new(w, high * 0.5 + 0.02, 0.075), BARS);
    }
}

/// A heavy door with iron over it. `at`: the middle of its threshold.
fn door(b: &mut Build, at: Transform, wide: f32, high: f32) {
    let w = wide * 0.5;
    b.block(Of::Wood, at, Vec3::new(-w, 0.0, -0.05), Vec3::new(w, high, 0.07), OAK);
    for (x0, x1, y0, y1) in [(-w - 0.18, -w, 0.0, high), (w, w + 0.18, 0.0, high), (-w - 0.18, w + 0.18, high, high + 0.22)] {
        b.block(Of::Rough, at, Vec3::new(x0, y0, -0.05), Vec3::new(x1, y1, 0.13), GRIM.map(|c| c * 1.3));
    }
    b.block(Of::Rough, at, Vec3::new(-w - 0.25, 0.0, 0.0), Vec3::new(w + 0.25, 0.1, 0.42), GRIM);
    if b.fine {
        for y in [0.35, 0.95, 1.55] {
            b.block(Of::Iron, at, Vec3::new(-w * 0.95, y * high / 2.0, 0.07), Vec3::new(w * 0.95, y * high / 2.0 + 0.09, 0.1), PLAIN);
        }
        b.block(Of::Iron, at, Vec3::new(-0.13, high * 0.74, 0.07), Vec3::new(0.13, high * 0.86, 0.09), [0.2; 3]);
    }
}

/// A frame that holds head and hands. `at`: the ground in the middle under it, looking to z.
fn pillory(b: &mut Build, at: Transform) {
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    b.block(Of::Planks, at, Vec3::new(-0.75, 0.0, -0.5), Vec3::new(0.75, 0.22, 0.5), WORN);
    for x in [-0.6, 0.6] {
        b.beam(Of::Wood, p(x, 0.2, 0.0), p(x, 1.72, 0.0), (0.13, 0.13), OAK);
    }
    b.block(Of::Planks, at, Vec3::new(-0.68, 1.12, -0.045), Vec3::new(0.68, 1.55, 0.045), DEAL);
    for (x, r) in [(0.0, 0.1), (-0.36, 0.055), (0.36, 0.055)] {
        for side in [-1.0, 1.0] {
            let hole = at * Transform::from_xyz(x, 1.335, 0.0) * Transform::from_rotation(Quat::from_rotation_y(if side < 0.0 { PI } else { 0.0 }));
            let n = if b.fine { 10 } else { 5 };
            let rim: Vec<Vec3> = (0..n).map(|k| {
                let a = k as f32 * TAU / n as f32;
                hole.transform_point(Vec3::new(a.cos() * r, a.sin() * r, 0.05))
            }).collect();
            b.face(Of::Iron, &rim, hole.rotation * Vec3::Z, [0.15; 3]);
        }
    }
    if b.fine {
        for side in [-1.0f32, 1.0] {
            b.block(Of::Iron, at, Vec3::new(-0.68, 1.315, side * 0.045 - 0.008), Vec3::new(-0.47, 1.355, side * 0.045 + 0.008), PLAIN);
            b.block(Of::Iron, at, Vec3::new(0.47, 1.315, side * 0.045 - 0.008), Vec3::new(0.68, 1.355, side * 0.045 + 0.008), PLAIN);
        }
        // what the children threw
        for k in 0..5 {
            let spot = at * Transform::from_xyz((chance(k, 91) - 0.5) * 1.9, 0.0, 0.62 + 0.5 * chance(k, 92));
            b.drum(Of::Plaster, spot.translation, (0.05, 0.03), (0.0, 0.09), (5, 0.0, TAU), [0.36, 0.52, 0.2]);
        }
    }
}

/// A gallows: an arm on one post, or a beam on two over a floor with steps. `ropes` hang from it.
fn gallows(b: &mut Build, at: Transform, ropes: usize) {
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    let (floor, top) = if ropes == 1 { (0.0, 3.1) } else { (0.85, 3.75) };
    let half = if ropes == 1 { 0.55 } else { 0.95 };
    if ropes == 1 {
        b.beam(Of::Wood, p(-half, -0.1, 0.0), p(-half, top, 0.0), (0.2, 0.2), OAK);
        b.beam(Of::Wood, p(-half - 0.15, top, 0.0), p(half + 0.25, top, 0.0), (0.17, 0.19), OAK);
        b.beam(Of::Wood, p(-half, top - 0.75, 0.0), p(-half + 0.72, top - 0.04, 0.0), (0.11, 0.11), OAK);
    } else {
        for (x, z) in [(-1.0, -0.62), (1.0, -0.62), (1.0, 0.62), (-1.0, 0.62)] {
            b.beam(Of::Wood, p(x, -0.1, z), p(x, floor, z), (0.17, 0.17), OAK);
        }
        let boards = if b.fine { 7 } else { 1 };
        for k in 0..boards {
            let wide = 2.2 / boards as f32;
            let x = -1.1 + wide * k as f32;
            b.block(Of::Planks, at, Vec3::new(x + 0.01, floor, -0.72), Vec3::new(x + wide - 0.01, floor + 0.08, 0.72), if k % 3 == 1 { DEAL } else { WORN });
        }
        b.block(Of::Planks, at, Vec3::new(-1.06, 0.0, -0.66), Vec3::new(1.06, floor, -0.6), WORN);
        for x in [-half, half] {
            b.beam(Of::Wood, p(x, floor, 0.0), p(x, top, 0.0), (0.18, 0.18), OAK);
            b.beam(Of::Wood, p(x, top - 0.55, 0.0), p(x - x.signum() * 0.52, top - 0.04, 0.0), (0.1, 0.1), OAK);
        }
        b.beam(Of::Wood, p(-half - 0.22, top, 0.0), p(half + 0.22, top, 0.0), (0.18, 0.2), OAK);
        for k in 0..if b.fine { 3 } else { 1 } {
            let y = floor * (3 - k) as f32 / 4.0;
            b.block(Of::Planks, at, Vec3::new(-0.4, 0.0, 0.72 + k as f32 * 0.24), Vec3::new(0.4, y, 0.96 + k as f32 * 0.24), WORN);
        }
    }
    for k in 0..ropes {
        let x = if ropes == 1 { half } else { -half + 2.0 * half * (k as f32 + 0.5) / ropes as f32 };
        let end = if ropes == 1 { 1.95 } else { floor + 1.75 };
        b.beam(Of::Planks, p(x, top, 0.0), p(x, end + 0.14, 0.0), (0.035, 0.035), ROPE);
        // (from afar nobody sees that it is a loop)
        if !b.fine {
            b.block(Of::Planks, at * Transform::from_xyz(x, end, 0.0), Vec3::new(-0.12, -0.14, -0.018), Vec3::new(0.12, 0.14, 0.018), ROPE);
            continue;
        }
        for turn in [0.0, PI] {
            b.ring(Of::Planks, at * Transform::from_xyz(x, end, 0.0) * Transform::from_rotation(Quat::from_rotation_y(turn)), (0.11, 0.15), (-0.018, 0.018), 12, ROPE);
        }
    }
}

/// The yard: pales, a wall, or a wall with battlements, with a gate in front.
fn yard(b: &mut Build, tier: usize, back: f32) {
    let here = Transform::IDENTITY;
    let (w, front) = YARD;
    let runs = [((-w, front), (GATE.0, front)), ((GATE.1, front), (w, front)), ((-w, back), (-w, front)), ((w, back), (w, front))];
    if tier < 2 {
        let high = [1.15, 2.0][tier];
        for (r, &((x0, z0), (x1, z1))) in runs.iter().enumerate() {
            let (from, to) = (Vec3::new(x0, 0.0, z0), Vec3::new(x1, 0.0, z1));
            let n = (from.distance(to) / if b.fine { 0.27 } else { 0.6 }) as usize;
            let way = (to - from).normalize();
            for k in 0..=n {
                let own = high * (0.9 + 0.2 * chance(k + r * 40, 93 + tier as u32));
                let at = from.lerp(to, k as f32 / n as f32);
                let half = if b.fine { 0.1 } else { 0.24 };
                let pale = facing(at, way.cross(Vec3::Y));
                b.block(Of::Wood, pale, Vec3::new(-half, 0.0, -0.05), Vec3::new(half, own, 0.05), if k % 3 == 0 { WORN } else { OAK.map(|c| c * 0.8) });
                if b.fine && tier == 1 {
                    b.drum(Of::Wood, at + Vec3::Y * own, (0.11, 0.0), (0.0, 0.2), (4, PI / 4.0, TAU + PI / 4.0), WORN);
                }
            }
            for y in [0.3, 0.75] {
                b.beam(Of::Wood, from + Vec3::Y * y * high, to + Vec3::Y * y * high, (0.16, 0.09), OAK);
            }
        }
    } else {
        let (high, thick) = ([0.0, 0.0, 1.9, 2.4][tier], 0.17);
        for &((x0, z0), (x1, z1)) in &runs {
            let (low, top) = (Vec3::new(x0.min(x1) - thick, -0.3, z0.min(z1) - thick), Vec3::new(x0.max(x1) + thick, high, z0.max(z1) + thick));
            b.block(Of::Rough, here, low, top, GRIM);
            b.block(Of::Rough, here, Vec3::new(low.x - 0.07, high, low.z - 0.07), Vec3::new(top.x + 0.07, high + 0.14, top.z + 0.07), GRIM.map(|c| c * 1.3));
            if tier == 3 {
                let long = Vec3::new(x1 - x0, 0.0, z1 - z0);
                let n = (long.length() / 0.85).round().max(1.0) as usize;
                for k in 0..n {
                    let at = Vec3::new(x0, high + 0.14, z0) + long * ((k as f32 + 0.5) / n as f32);
                    b.block(Of::Rough, Transform::from_translation(at), Vec3::new(-0.23, 0.0, -0.23), Vec3::new(0.23, 0.42, 0.23), GRIM);
                }
            }
        }
        // the posts of the gate, and the bow over it
        let tall = high + 0.75;
        for x in [GATE.0, GATE.1] {
            b.block(Of::Rough, here, Vec3::new(x - 0.26, -0.3, front - 0.3), Vec3::new(x + 0.26, tall, front + 0.3), GRIM.map(|c| c * 1.12));
            b.drum(Of::Rough, Vec3::new(x, tall, front), (0.42, 0.0), (0.0, 0.42), (4, PI / 4.0, TAU + PI / 4.0), GRIM.map(|c| c * 1.3));
        }
        if tier == 3 {
            b.block(Of::Rough, here, Vec3::new(GATE.0, tall - 0.42, front - 0.2), Vec3::new(GATE.1, tall, front + 0.2), GRIM.map(|c| c * 1.12));
        }
        // one wing of the gate stands open
        let wing = Transform::from_xyz(GATE.0 + 0.26, 0.0, front) * Transform::from_rotation(Quat::from_rotation_y(-2.0));
        let bars = if b.fine { 6 } else { 2 };
        for k in 0..=bars {
            let x = 1.08 * k as f32 / bars as f32;
            b.block(Of::Iron, wing, Vec3::new(x - 0.025, 0.08, -0.025), Vec3::new(x + 0.025, 1.85, 0.025), [1.4; 3]);
        }
        for y in [0.2, 1.0, 1.75] {
            b.block(Of::Iron, wing, Vec3::new(0.0, y, -0.03), Vec3::new(1.08, y + 0.06, 0.03), [1.4; 3]);
        }
    }
}

/// A round tower on a corner, with a pointed roof.
fn turret(b: &mut Build, at: Vec3, radius: f32, high: f32) {
    let sides = if b.fine { 14 } else { 7 };
    b.drum(Of::Rough, at, (radius + 0.12, radius), (-0.3, 0.7), (sides, 0.0, TAU), GRIMMER);
    b.drum(Of::Rough, at, (radius, radius), (0.7, high - 0.5), (sides, 0.0, TAU), GRIM);
    b.drum(Of::Rough, at, (radius, radius + 0.16), (high - 0.5, high - 0.25), (sides, 0.0, TAU), GRIM.map(|c| c * 1.25));
    b.drum(Of::Rough, at, (radius + 0.16, radius + 0.16), (high - 0.25, high), (sides, 0.0, TAU), GRIM.map(|c| c * 1.25));
    b.cone(Of::Slate, at + Vec3::Y * high, radius + 0.32, radius * 1.9, sides, PLAIN);
    b.block(Of::Iron, Transform::from_translation(at + Vec3::Y * (high + radius * 1.85)), Vec3::new(-0.03, 0.0, -0.03), Vec3::new(0.03, 0.6, 0.03), PLAIN);
}

/// The whole of it, the front to z.
fn raise(tier: usize, fine: bool) -> Build {
    let mut own = Build::new(fine);
    let b = &mut own;
    let here = Transform::IDENTITY;
    let (w, d, z, high) = HOUSES[tier];
    let (back, front) = (z - d, z + d);
    let wall = |x: f32, y: f32| Transform::from_xyz(x, y, front + 0.01);
    yard(b, tier, front - 0.1);
    // trodden earth in the yard, with a few flags on the way to the door
    let (side, end) = (YARD.0 - 0.1, YARD.1 - 0.1);
    b.face(Of::Plaster, &[Vec3::new(-side, 0.035, front - 0.1), Vec3::new(-side, 0.035, end), Vec3::new(side, 0.035, end), Vec3::new(side, 0.035, front - 0.1)], Vec3::Y, [0.8, 0.74, 0.68]);
    b.face(Of::Plaster, &[Vec3::new(GATE.0, 0.03, end), Vec3::new(GATE.0 + 0.2, 0.03, end + 0.8), Vec3::new(GATE.1 - 0.1, 0.03, end + 0.75), Vec3::new(GATE.1, 0.03, end)], Vec3::Y, [0.8, 0.74, 0.68]);
    for k in 0..if tier == 0 { 3 } else { 4 } {
        let at = Transform::from_xyz(0.95 + 0.12 * (chance(k, 95) - 0.5), 0.0, front + 0.75 + k as f32 * 0.72) * Transform::from_rotation(Quat::from_rotation_y(chance(k, 96) - 0.5));
        b.block(Of::Rough, at, Vec3::new(-0.42, 0.0, -0.27), Vec3::new(0.42, 0.05, 0.27), GRIM.map(|c| c * 1.2));
    }
    match tier {
        0 => {
            // logs lie on each other, and cross at the corners
            let rows = if b.fine { 9 } else { 3 };
            let step = high / rows as f32;
            for k in 0..rows {
                let y = step * (k as f32 + 0.5);
                let tint = OAK.map(|c| c * (0.72 + 0.22 * chance(k, 97)));
                for side in [-1.0, 1.0] {
                    b.beam(Of::Wood, Vec3::new(-w - 0.2, y, z + side * d), Vec3::new(w + 0.2, y, z + side * d), (0.3, step * 0.86), tint);
                    b.beam(Of::Wood, Vec3::new(side * w, y + step * 0.5, back - 0.2), Vec3::new(side * w, y + step * 0.5, front + 0.2), (0.3, step * 0.86), tint);
                }
            }
            b.block(Of::Wood, here, Vec3::new(-w - 0.07, 0.0, back - 0.07), Vec3::new(w + 0.07, high, front + 0.07), [0.5, 0.46, 0.42]);
            b.slopes(Of::Planks, Transform::from_xyz(0.0, 0.0, z), (-w - 0.4, w + 0.4), d + 0.1, (high, high + 1.25));
            for side in [-1.0, 1.0] {
                b.face(Of::Planks, &[Vec3::new(side * w, high, back), Vec3::new(side * w, high, front), Vec3::new(side * w, high + 1.2, z)], Vec3::X * side, WORN);
            }
            door(b, Transform::from_xyz(0.85, 0.0, front + 0.13), 0.95, 1.8);
            bars(b, wall(-0.85, 1.0).with_translation(Vec3::new(-0.85, 1.05, front + 0.13)), 0.75, 0.6);
        }
        1 => {
            b.block(Of::Rough, here, Vec3::new(-w, -0.3, back), Vec3::new(w, high, front), GRIM);
            b.block(Of::Rough, here, Vec3::new(-w - 0.09, -0.3, back - 0.09), Vec3::new(w + 0.09, 0.45, front + 0.09), GRIMMER);
            b.slopes(Of::Tile, Transform::from_xyz(0.0, 0.0, z), (-w - 0.15, w + 0.15), d, (high, high + 1.75));
            for side in [-1.0, 1.0] {
                b.face(Of::Rough, &[Vec3::new(side * w, high, back), Vec3::new(side * w, high, front), Vec3::new(side * w, high + 1.75, z)], Vec3::X * side, GRIM);
            }
            door(b, wall(1.0, 0.0), 1.0, 1.95);
            bars(b, wall(-0.55, 1.25), 0.7, 0.75);
            bars(b, wall(-1.7, 1.25), 0.7, 0.75);
            for (side, out) in [(-1.0, Vec3::NEG_X), (1.0, Vec3::X)] {
                bars(b, facing(Vec3::new(side * (w + 0.01), 1.35, z), out), 0.7, 0.65);
            }
            b.block(Of::Brick, here, Vec3::new(1.5, high + 0.6, z - 0.95), Vec3::new(2.05, high + 2.35, z - 0.45), [0.8, 0.74, 0.7]);
        }
        2 => {
            b.block(Of::Rough, here, Vec3::new(-w, -0.3, back), Vec3::new(w, high, front), GRIM);
            b.block(Of::Rough, here, Vec3::new(-w - 0.1, -0.3, back - 0.1), Vec3::new(w + 0.1, 0.6, front + 0.1), GRIMMER);
            b.block(Of::Rough, here, Vec3::new(-w - 0.07, 2.55, back - 0.07), Vec3::new(w + 0.07, 2.72, front + 0.07), GRIM.map(|c| c * 1.3));
            b.slopes(Of::Slate, Transform::from_xyz(0.0, 0.0, z), (-w - 0.15, w + 0.15), d, (high, high + 2.1));
            for side in [-1.0, 1.0] {
                b.face(Of::Rough, &[Vec3::new(side * w, high, back), Vec3::new(side * w, high, front), Vec3::new(side * w, high + 2.1, z)], Vec3::X * side, GRIM);
            }
            door(b, wall(0.95, 0.0), 1.05, 2.0);
            for (x, y) in [(-0.6, 1.2), (-0.6, 3.25), (0.65, 3.25), (1.95, 3.25)] {
                bars(b, wall(x, y), 0.65, 0.85);
            }
            for (side, out) in [(-1.0, Vec3::NEG_X), (1.0, Vec3::X)] {
                for y in [1.3, 3.25] {
                    bars(b, facing(Vec3::new(side * (w + 0.01), y, z), out), 0.65, 0.8);
                }
            }
            for x in [-1.6, 0.0, 1.6] {
                bars(b, facing(Vec3::new(x, 3.25, back - 0.01), Vec3::NEG_Z), 0.65, 0.8);
            }
            turret(b, Vec3::new(-w + 0.1, 0.0, front - 0.25), 1.05, 7.0);
            b.block(Of::Brick, here, Vec3::new(1.9, high + 0.7, z - 1.0), Vec3::new(2.5, high + 2.9, z - 0.45), [0.8, 0.74, 0.7]);
        }
        _ => {
            b.block(Of::Rough, here, Vec3::new(-w, -0.3, back), Vec3::new(w, high, front), GRIM);
            // it widens towards its foot
            for (k, out) in [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X].into_iter().enumerate() {
                let (far, half) = if k % 2 == 0 { (d, w) } else { (w, d) };
                let side = facing(Vec3::new(0.0, 0.0, z) + out * far, out);
                let p = |x: f32, y: f32, o: f32| side.transform_point(Vec3::new(x, y, o));
                b.face(Of::Rough, &[p(-half - 0.35, -0.2, 0.35), p(half + 0.35, -0.2, 0.35), p(half, 1.5, 0.0), p(-half, 1.5, 0.0)], out + Vec3::Y * 0.2, GRIMMER);
                // the walk on top stands out, on brackets
                let n = (half * 2.0 / 0.75) as usize;
                for j in 0..if b.fine { n } else { 0 } {
                    let x = -half + 2.0 * half * (j as f32 + 0.5) / n as f32;
                    b.block(Of::Rough, side, Vec3::new(x - 0.12, high - 0.55, 0.0), Vec3::new(x + 0.12, high, 0.3), GRIM.map(|c| c * 1.3));
                }
                b.block(Of::Rough, side, Vec3::new(-half - 0.32, high, -0.1), Vec3::new(half + 0.32, high + 0.5, 0.32), GRIM.map(|c| c * 1.12));
                let teeth = (half * 2.0 / 1.0) as usize;
                for j in 0..teeth {
                    let x = -half - 0.32 + (2.0 * half + 0.64) * (j as f32 + 0.5) / teeth as f32;
                    b.block(Of::Rough, side, Vec3::new(x - 0.3, high + 0.5, -0.05), Vec3::new(x + 0.3, high + 1.1, 0.32), GRIM.map(|c| c * 1.12));
                }
                for y in [2.6, 5.0] {
                    for x in if k % 2 == 0 { vec![-1.2, 0.0, 1.2] } else { vec![-0.75, 0.75] } {
                        bars(b, side * Transform::from_xyz(x, y, 0.01), 0.55, 0.85);
                    }
                }
            }
            b.face(Of::Rough, &[Vec3::new(-w, high + 0.02, back), Vec3::new(w, high + 0.02, back), Vec3::new(w, high + 0.02, front), Vec3::new(-w, high + 0.02, front)], Vec3::Y, GRIM);
            door(b, Transform::from_xyz(0.95, 0.0, front + 0.3), 1.05, 2.0);
            b.block(Of::Rough, here, Vec3::new(0.2, 0.0, front), Vec3::new(1.7, 2.4, front + 0.3), GRIM.map(|c| c * 1.1));
            turret(b, Vec3::new(-w + 0.15, 0.0, back + 0.45), 0.95, 9.6);
            turret(b, Vec3::new(w - 0.15, 0.0, back + 0.45), 0.95, 10.6);
            // somebody is left to think about it, high over the yard
            let hook = Vec3::new(-1.55, 6.55, front + 1.0);
            b.beam(Of::Wood, Vec3::new(-1.55, 6.6, front - 0.1), hook + Vec3::new(0.0, 0.05, 0.25), (0.14, 0.16), OAK);
            b.beam(Of::Wood, Vec3::new(-1.55, 5.9, front), hook - Vec3::Z * 0.35, (0.1, 0.1), OAK);
            b.block(Of::Iron, Transform::from_translation(hook), Vec3::new(-0.02, -0.7, -0.02), Vec3::new(0.02, 0.0, 0.02), PLAIN);
            let (r, foot) = (0.33, hook - Vec3::Y * 2.15);
            let n = if b.fine { 9 } else { 4 };
            for k in 0..n {
                let a = k as f32 * TAU / n as f32;
                let out = Vec3::new(a.cos(), 0.0, a.sin()) * r;
                b.beam(Of::Iron, foot + out, foot + out + Vec3::Y * 1.15, (0.035, 0.035), [1.4; 3]);
                b.beam(Of::Iron, foot + out + Vec3::Y * 1.15, hook - Vec3::Y * 0.68, (0.035, 0.035), [1.4; 3]);
            }
            b.drum(Of::Iron, foot, (r + 0.02, r + 0.02), (0.0, 0.07), (n, 0.0, TAU), PLAIN);
            b.floor(Of::Iron, foot + Vec3::Y * 0.07, r + 0.02, n, DARK);
            b.drum(Of::Iron, foot, (r + 0.02, r + 0.02), (0.75, 0.8), (n, 0.0, TAU), PLAIN);
        }
    }
    gallows(b, Transform::from_xyz(-2.15, 0.0, 1.75), [1, 1, 2, 3][tier]);
    pillory(b, Transform::from_xyz(2.7, 0.0, 1.3) * Transform::from_rotation(Quat::from_rotation_y(-0.25)));
    if tier > 0 {
        b.cresset(Vec3::new(GATE.0 - 0.5, 0.0, YARD.1 + 0.42), 1.75);
    }
    own
}

/// The painted textures that each part can have, the best first. (The two files of models do not hold the same ones.)
fn names(part: usize) -> &'static [&'static str] {
    match part {
        k if k == Of::Rough as usize || k == Of::Stone as usize => &["darkstone", "ashlar", "stone"],
        k if k == Of::Slate as usize => &["slate"],
        k if k == Of::Wood as usize => &["darkwood", "timber"],
        k if k == Of::Brick as usize => &["brick"],
        k if k == Of::Tile as usize => &["tile"],
        k if k == Of::Planks as usize => &["wood", "timber"],
        k if k == Of::Plaster as usize => &["mud", "soil"],
        _ => &[],
    }
}

/// Adds the prison to a file of models that was just read. `sources`: its materials by the name of their painted texture.
pub(crate) fn join(models: &mut Gltf, sources: &HashMap<String, Handle<GltfMaterial>>, known: &Assets<GltfMaterial>, native: bool, (scenes, meshes, materials): (&mut Assets<WorldAsset>, &mut Assets<Mesh>, &mut Assets<StandardMaterial>)) {
    let look: Vec<Handle<StandardMaterial>> = (0..crate::masonry::SOLIDS).map(|part| {
        let painted = names(part).iter().find_map(|name| known.get(sources.get(*name)?));
        materials.add(painted.map_or_else(|| StandardMaterial { base_color: Color::srgb(0.1, 0.1, 0.11), metallic: 0.5, perceptual_roughness: 0.6, ..default() }, bevy::pbr::gltf::standard_material_from_gltf_material))
    }).collect();
    let levels: &[(&str, bool)] = if native { &[("-kit-0", true), ("-kit-1", true)] } else { &[("", true), ("-lod", false)] };
    for tier in 0..TIERS {
        for &(level, fine) in levels {
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            for (part, shape) in raise(tier, fine).parts.into_iter().enumerate() {
                let Some(material) = look.get(part).filter(|_| !shape.indices.is_empty()) else { continue };
                let mut mesh = shape.mesh();
                // (like the other models: it waits in ordinary memory until something shows it)
                mesh.asset_usage = if native { RenderAssetUsages::MAIN_WORLD } else { RenderAssetUsages::default() };
                world.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), Transform::IDENTITY, Visibility::default(), ChildOf(root)));
            }
            if let Some(chimney) = [None, Some(Vec3::new(1.78, 5.3, -2.7)), Some(Vec3::new(2.2, 7.9, -2.67)), None][tier] {
                world.spawn((Name::new("smoke"), Transform::from_translation(chimney), Visibility::default(), ChildOf(root)));
            }
            models.named_scenes.insert(format!("building-{PRISON}-{tier}-0-0-0{level}").into(), scenes.add(WorldAsset::new(world)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tier_stands_on_its_ground_and_is_not_too_heavy() {
        for tier in 0..TIERS {
            let [near, far] = [true, false].map(|fine| raise(tier, fine));
            let corners = |b: &Build| b.parts.iter().map(|shape| shape.indices.len() / 3).sum::<usize>();
            assert!((400..9000).contains(&corners(&near)), "{tier}: {}", corners(&near));
            assert!(corners(&far) * 3 < corners(&near) * 2, "{tier}: {} of {}", corners(&far), corners(&near));
            for at in near.parts.iter().flat_map(|shape| &shape.positions) {
                assert!(at[0].abs() < 4.7 && at[2].abs() < 4.7 && (-0.35..14.0).contains(&at[1]), "{tier}: {at:?}");
            }
            assert!(near.parts[Of::Glass as usize].indices.is_empty() && near.parts[Of::Rose as usize].indices.is_empty());
        }
    }

    #[test]
    fn one_can_walk_in_by_the_gate_and_out_again() {
        for tier in 0..TIERS as u8 {
            let all = solid(tier);
            let free = |at: Vec2| all.iter().all(|(middle, half)| ((at - *middle).abs() - *half).max_element() > 0.35);
            let gate = Vec2::new((GATE.0 + GATE.1) * 0.5, YARD.1);
            for k in 0..=10 {
                let at = gate + Vec2::new(0.0, 1.5 - k as f32 * 0.3);
                assert!(free(at), "{tier}: {at}");
            }
            assert!(!free(Vec2::new(-2.0, YARD.1)) && !free(Vec2::new(0.0, -2.0)));
        }
    }
}
