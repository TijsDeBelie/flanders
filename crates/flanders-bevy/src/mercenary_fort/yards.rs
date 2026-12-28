//! The yards of the five companies, each with what they are known for: the feast of the Brabanters, the targets of the Genoese, the white tents of the White Company, the engines of Griet and
//! the camp of the men of the mountains. And outside the walls the great red gun, that looks out over the land.
//!
//! Places in a yard are told from its middle: z out to the tower, x along it.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use game_core::mercenaries::{BOAR, FERRAN, GENOA, GRIET, WHITE};

use super::{DARK, Ground, OLD_GOLD, RED, pipe};
use crate::{
    great_harbour::{DEAL, OAK, WORN, chance},
    masonry::{AGED, Build, Of, PALE, PLAIN},
};

/// The fires of the Brabanters and of the men of the mountains.
pub(crate) const FIRE: Vec3 = Vec3::new(0.0, 0.0, -1.0);
/// The targets of the Genoese, the shields that they stand behind, and how far behind these they stand.
pub(crate) const TARGETS: [f32; 3] = [-3.4, 0.0, 3.4];
pub(crate) const TARGET: f32 = 7.2;
pub(crate) const PAVISES: f32 = -4.6;
pub(crate) const QUINTAIN: Vec3 = Vec3::new(0.0, 0.0, -3.0);
/// The tables of the Brabanters: where their middles are, and half their length.
pub(crate) const TABLES: [f32; 2] = [-4.3, 4.3];
pub(crate) const TABLE: (f32, f32) = (1.6, 1.9);

const STRAW: [f32; 3] = [0.92, 0.72, 0.36];
const HIDE: [f32; 3] = [0.60, 0.42, 0.27];
const MEAT: [f32; 3] = [0.42, 0.16, 0.08];
const CLOTH: [f32; 3] = [1.05, 1.02, 0.95];
const BLUE: [f32; 3] = [0.12, 0.2, 0.42];
/// Colours of the old barrel: ox blood, as the one in Ghent.
const OXBLOOD: [f32; 3] = [0.50, 0.035, 0.03];

pub(super) fn build(b: &mut Build, ground: Ground) {
    feast(b, ground.yard(BOAR));
    butts(b, ground.yard(GENOA));
    pavilions(b, ground.yard(WHITE));
    engines(b, ground.yard(GRIET));
    hides(b, ground.yard(FERRAN));
    great_gun(b, ground.gun());
    contract(b, ground);
}

/// Stones round a fire, and what burns in it.
fn hearth(b: &mut Build, at: Transform, radius: f32) {
    let count = if b.fine { 12 } else { 5 };
    for k in 0..count {
        let a = k as f32 * TAU / count as f32;
        let stone = at * Transform::from_rotation(Quat::from_rotation_y(a)) * Transform::from_xyz(radius, 0.05, 0.0);
        b.block(Of::Rough, stone, Vec3::new(-0.2, -0.2, -0.28), Vec3::new(0.22, 0.24 + 0.1 * chance(k, 81), 0.28), AGED);
    }
    for k in 0..3 {
        let turn = Quat::from_rotation_y(0.5 + k as f32 * 2.1);
        let p = |x: f32, y: f32| at.transform_point(turn * Vec3::new(x, y, 0.0));
        b.beam(Of::Wood, p(-radius * 0.65, 0.1), p(radius * 0.65, 0.32), (0.19, 0.19), DARK);
    }
}

fn barrel(b: &mut Build, foot: Vec3) {
    for (r, up) in [((0.29, 0.36), (0.0, 0.48)), ((0.36, 0.29), (0.48, 0.96))] {
        b.drum(Of::Planks, foot, r, up, (if b.fine { 9 } else { 5 }, 0.0, TAU), WORN);
    }
    b.floor(Of::Planks, foot + Vec3::Y * 0.93, 0.29, 9, DEAL);
    if b.fine {
        for (y, r) in [(0.14, 0.325), (0.76, 0.335)] {
            b.drum(Of::Iron, foot, (r, r), (y, y + 0.06), (9, 0.0, TAU), PLAIN);
        }
    }
}

/// Weapons that stand upright in a row between two posts. `head`: what is at their tips.
fn rack(b: &mut Build, at: Transform, count: usize, long: f32, head: impl Fn(&mut Build, Vec3, usize)) {
    let half = count as f32 * 0.17 + 0.25;
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    for x in [-half, half] {
        b.beam(Of::Wood, p(x, -0.3, 0.0), p(x, 1.7, 0.0), (0.14, 0.14), OAK);
        b.beam(Of::Wood, p(x, 1.2, 0.0), p(x, 0.0, -0.7), (0.1, 0.1), OAK);
    }
    for y in [0.7, 1.5] {
        b.beam(Of::Wood, p(-half, y, 0.0), p(half, y, 0.0), (0.09, 0.12), OAK);
    }
    for k in 0..count {
        let x = (k as f32 - (count - 1) as f32 * 0.5) * 0.34;
        let (foot, tip) = (p(x, 0.0, 0.42), p(x + 0.12 * (chance(k, 82) - 0.5), long, -0.42));
        b.beam(Of::Wood, foot, tip, (0.055, 0.055), DEAL);
        head(b, tip, k);
    }
}

fn point(b: &mut Build, tip: Vec3) {
    b.drum(Of::Iron, tip, (0.075, 0.01), (0.0, 0.36), (4, 0.0, TAU), [2.4; 3]);
}

/// The Brabanters: a boar on the spit, long tables, ale, and their long pikes.
fn feast(b: &mut Build, yard: Transform) {
    let fire = yard * Transform::from_translation(FIRE);
    hearth(b, fire, 1.15);
    let p = |x: f32, y: f32, z: f32| fire.transform_point(Vec3::new(x, y, z));
    for x in [-1.75, 1.75] {
        b.beam(Of::Wood, p(x, -0.3, 0.0), p(x, 1.5, 0.0), (0.14, 0.14), OAK);
        for z in [-0.22, 0.22] {
            b.beam(Of::Wood, p(x, 1.42, 0.0), p(x, 1.76, z), (0.09, 0.09), OAK);
        }
    }
    b.beam(Of::Iron, p(-2.1, 1.55, 0.0), p(2.1, 1.55, 0.0), (0.06, 0.06), PLAIN);
    let sides = if b.fine { 10 } else { 6 };
    for (x0, x1, r0, r1) in [(-0.95, -0.6, 0.2, 0.38), (-0.6, 0.35, 0.38, 0.42), (0.35, 0.72, 0.42, 0.29), (0.72, 1.2, 0.27, 0.1)] {
        pipe(b, Of::Plaster, p(x0, 1.52, 0.0), p(x1, 1.52, 0.0), (r0, r1), sides, MEAT);
    }
    for (x, z) in [(-0.6, 0.2), (-0.6, -0.2), (0.4, 0.2), (0.4, -0.2)] {
        b.beam(Of::Plaster, p(x, 1.3, z), p(x + 0.28, 0.98, z), (0.12, 0.12), MEAT);
    }
    for x in TABLES {
        let at = yard * Transform::from_xyz(x, 0.0, TABLE.0);
        b.block(Of::Planks, at, Vec3::new(-0.45, 0.74, -TABLE.1), Vec3::new(0.45, 0.82, TABLE.1), DEAL);
        for z in [-1.4, 1.4] {
            b.block(Of::Wood, at, Vec3::new(-0.35, 0.0, z - 0.07), Vec3::new(0.35, 0.76, z + 0.07), OAK);
        }
        for side in [-0.95f32, 0.95] {
            b.block(Of::Planks, at, Vec3::new(side - 0.16, 0.4, -TABLE.1 + 0.1), Vec3::new(side + 0.16, 0.47, TABLE.1 - 0.1), WORN);
            for z in [-1.4, 1.4] {
                b.block(Of::Wood, at, Vec3::new(side - 0.12, 0.0, z - 0.05), Vec3::new(side + 0.12, 0.42, z + 0.05), OAK);
            }
        }
        if b.fine {
            for k in 0..7 {
                let (own, z) = (k + if x > 0.0 { 10 } else { 0 }, -1.6 + 0.53 * k as f32);
                let spot = at.transform_point(Vec3::new(0.5 * (chance(own, 83) - 0.5), 0.82, z));
                match own % 3 {
                    0 => b.drum(Of::Wood, spot, (0.07, 0.08), (0.0, 0.16), (7, 0.0, TAU), DEAL),
                    1 => b.drum(Of::Plaster, spot, (0.17, 0.1), (0.0, 0.13), (8, 0.0, TAU), [0.78, 0.5, 0.24]),
                    _ => b.drum(Of::Iron, spot, (0.16, 0.2), (0.0, 0.03), (8, 0.0, TAU), [2.0; 3]),
                }
            }
        }
    }
    for (x, y, z) in [(5.6, 0.0, -3.6), (6.4, 0.0, -3.5), (6.0, 0.0, -2.8), (6.0, 0.96, -3.3)] {
        barrel(b, yard.transform_point(Vec3::new(x, y, z)));
    }
    rack(b, yard * Transform::from_xyz(-0.4, 0.0, 6.4), 9, 5.2, |b, tip, _| point(b, tip));
    if b.fine {
        // the head of the last one hangs on a post
        let post = yard.transform_point(Vec3::new(-6.2, 0.0, -3.4));
        b.beam(Of::Wood, post, post + Vec3::Y * 2.5, (0.16, 0.16), OAK);
        let out = yard.rotation * Vec3::NEG_Z;
        pipe(b, Of::Plaster, post + Vec3::Y * 2.2, post + Vec3::Y * 2.12 + out * 0.42, (0.27, 0.22), 9, [0.13, 0.09, 0.07]);
        pipe(b, Of::Plaster, post + Vec3::Y * 2.12 + out * 0.42, post + Vec3::Y * 2.02 + out * 0.78, (0.2, 0.11), 9, [0.13, 0.09, 0.07]);
        let side = yard.rotation * Vec3::X;
        for s in [-1.0, 1.0] {
            b.beam(Of::Plaster, post + Vec3::Y * 2.02 + out * 0.68 + side * s * 0.12, post + Vec3::Y * 2.2 + out * 0.74 + side * s * 0.17, (0.04, 0.04), CLOTH);
            b.beam(Of::Plaster, post + Vec3::Y * 2.38 + side * s * 0.16, post + Vec3::Y * 2.62 + side * s * 0.22, (0.11, 0.05), [0.13, 0.09, 0.07]);
        }
    }
}

/// The Genoese: targets of straw, and the great shields behind which they span their crossbows.
fn butts(b: &mut Build, yard: Transform) {
    let sides = if b.fine { 16 } else { 8 };
    for (k, x) in TARGETS.into_iter().enumerate() {
        let at = yard * Transform::from_xyz(x, 0.0, TARGET);
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        for side in [-0.55, 0.55] {
            b.beam(Of::Wood, p(side, -0.1, -0.12), p(side * 0.4, 2.3, 0.1), (0.1, 0.1), OAK);
        }
        b.beam(Of::Wood, p(0.0, 2.2, 0.1), p(0.0, -0.1, 1.2), (0.1, 0.1), OAK);
        pipe(b, Of::Plaster, p(0.0, 1.35, -0.12), p(0.0, 1.35, -0.42), (0.78, 0.76), sides, STRAW);
        for (r, tint, n) in [(0.6, CLOTH, 1.0), (0.42, RED, 2.0), (0.24, CLOTH, 3.0), (0.1, RED, 4.0)] {
            let rim: Vec<Vec3> = (0..sides).map(|j| { let a = j as f32 * TAU / sides as f32; p(a.cos() * r, 1.35 + a.sin() * r, -0.42 - 0.008 * n) }).collect();
            b.face(Of::Plaster, &rim, yard.rotation * Vec3::NEG_Z, tint);
        }
        if b.fine {
            for j in 0..4 {
                let own = k * 4 + j;
                let (dx, dy) = (0.8 * (chance(own, 84) - 0.5), 0.8 * (chance(own, 85) - 0.5));
                b.beam(Of::Wood, p(dx, 1.35 + dy, -0.4), p(dx * 1.1, 1.38 + dy, -0.78), (0.025, 0.025), DEAL);
            }
        }
        // the shield: white, with the red cross of Saint George
        let at = yard * Transform::from_xyz(x, 0.0, PAVISES) * Transform::from_rotation(Quat::from_rotation_x(-0.16));
        b.block(Of::Planks, at, Vec3::new(-0.55, 0.0, -0.05), Vec3::new(0.55, 1.5, 0.05), WORN);
        for (z, out) in [(0.055, 1.0), (-0.055, -1.0)] {
            let q = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
            if out > 0.0 {
                b.face(Of::Plaster, &[q(-0.53, 0.02, z), q(0.53, 0.02, z), q(0.53, 1.48, z), q(-0.53, 1.48, z)], at.rotation * Vec3::Z, CLOTH);
                for (low, high) in [((-0.11, 0.02), (0.11, 1.48)), ((-0.53, 0.85), (0.53, 1.07))] {
                    b.face(Of::Plaster, &[q(low.0, low.1, z + 0.006), q(high.0, low.1, z + 0.006), q(high.0, high.1, z + 0.006), q(low.0, high.1, z + 0.006)], at.rotation * Vec3::Z, RED);
                }
            } else {
                b.beam(Of::Wood, q(0.0, 1.3, z), q(0.0, 0.05, z - 0.75), (0.07, 0.07), OAK);
            }
        }
    }
    let table = yard * Transform::from_xyz(5.8, 0.0, -2.6);
    b.block(Of::Planks, table, Vec3::new(-0.5, 0.74, -1.2), Vec3::new(0.5, 0.81, 1.2), DEAL);
    for z in [-0.95, 0.95] {
        b.block(Of::Wood, table, Vec3::new(-0.4, 0.0, z - 0.06), Vec3::new(0.4, 0.75, z + 0.06), OAK);
    }
    if b.fine {
        for z in [-0.75f32, 0.0, 0.75] {
            let bow = table * Transform::from_xyz(0.0, 0.86, z);
            let q = |x: f32, z: f32| bow.transform_point(Vec3::new(x, 0.0, z));
            b.beam(Of::Wood, q(-0.38, 0.0), q(0.36, 0.0), (0.06, 0.08), OAK);
            b.beam(Of::Iron, q(0.32, 0.0), q(0.16, 0.33), (0.03, 0.05), [2.0; 3]);
            b.beam(Of::Iron, q(0.32, 0.0), q(0.16, -0.33), (0.03, 0.05), [2.0; 3]);
        }
    }
    let foot = yard.transform_point(Vec3::new(5.4, 0.0, -0.4));
    barrel(b, foot);
    for k in 0..if b.fine { 9 } else { 0 } {
        let a = k as f32 * 0.7;
        let from = foot + Vec3::new(a.cos() * 0.16, 0.8, a.sin() * 0.16);
        b.beam(Of::Wood, from, from + Vec3::new(a.cos() * 0.08, 0.55, a.sin() * 0.08), (0.025, 0.025), DEAL);
    }
}

/// The White Company: tents as white as their surcoats, the post at which they ride with the lance, and the lances.
fn pavilions(b: &mut Build, yard: Transform) {
    let sides = if b.fine { 14 } else { 8 };
    for (x, z) in [(-4.4, 2.6), (4.4, 3.0)] {
        let foot = yard.transform_point(Vec3::new(x, 0.0, z));
        let turn = (yard.rotation * Vec3::NEG_Z).xz().to_angle();
        let half = PI / sides as f32;
        b.drum(Of::Plaster, foot, (2.05, 1.95), (0.0, 2.1), (sides, turn + half, turn + half + TAU), CLOTH);
        b.drum(Of::Plaster, foot, (2.3, 0.05), (2.0, 4.5), (sides, turn + half, turn + half + TAU), CLOTH);
        b.drum(Of::Plaster, foot, (2.24, 2.32), (1.7, 2.03), (sides, turn + half, turn + half + TAU), BLUE);
        b.block(Of::Gold, Transform::from_translation(foot + Vec3::Y * 4.5), Vec3::splat(-0.12), Vec3::new(0.12, 0.3, 0.12), PLAIN);
        // the way in, half open
        let door = Transform::from_translation(foot) * Transform::from_rotation(yard.rotation) * Transform::from_xyz(0.0, 0.0, -2.05);
        let q = |x: f32, y: f32| door.transform_point(Vec3::new(x, y, 0.0));
        b.face(Of::Plaster, &[q(-0.5, 0.0), q(0.5, 0.0), q(0.0, 1.95)], yard.rotation * Vec3::NEG_Z, [0.09, 0.08, 0.08]);
        if b.fine {
            for k in 0..7 {
                let a = turn + half + k as f32 * TAU / 7.0;
                let (from, to) = (Vec3::new(a.cos() * 2.25, 2.0, a.sin() * 2.25), Vec3::new(a.cos() * 3.1, 0.0, a.sin() * 3.1));
                b.beam(Of::Wood, foot + from, foot + to, (0.03, 0.03), DEAL);
            }
        }
    }
    let at = yard * Transform::from_translation(QUINTAIN) * Transform::from_rotation(Quat::from_rotation_y(0.35));
    let p = |x: f32, y: f32| at.transform_point(Vec3::new(x, y, 0.0));
    b.beam(Of::Wood, p(0.0, -0.4), p(0.0, 2.35), (0.18, 0.18), OAK);
    b.beam(Of::Wood, p(-1.35, 2.35), p(1.35, 2.35), (0.14, 0.14), DEAL);
    b.block(Of::Planks, at, Vec3::new(-1.75, 1.75, -0.05), Vec3::new(-1.05, 2.75, 0.05), RED.map(|c| c * 1.4));
    b.beam(Of::Wood, p(1.25, 2.35), p(1.25, 1.7), (0.03, 0.03), WORN);
    b.drum(Of::Plaster, p(1.25, 1.1), (0.16, 0.24), (0.0, 0.4), (7, 0.0, TAU), HIDE);
    b.drum(Of::Plaster, p(1.25, 1.1), (0.24, 0.05), (0.4, 0.68), (7, 0.0, TAU), HIDE);
    let along = yard.rotation * Vec3::X;
    rack(b, yard * Transform::from_xyz(0.0, 0.0, 6.6), 7, 4.1, |b, tip, _| {
        point(b, tip);
        for out in [yard.rotation * Vec3::Z, yard.rotation * Vec3::NEG_Z] {
            b.face(Of::Plaster, &[tip - Vec3::Y * 0.1, tip - Vec3::Y * 0.5, tip - Vec3::Y * 0.32 + along * 0.62], out, CLOTH);
        }
    });
    // a rail for the horses, with a trough
    let rail = yard * Transform::from_xyz(-6.4, 0.0, -2.6);
    for z in [-1.8, 0.0, 1.8] {
        b.beam(Of::Wood, rail.transform_point(Vec3::new(0.0, -0.3, z)), rail.transform_point(Vec3::new(0.0, 1.15, z)), (0.14, 0.14), OAK);
    }
    b.beam(Of::Wood, rail.transform_point(Vec3::new(0.0, 1.1, -2.0)), rail.transform_point(Vec3::new(0.0, 1.1, 2.0)), (0.12, 0.12), OAK);
}

/// Griet's yard: a trebuchet that is all but ready, stones for it, and what the next one is made of.
fn engines(b: &mut Build, yard: Transform) {
    let at = yard * Transform::from_xyz(-2.6, 0.0, 0.4);
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    for x in [-1.25, 1.25] {
        b.beam(Of::Wood, p(x, 0.22, -3.4), p(x, 0.22, 3.4), (0.34, 0.4), DEAL);
        for z in [-2.5f32, 2.5] {
            b.beam(Of::Wood, p(x, 0.3, z), p(x * 0.85, 4.9, 0.0), (0.28, 0.28), DEAL);
        }
        b.beam(Of::Wood, p(x * 0.95, 2.1, -1.5), p(x * 0.95, 2.1, 1.5), (0.18, 0.22), OAK);
    }
    for z in [-3.2, 0.0, 3.2] {
        b.beam(Of::Wood, p(-1.5, 0.24, z), p(1.5, 0.24, z), (0.3, 0.34), DEAL);
    }
    b.beam(Of::Iron, p(-1.35, 4.9, 0.0), p(1.35, 4.9, 0.0), (0.18, 0.18), PLAIN);
    // the arm, its long end down towards the yard
    let (short, long) = (p(0.0, 6.3, 1.75), p(0.0, 0.9, -5.0));
    b.beam(Of::Wood, short, long, (0.32, 0.36), WORN);
    b.block(Of::Planks, Transform::from_translation(short - Vec3::Y * 2.5).with_rotation(at.rotation), Vec3::new(-0.95, 0.0, -0.75), Vec3::new(0.95, 1.6, 0.75), OAK);
    for x in [-0.6, 0.6] {
        b.beam(Of::Iron, p(x, 6.3, 1.75), p(x, 5.3, 1.75), (0.09, 0.09), PLAIN);
    }
    if b.fine {
        for x in [-0.98, 0.98] {
            b.beam(Of::Iron, p(x, 3.9, 1.0), p(x, 3.9, 2.5), (0.03, 0.14), PLAIN);
            b.beam(Of::Iron, p(x, 5.1, 1.0), p(x, 5.1, 2.5), (0.03, 0.14), PLAIN);
        }
        for z in [-0.22f32, 0.22] {
            b.beam(Of::Wood, long, p(z * 2.0, 0.12, -3.6), (0.04, 0.04), HIDE);
        }
    }
    stones(b, yard.transform_point(Vec3::new(3.6, 0.0, -4.2)), 0.36, yard.rotation);
    // wheels and beams for the next one
    for k in 0..if b.fine { 3 } else { 1 } {
        let hub = yard.transform_point(Vec3::new(3.0 + 0.32 * k as f32, 0.78 - 0.02 * k as f32, 5.8));
        let out = yard.rotation * Vec3::new(1.0, 0.18, 0.0).normalize();
        pipe(b, Of::Wood, hub, hub + out * 0.14, (0.8, 0.8), if b.fine { 14 } else { 8 }, WORN);
        pipe(b, Of::Iron, hub - out * 0.03, hub + out * 0.17, (0.17, 0.17), 8, PLAIN);
    }
    for k in 0..if b.fine { 7 } else { 2 } {
        let (x, y) = (5.4 + 0.4 * (k % 4) as f32, 0.2 + 0.36 * (k / 4) as f32);
        b.beam(Of::Wood, yard.transform_point(Vec3::new(x, y, -0.6 - 0.2 * chance(k, 86))), yard.transform_point(Vec3::new(x, y, 3.9 + 0.4 * chance(k, 87))), (0.36, 0.34), [DEAL, WORN][k % 2]);
    }
    // her bench, with a hammer and a drawing held down by stones
    let bench = yard * Transform::from_xyz(3.6, 0.0, 1.2);
    b.block(Of::Planks, bench, Vec3::new(-0.45, 0.8, -1.3), Vec3::new(0.45, 0.9, 1.3), DEAL);
    for z in [-1.05, 1.05] {
        b.block(Of::Wood, bench, Vec3::new(-0.38, 0.0, z - 0.08), Vec3::new(0.38, 0.82, z + 0.08), OAK);
    }
    if b.fine {
        b.block(Of::Plaster, bench, Vec3::new(-0.33, 0.9, -0.9), Vec3::new(0.33, 0.91, 0.1), [1.0, 0.92, 0.72]);
        b.beam(Of::Wood, bench.transform_point(Vec3::new(-0.2, 0.94, 0.5)), bench.transform_point(Vec3::new(0.25, 0.94, 0.6)), (0.05, 0.05), DEAL);
        b.block(Of::Iron, bench, Vec3::new(0.18, 0.9, 0.44), Vec3::new(0.34, 1.02, 0.76), PLAIN);
    }
}

/// Balls of stone in a heap.
fn stones(b: &mut Build, at: Vec3, size: f32, turn: Quat) {
    let place = |x: f32, y: f32, z: f32| at + turn * (Vec3::new(x, y, z) * size);
    let mut spots: Vec<Vec3> = (0..9).map(|k| place((k % 3) as f32 * 2.0 - 2.0, 1.0, (k / 3) as f32 * 2.0 - 2.0)).collect();
    spots.extend((0..4).map(|k| place((k % 2) as f32 * 2.0 - 1.0, 2.41, (k / 2) as f32 * 2.0 - 1.0)));
    spots.push(place(0.0, 3.82, 0.0));
    for spot in spots {
        let (bands, sides) = if b.fine { (4, 8) } else { (2, 5) };
        for n in 0..bands {
            let a = |n: usize| -PI / 2.0 + PI * n as f32 / bands as f32;
            let (low, high) = (a(n), a(n + 1));
            b.drum(Of::Rough, spot, (low.cos().max(0.03) * size, high.cos().max(0.03) * size), (low.sin() * size, high.sin() * size), (sides, 0.0, TAU), PALE);
        }
    }
}

/// The men of the mountains: a fire, and tents of hides round it.
fn hides(b: &mut Build, yard: Transform) {
    let fire = yard * Transform::from_translation(FIRE);
    hearth(b, fire, 1.25);
    for k in 0..3 {
        // logs to sit on
        let at = fire * Transform::from_rotation(Quat::from_rotation_y(0.5 + k as f32 * TAU / 3.0));
        b.beam(Of::Wood, at.transform_point(Vec3::new(-1.1, 0.22, 2.7)), at.transform_point(Vec3::new(1.1, 0.22, 2.7)), (0.42, 0.42), OAK);
    }
    for (k, (x, z)) in [(-4.9, 2.4), (4.9, 2.8), (-5.0, -4.6), (5.2, -4.4)].into_iter().enumerate() {
        let foot = yard.transform_point(Vec3::new(x, 0.0, z));
        let to = (fire.translation - foot).xz().to_angle();
        let tint = HIDE.map(|c| c * (0.85 + 0.3 * chance(k, 88)));
        let sides = 9;
        let half = PI / sides as f32;
        b.drum(Of::Plaster, foot, (1.75, 0.16), (0.0, 3.1), (sides, to + half, to + half + TAU), tint);
        let out = Vec3::new(to.cos(), 0.0, to.sin());
        let side = out.cross(Vec3::Y);
        let door = foot + out * 1.68;
        let lean = -out * 1.0 + Vec3::Y * 1.75;
        b.face(Of::Plaster, &[door + side * 0.48, door - side * 0.48, door + lean * 0.86], out + Vec3::Y * 0.4, [0.07, 0.06, 0.05]);
        for j in 0..5 {
            let a = j as f32 * TAU / 5.0 + 0.3;
            let top = foot + Vec3::Y * 2.95;
            b.beam(Of::Wood, top, top + Vec3::new(a.cos() * 0.3, 0.75, a.sin() * 0.3), (0.06, 0.06), WORN);
        }
    }
    // a hide on its frame, and spears for throwing that lean together
    let frame = yard * Transform::from_xyz(-1.2, 0.0, 5.6) * Transform::from_rotation(Quat::from_rotation_x(0.15));
    let q = |x: f32, y: f32, z: f32| frame.transform_point(Vec3::new(x, y, z));
    for (from, to) in [((-1.0, 0.0), (-1.0, 2.2)), ((1.0, 0.0), (1.0, 2.2)), ((-1.2, 2.0), (1.2, 2.0)), ((-1.2, 0.35), (1.2, 0.35))] {
        b.beam(Of::Wood, q(from.0, from.1, 0.0), q(to.0, to.1, 0.0), (0.09, 0.09), OAK);
    }
    let skin = [(0.0, 0.42), (0.8, 0.55), (0.87, 1.2), (0.8, 1.82), (0.0, 1.95), (-0.8, 1.82), (-0.87, 1.2), (-0.8, 0.55)];
    for z in [0.02f32, -0.02] {
        b.face(Of::Plaster, &skin.map(|(x, y)| q(x, y, z)), frame.rotation * Vec3::Z * z, HIDE);
    }
    let bundle = yard.transform_point(Vec3::new(2.2, 0.0, 5.9));
    for j in 0..if b.fine { 8 } else { 3 } {
        let a = j as f32 * TAU / 8.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let tip = bundle - out * 0.1 + Vec3::Y * 2.0;
        b.beam(Of::Wood, bundle + out * 0.55, tip, (0.045, 0.045), DEAL);
        point(b, tip);
    }
}

/// Dulle Griet, the great red gun. She looks away from the fortress, out over the land.
fn great_gun(b: &mut Build, at: Transform) {
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    b.block(Of::Stone, at, Vec3::new(-2.6, -1.0, -3.8), Vec3::new(2.6, 0.45, 3.0), AGED);
    b.block(Of::Stone, at, Vec3::new(-2.9, -1.0, -4.1), Vec3::new(2.9, 0.2, 3.3), AGED);
    // the bed of beams
    for x in [-0.62, 0.62] {
        b.beam(Of::Wood, p(x, 0.72, -3.0), p(x, 0.72, 2.4), (0.42, 0.56), OAK);
    }
    for (z, high) in [(-2.4, 0.95), (-0.6, 0.8), (1.4, 0.95)] {
        b.beam(Of::Wood, p(-1.2, high, z), p(1.2, high, z), (0.4, 0.34), OAK);
    }
    b.block(Of::Wood, at, Vec3::new(-0.9, 0.45, -3.6), Vec3::new(0.9, 2.1, -3.15), OAK);
    let sides = if b.fine { 22 } else { 10 };
    let axis = |z: f32| p(0.0, 1.72 + 0.045 * (z + 3.0), z);
    // the chamber for the powder, then the barrel, with a ring every so often
    for (z0, z1, r0, r1) in [(-3.1, -2.85, 0.5, 0.52), (-2.85, -1.35, 0.44, 0.44), (-1.35, -1.05, 0.44, 0.74), (-1.05, 2.5, 0.74, 0.7), (2.5, 2.62, 0.7, 0.8), (2.62, 3.0, 0.8, 0.8)] {
        pipe(b, Of::Plaster, axis(z0), axis(z1), (r0, r1), sides, OXBLOOD);
    }
    if b.fine {
        for k in 0..12 {
            let z = -0.95 + 0.29 * k as f32;
            pipe(b, Of::Plaster, axis(z), axis(z + 0.11), (0.765, 0.765), sides, OXBLOOD.map(|c| c * 0.8));
        }
        for z in [-2.6, -2.1, -1.6] {
            pipe(b, Of::Plaster, axis(z), axis(z + 0.12), (0.49, 0.49), sides, OXBLOOD.map(|c| c * 0.8));
        }
    }
    let rim = |z: f32, r: f32| -> Vec<Vec3> { (0..sides).map(|k| { let a = k as f32 * TAU / sides as f32; axis(z) + at.rotation * Vec3::new(a.cos() * r, a.sin() * r, 0.0) }).collect() };
    b.face(Of::Iron, &rim(3.012, 0.5), at.rotation * Vec3::Z, [0.12; 3]);
    stones(b, p(3.9, 0.0, 0.8), 0.42, at.rotation);
    // what she is fed and cleaned with
    b.beam(Of::Wood, p(-2.0, 0.5, -2.6), p(-1.95, 0.5, 2.0), (0.09, 0.09), DEAL);
    pipe(b, Of::Plaster, p(-1.95, 0.55, 2.0), p(-1.94, 0.55, 2.6), (0.24, 0.24), 8, [0.7, 0.66, 0.6]);
    for (x, z) in [(1.9, -2.7), (1.95, -1.9)] {
        barrel(b, p(x, 0.45, z));
    }
    for x in [-1.0f32, 1.0] {
        b.beam(Of::Gold, p(x * 0.15, 2.62, -0.2), p(x * 0.42, 2.5, -0.2), (0.08, 0.04), OLD_GOLD);
    }
}

/// Where a captain signs: a table before the keep, with the book, the scales and a chest that is still shut.
fn contract(b: &mut Build, ground: Ground) {
    let at = ground.on(-0.42, 14.2, 0.0);
    b.block(Of::Planks, at, Vec3::new(-1.3, 0.76, -0.55), Vec3::new(1.3, 0.85, 0.55), DEAL);
    for x in [-1.05, 1.05] {
        b.block(Of::Wood, at, Vec3::new(x - 0.08, 0.0, -0.45), Vec3::new(x + 0.08, 0.78, 0.45), OAK);
    }
    b.block(Of::Plaster, at, Vec3::new(-1.32, 0.5, 0.553), Vec3::new(1.32, 0.86, 0.565), RED);
    if b.fine {
        for (x, lean) in [(-0.19, 0.1), (0.19, -0.1)] {
            let page = at * Transform::from_xyz(x, 0.9, 0.0) * Transform::from_rotation(Quat::from_rotation_z(lean));
            b.block(Of::Plaster, page, Vec3::new(-0.19, -0.03, -0.26), Vec3::new(0.19, 0.0, 0.26), [1.05, 0.98, 0.8]);
        }
        let post = at.transform_point(Vec3::new(0.85, 0.85, 0.0));
        b.beam(Of::Gold, post, post + Vec3::Y * 0.5, (0.04, 0.04), PLAIN);
        let across = at.rotation * Vec3::X * 0.28;
        b.beam(Of::Gold, post + Vec3::Y * 0.5 - across, post + Vec3::Y * 0.5 + across, (0.03, 0.03), PLAIN);
        for side in [-1.0, 1.0] {
            b.drum(Of::Gold, post + across * side + Vec3::Y * 0.16, (0.05, 0.13), (0.0, 0.05), (8, 0.0, TAU), PLAIN);
        }
        for k in 0..6 {
            let coin = at.transform_point(Vec3::new(-0.95 + 0.13 * (k % 3) as f32, 0.85, -0.2 + 0.2 * (k / 3) as f32));
            b.drum(Of::Gold, coin, (0.05, 0.05), (0.0, 0.03 + 0.05 * chance(k, 89)), (7, 0.0, TAU), PLAIN);
        }
    }
    let chest = at * Transform::from_xyz(1.9, 0.0, -0.1);
    b.block(Of::Planks, chest, Vec3::new(-0.4, 0.0, -0.6), Vec3::new(0.4, 0.6, 0.6), OAK);
    for z in [-0.4, 0.34] {
        b.block(Of::Iron, chest, Vec3::new(-0.42, 0.0, z), Vec3::new(0.42, 0.62, z + 0.08), PLAIN);
    }
}
