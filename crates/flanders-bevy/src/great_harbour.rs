//! What the Great Harbour on the west coast has beside its town (docs/HARBOUR.md): the quays, the two moles with the great lighthouse at the head of the one and the chain tower at that of the other,
//! the treadwheel crane, the row of warehouses, and the Water Hall over the dock, after that of Bruges, where boats sailed in to unload under a roof.
//!
//! Built in code like the cathedral, with the same masonry. Everything is in the harbour's own axes, a unit a metre: x goes from the quay inland, z along the quay to the south, and y = 0 is the sea.
//! It is made in parts that each have a form for near by and one for afar, as the whole is too long to be near all at once.

mod walk;

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

pub(crate) use walk::HarbourWalk;

use bevy::{asset::RenderAssetUsages, light::NotShadowCaster, prelude::*};
use game_core::{
    HARBOUR_HALL as TOLL, HARBOUR_STORES as STORES,
    harbour_ground::{BASTION, DOCK, HEAD, NORTH_MOLE, SLIP, SOUTH_MOLE, TOP, WIDE},
};

use crate::{
    atmosphere::SceneMotion,
    building_surfaces::BuildingMaterial,
    masonry::{self, AGED, Build, Of, PALE, PLAIN, TRIM, arch},
    scene::WorldScene,
    session::Session,
};

const SIGHT: f32 = 1700.0;
/// Brick is as red as it was burnt: every house has its own.
const REDS: [[f32; 3]; 4] = [[1.0, 0.94, 0.9], [1.12, 1.0, 0.9], [0.86, 0.8, 0.8], [1.05, 0.88, 0.8]];

/// Wood in the open: oak beams, planks of pine, and planks that have seen some winters.
pub(crate) const OAK: [f32; 3] = [2.0, 1.82, 1.6];
pub(crate) const DEAL: [f32; 3] = [1.75, 1.6, 1.4];
pub(crate) const WORN: [f32; 3] = [1.35, 1.28, 1.2];

/// How high the quay is with its coping, and how far its wall stands out into the water.
pub(crate) const QUAY: f32 = TOP + 0.24;
const FACE: f32 = -2.6;
/// The same for others: how far the edge of the quay is from its middle line.
pub(crate) const EDGE: f32 = FACE;
/// Half the open water between the walls of the dock.
const WATER: f32 = 7.6;
/// The top of the moles, and how far their walls stand from the middle.
const PIER: f32 = 4.05;
const BROAD: f32 = 8.6;

/// The steps from the quay up to a mole: how many, and how deep and high each is.
const STEPS: usize = 3;
const STEP: (f32, f32) = (0.42, 0.19);

/// A place on a wall that looks to `out`: x along it, y up, z out of it. (Unlike `masonry::on_wall` this holds for every side.)
pub(crate) fn facing(at: Vec3, out: Vec3) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(out.x.atan2(out.z)))
}

/// The line of a low round arch, from its left foot to its right foot.
fn bow(half: f32, spring: f32, rise: f32, steps: usize) -> Vec<Vec2> {
    let mut line = vec![Vec2::new(-half, 0.0)];
    line.extend((0..=steps).map(|k| {
        let a = PI * k as f32 / steps as f32;
        Vec2::new(-half * a.cos(), spring + rise * a.sin())
    }));
    line.push(Vec2::new(half, 0.0));
    line
}

/// A number from 0 to 1 that is always the same for the same two.
pub(crate) fn chance(k: usize, what: u32) -> f32 {
    let mut h = (k as u32).wrapping_mul(0x9e37_79b9) ^ what.wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// The line that runs beside another at this distance (above 0: to its right, as z goes down the map).
fn beside(line: &[Vec2], off: f32) -> Vec<Vec2> {
    let way = |k: usize| (line[k + 1] - line[k]).normalize();
    (0..line.len()).map(|k| {
        let (before, after) = (way(k.saturating_sub(1)), way(k.min(line.len() - 2)));
        let (a, m) = (before.perp(), (before.perp() + after.perp()).normalize());
        line[k] + m * (off / m.dot(a))
    }).collect()
}

fn ground(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

impl Build {
    /// A beam from here to there, with an underside.
    pub(crate) fn beam(&mut self, of: Of, from: Vec3, to: Vec3, (wide, tall): (f32, f32), tint: [f32; 3]) {
        let along = (to - from).normalize_or(Vec3::X);
        let side = along.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(along).normalize();
        let (side, up) = (side * wide * 0.5, up * tall * 0.5);
        let ring = |p: Vec3| [p - side - up, p + side - up, p + side + up, p - side + up];
        let (a, b) = (ring(from), ring(to));
        for k in 0..4 {
            let n = (k + 1) % 4;
            self.face(of, &[a[k], b[k], b[n], a[n]], (a[k] + a[n]) * 0.5 - from, tint);
        }
        self.face(of, &a, -along, tint);
        self.face(of, &b, along, tint);
    }

    /// A wall in the plane of `at`, `thick` in all, with an opening whose edge follows `line` from foot to foot.
    pub(crate) fn pierced(&mut self, of: Of, at: Transform, (x0, x1): (f32, f32), top: f32, line: &[Vec2], thick: f32, tint: [f32; 3]) {
        let t = thick * 0.5;
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        let (first, last) = (line[0], line[line.len() - 1]);
        for z in [t, -t] {
            let out = at.rotation * Vec3::Z * z;
            for (l, r) in [(x0, first.x), (last.x, x1)] {
                if r - l > 0.01 {
                    self.face(of, &[p(l, first.y, z), p(r, first.y, z), p(r, top, z), p(l, top, z)], out, tint);
                }
            }
            for pair in line.windows(2).filter(|pair| pair[1].x - pair[0].x > 1e-3) {
                self.face(of, &[p(pair[0].x, pair[0].y, z), p(pair[1].x, pair[1].y, z), p(pair[1].x, top, z), p(pair[0].x, top, z)], out, tint);
            }
        }
        let middle = Vec2::new((first.x + last.x) * 0.5, first.y);
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let inward = at.rotation * (middle - (a + b) * 0.5).extend(0.0);
            self.face(of, &[p(a.x, a.y, -t), p(b.x, b.y, -t), p(b.x, b.y, t), p(a.x, a.y, t)], inward, tint.map(|c| c * 0.74));
        }
    }

    /// A gable that goes up in steps, as on every merchant's house in Flanders. `at`: on the wall under it.
    pub(crate) fn stepped(&mut self, of: Of, at: Transform, half: f32, (eaves, ridge): (f32, f32), steps: usize, tint: [f32; 3]) {
        let high = (ridge - eaves + 1.1) / steps as f32;
        let part = half / steps as f32;
        for k in 0..steps {
            let w = half - part * k as f32 + 0.22;
            let (y0, y1) = (eaves + high * k as f32, eaves + high * (k + 1) as f32);
            self.block(of, at, Vec3::new(-w, y0, -0.6), Vec3::new(w, y1, 0.0), tint);
            if self.fine {
                for side in [-1.0f32, 1.0] {
                    let (a, b) = (side * (w + 0.1), side * (w - part - 0.02).max(-0.02));
                    self.block(Of::Stone, at, Vec3::new(a.min(b), y1 - 0.02, -0.7), Vec3::new(a.max(b), y1 + 0.17, 0.12), TRIM);
                }
            }
        }
    }

    /// The two slopes of a roof along x, without gables.
    pub(crate) fn slopes(&mut self, of: Of, at: Transform, (x0, x1): (f32, f32), half: f32, (eaves, ridge): (f32, f32)) {
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        let over = 0.35;
        let low = eaves - over * (ridge - eaves) / half;
        for side in [-1.0, 1.0] {
            let out = at.rotation * Vec3::new(0.0, half, side * (ridge - eaves));
            self.face(of, &[p(x0, low, side * (half + over)), p(x1, low, side * (half + over)), p(x1, ridge, 0.0), p(x0, ridge, 0.0)], out, PLAIN);
        }
        if self.fine {
            self.beam(of, p(x0, ridge + 0.03, 0.0), p(x1, ridge + 0.03, 0.0), (0.34, 0.24), AGED);
        }
    }

    /// A window with small panes in lead and a cross of stone. `at` is the middle of its sill.
    pub(crate) fn light(&mut self, at: Transform, wide: f32, high: f32) {
        let half = wide * 0.5;
        let corners = [(-half, 0.0), (half, 0.0), (half, high), (-half, high)].map(|(x, y)| at.transform_point(Vec3::new(x, y, 0.03)));
        let (u, v) = ((wide / 0.9).round().max(1.0), (high / 0.9).round().max(1.0));
        self.painted(Of::Glass, &corners, at.rotation * Vec3::Z, &[[0.0, v], [u, v], [u, 0.0], [0.0, 0.0]], PLAIN);
        if !self.fine {
            return;
        }
        let t = 0.16;
        for (low, top, out) in [
            (Vec2::new(-half - t, -t), Vec2::new(half + t, 0.0), 0.2),
            (Vec2::new(-half - t, high), Vec2::new(half + t, high + t), 0.16),
            (Vec2::new(-half - t, 0.0), Vec2::new(-half, high), 0.12),
            (Vec2::new(half, 0.0), Vec2::new(half + t, high), 0.12),
            (Vec2::new(-0.05, 0.0), Vec2::new(0.05, high), 0.09),
            (Vec2::new(-half, high * 0.62), Vec2::new(half, high * 0.62 + 0.1), 0.09),
        ] {
            self.block(Of::Stone, at, low.extend(0.0), top.extend(out), TRIM);
        }
    }

    /// A flat top to walk on, round.
    pub(crate) fn floor(&mut self, of: Of, at: Vec3, radius: f32, sides: usize, tint: [f32; 3]) {
        let rim: Vec<Vec3> = (0..sides).map(|k| {
            let a = TAU * k as f32 / sides as f32;
            at + Vec3::new(a.cos() * radius, 0.0, a.sin() * radius)
        }).collect();
        self.face(of, &rim, Vec3::Y, tint);
    }

    /// Battlements round a tower with many sides.
    pub(crate) fn round_crown(&mut self, of: Of, at: Vec3, radius: f32, sides: usize, turn: f32, tint: [f32; 3]) {
        let half = radius * (PI / sides as f32).tan();
        for k in 0..sides {
            let a = turn + TAU * (k as f32 + 0.5) / sides as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            self.battlements(of, facing(at + out * (radius * (PI / sides as f32).cos() - 0.3), out), (-half, half), 0.0, 0.32, tint);
        }
    }

    /// An iron basket on a post, for a fire.
    pub(crate) fn cresset(&mut self, at: Vec3, high: f32) {
        self.block(Of::Wood, Transform::from_translation(at), Vec3::new(-0.09, 0.0, -0.09), Vec3::new(0.09, high, 0.09), OAK);
        self.drum(Of::Iron, at + Vec3::Y * high, (0.16, 0.34), (0.0, 0.42), (if self.fine { 8 } else { 4 }, 0.0, TAU), PLAIN);
    }
}

/// The wall of the quay, the dock and the slip, with all that stands at the water's edge. `side`: the north half (-1) or the south half (1).
fn quay(b: &mut Build, side: f32) {
    let here = Transform::IDENTITY;
    let slip = (SLIP.0 - SLIP.1 + 1.8, SLIP.0 + SLIP.1 - 1.8);
    let runs = if side < 0.0 { vec![(-WIDE + 6.0, -WATER)] } else { vec![(WATER, slip.0), (slip.1, WIDE - 6.0)] };
    let deep = -6.0;
    for &(from, to) in &runs {
        b.block(Of::Rough, here, Vec3::new(FACE, deep, from), Vec3::new(3.0, QUAY, to), PALE);
        // the coping stands out a little over the wall
        b.block(Of::Stone, here, Vec3::new(FACE - 0.16, QUAY - 0.34, from), Vec3::new(FACE + 0.75, QUAY + 0.05, to), AGED);
        let steps = ((to - from) / 5.5) as usize;
        for k in 0..steps {
            let n = from + (k as f32 + 0.5) * (to - from) / steps as f32;
            if b.fine {
                // timbers against which the ships lie
                b.block(Of::Wood, here, Vec3::new(FACE - 0.34, -1.6, n - 0.16), Vec3::new(FACE, QUAY - 0.5, n + 0.16), OAK);
            }
            if k % 2 == 0 {
                let at = Vec3::new(FACE + 1.15, QUAY, n);
                b.drum(Of::Rough, at, (0.3, 0.24), (0.0, 0.78), (if b.fine { 9 } else { 4 }, 0.0, TAU), AGED);
                b.drum(Of::Rough, at, (0.24, 0.02), (0.78, 0.92), (if b.fine { 9 } else { 4 }, 0.0, TAU), AGED);
            }
        }
    }
    // the dock, and at the south the slip
    let long = DOCK.1 + 1.8;
    b.block(Of::Rough, here, Vec3::new(FACE, deep, if side < 0.0 { -11.4 } else { WATER }), Vec3::new(long, QUAY, if side < 0.0 { -WATER } else { 11.4 }), PALE);
    let (l, r) = if side < 0.0 { (-11.4, 0.0) } else { (0.0, 11.4) };
    b.block(Of::Rough, here, Vec3::new(DOCK.1 - 1.8, deep, l), Vec3::new(long, QUAY, r), PALE);
    if side > 0.0 {
        for (from, to) in [(slip.0 - 3.6, slip.0), (slip.1, slip.1 + 3.6)] {
            b.block(Of::Rough, here, Vec3::new(FACE, deep, from), Vec3::new(SLIP.2 + 1.0, QUAY, to), PALE);
        }
        yard(b);
    } else {
        bridge(b);
    }
    goods(b, side);
}

/// How high the bridge over the dock is, so far from its middle.
fn bridge_top(n: f32) -> f32 {
    QUAY - 0.05 + 2.5 * (1.0 - (n.abs() / 21.0).min(1.0).powi(2))
}

/// The bridge that carries the street along the quay over the mouth of the dock.
fn bridge(b: &mut Build) {
    let (e0, e1) = (4.6, 11.4);
    let top = bridge_top;
    let steps = if b.fine { 16 } else { 8 };
    let under = |n: f32| if n.abs() >= WATER { -3.0 } else { 0.9 + 3.6 * (1.0 - (n / WATER).powi(2)).sqrt() };
    for k in 0..steps {
        // (the feet of the arch are at the edges of steps, so nothing hangs over the water)
        let at = |k: usize| {
            let t = k as f32 / steps as f32 * 2.0 - 1.0;
            t.signum() * if t.abs() <= 0.5 { t.abs() * 2.0 * WATER } else { WATER + (t.abs() - 0.5) * 2.0 * (21.0 - WATER) }
        };
        let (m, n) = (at(k), at(k + 1));
        let inside = m.abs().max(n.abs()) <= WATER + 0.01;
        let low = |n: f32| if inside { under(n.clamp(-WATER + 0.001, WATER - 0.001)) } else { 0.0 };
        for (e, out) in [(e0, Vec3::NEG_X), (e1, Vec3::X)] {
            b.face(Of::Rough, &[Vec3::new(e, low(m), m), Vec3::new(e, low(n), n), Vec3::new(e, top(n) + 0.95, n), Vec3::new(e, top(m) + 0.95, m)], out, PALE);
            let inner = e - out.x * 0.45;
            b.face(Of::Rough, &[Vec3::new(inner, top(m), m), Vec3::new(inner, top(n), n), Vec3::new(inner, top(n) + 0.95, n), Vec3::new(inner, top(m) + 0.95, m)], -out, PALE);
            let (l, r) = (inner.min(e + out.x * 0.1), inner.max(e + out.x * 0.1));
            b.face(Of::Stone, &[Vec3::new(l, top(m) + 0.97, m), Vec3::new(r, top(m) + 0.97, m), Vec3::new(r, top(n) + 0.97, n), Vec3::new(l, top(n) + 0.97, n)], Vec3::Y, AGED);
        }
        b.face(Of::Rough, &[Vec3::new(e0, top(m), m), Vec3::new(e1, top(m), m), Vec3::new(e1, top(n), n), Vec3::new(e0, top(n), n)], Vec3::Y, AGED);
        if inside {
            b.face(Of::Rough, &[Vec3::new(e0, low(m), m), Vec3::new(e1, low(m), m), Vec3::new(e1, low(n), n), Vec3::new(e0, low(n), n)], Vec3::NEG_Y, AGED);
        }
    }
}

/// Barrels, bales, chests and timber on the quays.
fn goods(b: &mut Build, side: f32) {
    if !b.fine {
        return;
    }
    let salt = if side < 0.0 { 11 } else { 12 };
    for k in 0..46 {
        let n = side * (17.0 + 158.0 * (k as f32 + 0.7 * chance(k, salt)) / 46.0);
        if (SLIP.0 - SLIP.1 - 5.0..SLIP.0 + SLIP.1 + 5.0).contains(&n) || (n + CRANE.1).abs() < 0.1 || (n - CRANE.1).abs() < 7.0 {
            continue;
        }
        let e = if chance(k, salt + 2) < 0.62 { 0.3 + 2.2 * chance(k, salt + 4) } else { 12.6 + 1.9 * chance(k, salt + 4) };
        let place = Transform::from_xyz(e, TOP + if e < 3.0 { 0.24 } else { 0.03 }, n).with_rotation(Quat::from_rotation_y((chance(k, salt + 6) - 0.5) * 0.9));
        let at = |x: f32, y: f32, z: f32| place * Transform::from_xyz(x, y, z);
        match (chance(k, salt + 8) * 5.0) as u32 {
            0 | 1 => {
                // barrels: wine, herring, salt
                let count = 3 + (chance(k, salt + 10) * 4.0) as usize;
                for j in 0..count {
                    let high = f32::from(u8::from(j >= 5)) * 0.94;
                    let foot = place.transform_point(Vec3::new((j % 5 / 2) as f32 * 0.74 - 0.6, high, (j % 5 % 2) as f32 * 0.76 - 0.3));
                    b.drum(Of::Planks, foot, (0.29, 0.35), (0.0, 0.47), (8, 0.0, TAU), WORN);
                    b.drum(Of::Planks, foot, (0.35, 0.29), (0.47, 0.94), (8, 0.0, TAU), WORN);
                    b.drum(Of::Iron, foot, (0.355, 0.355), (0.4, 0.54), (8, 0.0, TAU), PLAIN);
                    b.floor(Of::Planks, foot + Vec3::Y * 0.92, 0.29, 8, WORN);
                }
            }
            2 => {
                // bales of English wool, sewn in cloth
                for j in 0..5 {
                    let (row, high) = (j % 3, j / 3);
                    let own = 0.86 + 0.2 * chance(k * 7 + j, 3);
                    let spot = at(0.0, high as f32 * 0.72, row as f32 * 1.0 - 1.0 + high as f32 * 0.5);
                    b.block(Of::Plaster, spot, Vec3::new(-0.7, 0.0, -0.45), Vec3::new(0.7, 0.7, 0.45), [own, own * 0.95, own * 0.84]);
                    for x in [-0.36, 0.36] {
                        b.block(Of::Wood, spot, Vec3::new(x - 0.03, 0.0, -0.47), Vec3::new(x + 0.03, 0.72, 0.47), OAK);
                    }
                }
            }
            3 => {
                for j in 0..4 {
                    let size = 0.5 + 0.34 * chance(k * 5 + j, 9);
                    let spot = at(if j == 3 { 0.1 } else { j as f32 * 0.95 - 0.95 }, if j == 3 { 0.62 } else { 0.0 }, 0.3 * chance(k + j, 5)) * Transform::from_rotation(Quat::from_rotation_y(chance(k + j, 7) * 0.5));
                    b.block(Of::Planks, spot, Vec3::new(-size * 0.6, 0.0, -size * 0.6), Vec3::new(size * 0.6, size, size * 0.6), DEAL);
                    b.block(Of::Wood, spot, Vec3::new(-size * 0.62, size * 0.42, -size * 0.62), Vec3::new(size * 0.62, size * 0.56, size * 0.62), OAK);
                }
            }
            _ => {
                // timber from the Baltic
                for j in 0..9 {
                    let (row, high) = if j < 4 { (j as f32, 0.0) } else if j < 7 { (j as f32 - 3.5, 1.0) } else { (j as f32 - 6.0, 2.0) };
                    let (a, c) = (Vec3::new(row * 0.4 - 0.6, 0.18 + high * 0.33, -2.1), Vec3::new(row * 0.4 - 0.6, 0.18 + high * 0.33, 2.1));
                    b.beam(Of::Planks, place.transform_point(a), place.transform_point(c), (0.34, 0.3), DEAL);
                }
            }
        }
    }
}

/// Where the great crane stands: inland from the quay, and along it.
const CRANE: (f32, f32) = (1.3, -61.0);

/// The great crane, as it stood in Bruges: a house of oak that turns on its foot, with a neck like the bird it is named after. Men who walk in the two wheels lift the goods.
fn crane(b: &mut Build) {
    // (its own x points to the water)
    let at = Transform::from_xyz(CRANE.0, QUAY, CRANE.1).with_rotation(Quat::from_rotation_y(PI));
    let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
    let sides = if b.fine { 12 } else { 6 };
    b.drum(Of::Rough, p(0.0, 0.0, 0.0), (3.5, 3.3), (0.0, 1.3), (sides, 0.0, TAU), PALE);
    b.floor(Of::Rough, p(0.0, 1.3, 0.0), 3.3, sides, AGED);
    // the post it turns on, and what holds that up
    b.beam(Of::Wood, p(0.0, 1.2, 0.0), p(0.0, 7.0, 0.0), (1.1, 1.1), OAK);
    for k in 0..if b.fine { 8 } else { 4 } {
        let a = k as f32 * if b.fine { FRAC_PI_4 } else { FRAC_PI_2 } + FRAC_PI_4;
        b.beam(Of::Wood, p(a.cos() * 2.9, 1.2, a.sin() * 2.9), p(a.cos() * 0.5, 5.6, a.sin() * 0.5), (0.34, 0.34), OAK);
    }
    // the house
    let (x0, x1, z, floor, eaves, ridge) = (-5.4, 3.0, 2.1, 6.4, 12.4, 16.6);
    b.block(Of::Planks, at, Vec3::new(x0, floor, -z), Vec3::new(x1, eaves, z), DEAL);
    b.face(Of::Wood, &[p(x0, floor, -z), p(x1, floor, -z), p(x1, floor, z), p(x0, floor, z)], Vec3::NEG_Y, OAK);
    b.slopes(Of::Slate, at, (x0 - 0.5, x1 + 0.5), z, (eaves, ridge));
    for (x, out) in [(x0, Vec3::NEG_X), (x1, Vec3::X)] {
        b.face(Of::Planks, &[p(x, eaves, -z), p(x, eaves, z), p(x, ridge, 0.0)], at.rotation * out, WORN);
    }
    if b.fine {
        for x in [x0, -2.6, 0.2, x1] {
            for s in [-1.0f32, 1.0] {
                b.beam(Of::Wood, p(x, floor - 0.2, s * (z + 0.05)), p(x, eaves + 0.1, s * (z + 0.05)), (0.32, 0.3), OAK);
            }
        }
        for y in [floor, 9.4, eaves] {
            for s in [-1.0f32, 1.0] {
                b.beam(Of::Wood, p(x0 - 0.15, y, s * (z + 0.06)), p(x1 + 0.15, y, s * (z + 0.06)), (0.3, 0.32), OAK);
            }
        }
        for s in [-1.0f32, 1.0] {
            b.light(at * facing(Vec3::new(1.7, 10.0, s * (z + 0.02)), Vec3::Z * s), 0.9, 1.2);
        }
        // the ladder
        for s in [-0.3, 0.3] {
            b.beam(Of::Wood, p(-3.3, 0.0, s), p(-5.6, floor + 0.4, s), (0.1, 0.12), OAK);
        }
        for k in 1..13 {
            let t = k as f32 / 13.0;
            let mid = Vec3::new(-3.3, 0.0, 0.0).lerp(Vec3::new(-5.6, floor + 0.4, 0.0), t);
            b.beam(Of::Wood, p(mid.x, mid.y, -0.32), p(mid.x, mid.y, 0.32), (0.07, 0.07), OAK);
        }
    }
    // the wheels
    let (hub, radius, spokes) = (Vec3::new(-1.7, 9.2, 0.0), 3.5, if b.fine { 20 } else { 10 });
    for s in [-1.0f32, 1.0] {
        let (near, far) = (z + 0.35, z + 1.95);
        for depth in [near, far] {
            b.ring(Of::Wood, at * facing(hub + Vec3::Z * s * depth, Vec3::Z * s), (radius - 0.34, radius), (-0.1, 0.1), spokes, OAK);
            for k in 0..if b.fine { 4 } else { 2 } {
                let a = k as f32 * if b.fine { FRAC_PI_4 } else { FRAC_PI_2 } + 0.3;
                let reach = Vec3::new(a.cos(), a.sin(), 0.0) * (radius - 0.2);
                let middle = hub + Vec3::Z * s * depth;
                b.beam(Of::Wood, at.transform_point(middle - reach), at.transform_point(middle + reach), (0.2, 0.2), OAK);
            }
        }
        for k in 0..spokes {
            // the boards they tread on
            let (a, c) = (k as f32 * TAU / spokes as f32, (k + 1) as f32 * TAU / spokes as f32);
            let r = |a: f32, z: f32| at.transform_point(hub + Vec3::new(a.cos() * (radius - 0.12), a.sin() * (radius - 0.12), s * z));
            let out = at.rotation * Vec3::new(((a + c) * 0.5).cos(), ((a + c) * 0.5).sin(), 0.0);
            let corners = [r(a, near), r(c, near), r(c, far), r(a, far)];
            b.face(Of::Planks, &corners, out, WORN);
            b.face(Of::Planks, &corners, -out, WORN);
        }
        b.beam(Of::Wood, at.transform_point(hub + Vec3::Z * s * (z - 0.2)), at.transform_point(hub + Vec3::Z * s * (far + 0.35)), (0.5, 0.5), OAK);
    }
    // the neck, over the ship that lies there
    let neck = [Vec3::new(-4.6, 10.6, 0.0), Vec3::new(3.4, 15.2, 0.0), Vec3::new(9.0, 20.6, 0.0), Vec3::new(12.8, 25.4, 0.0), Vec3::new(15.4, 26.6, 0.0)];
    for (k, pair) in neck.windows(2).enumerate() {
        for s in [-1.0f32, 1.0] {
            let wide = |k: usize| Vec3::Z * s * [1.3, 1.0, 0.7, 0.42, 0.3][k];
            b.beam(Of::Wood, at.transform_point(pair[0] + wide(k)), at.transform_point(pair[1] + wide(k + 1)), (0.42, 0.6), OAK);
        }
        if b.fine {
            for t in [0.15, 0.5, 0.85] {
                let mid = pair[0].lerp(pair[1], t);
                b.beam(Of::Wood, at.transform_point(mid - Vec3::Z * 1.0 * (1.0 - 0.18 * k as f32)), at.transform_point(mid + Vec3::Z * 1.0 * (1.0 - 0.18 * k as f32)), (0.18, 0.18), OAK);
            }
        }
    }
    for s in [-1.0f32, 1.0] {
        // (struts from the house, and stays from its ridge)
        b.beam(Of::Wood, p(3.0, 7.4, s * 1.4), p(9.2, 20.4, s * 0.6), (0.34, 0.4), OAK);
        b.beam(Of::Iron, p(0.4, 16.8, s * 0.2), p(12.6, 25.6, s * 0.3), (0.09, 0.09), PLAIN);
    }
    // the bird on its head
    b.cone(Of::Slate, p(13.6, 26.4, 0.0), 1.3, 2.2, if b.fine { 8 } else { 4 }, PLAIN);
    b.beam(Of::Gold, p(13.2, 29.0, 0.0), p(14.7, 29.5, 0.0), (0.24, 0.42), PLAIN);
    b.beam(Of::Gold, p(14.6, 29.5, 0.0), p(15.2, 30.4, 0.0), (0.14, 0.16), PLAIN);
    b.beam(Of::Gold, p(13.6, 28.3, 0.0), p(13.6, 29.1, 0.0), (0.08, 0.08), PLAIN);
    // the rope with its hook, and a bale of wool on it
    b.beam(Of::Wood, p(15.1, 26.4, 0.0), p(15.1, 12.6, 0.0), (0.09, 0.09), OAK);
    b.beam(Of::Wood, p(15.1, 26.7, 0.0), p(4.0, 15.6, 0.0), (0.08, 0.08), OAK);
    b.block(Of::Plaster, at, Vec3::new(14.2, 10.8, -0.6), Vec3::new(16.0, 11.9, 0.6), [0.95, 0.9, 0.78]);
    b.face(Of::Plaster, &[p(14.2, 10.8, -0.6), p(16.0, 10.8, -0.6), p(16.0, 10.8, 0.6), p(14.2, 10.8, 0.6)], Vec3::NEG_Y, AGED);
    for x in [14.3, 15.9] {
        b.beam(Of::Wood, p(x, 11.9, 0.0), p(15.1, 12.7, 0.0), (0.07, 0.07), OAK);
    }
}

/// The warehouses in a row, on one side of the dock: each merchant has his own gable to the water.
fn stores(b: &mut Build, side: f32) {
    const HOUSES: usize = 7;
    let (from, to, front, back) = STORES;
    let wide = (to - from) / HOUSES as f32;
    for k in 0..HOUSES {
        let own = |what: u32| chance(k + if side < 0.0 { 20 } else { 40 }, what);
        let n = side * (from + wide * (k as f32 + 0.5));
        let half = wide * 0.5 - 0.03;
        let pick = (k * 3 + if side < 0.0 { 1 } else { 4 }) % 7;
        let (of, tint) = match pick {
            0 | 2 | 4 => (Of::Brick, REDS[(own(1) * 4.0) as usize % 4]),
            1 => (Of::Stone, PALE.map(|c| c * 0.62)),
            3 => (Of::Plaster, [0.92, 0.84, 0.68]),
            5 => (Of::Brick, REDS[2]),
            _ => (Of::Plaster, [0.86, 0.72, 0.6]),
        };
        let floors = 2 + usize::from(own(2) > 0.45);
        let eaves = TOP + 4.4 + floors as f32 * 3.3;
        let ridge = eaves + half * (1.25 + own(3) * 0.3);
        let roof = if own(4) < 0.68 { Of::Tile } else { Of::Slate };
        b.block(of, Transform::IDENTITY, Vec3::new(front, TOP - 0.4, n - half), Vec3::new(back, eaves, n + half), tint);
        b.slopes(roof, Transform::from_xyz(0.0, 0.0, n), (front + 0.2, back - 0.2), half, (eaves, ridge));
        // a chimney
        b.block(Of::Brick, Transform::IDENTITY, Vec3::new(back - 4.2, eaves, n - 0.5), Vec3::new(back - 3.2, ridge + 1.6, n + 0.5), REDS[3]);
        for (e, out) in [(front, Vec3::NEG_X), (back, Vec3::X)] {
            let wall = facing(Vec3::new(e, 0.0, n), out);
            let on = |x: f32, y: f32| wall * Transform::from_xyz(x, y, 0.0);
            let water = out.x < 0.0;
            b.stepped(of, wall, half, (eaves, ridge), 6, tint);
            // the great door, with a window on both sides of it
            let door = if water { 1.45 } else { 0.95 };
            b.pane(Of::Wood, on(0.0, TOP), (door, 1.9), 0.05);
            b.band(Of::Stone, on(0.0, TOP), (door, 1.9), 0.3, (0.0, 0.3), TRIM);
            for x in [-1.0f32, 1.0] {
                b.light(on(x * half * 0.66, TOP + 1.2), 1.15, 1.7);
            }
            for floor in 0..floors {
                let y = TOP + 4.4 + floor as f32 * 3.3;
                if water {
                    // (what comes up on the rope goes in here)
                    let corners = [(-0.72, 0.0), (0.72, 0.0), (0.72, 2.15), (-0.72, 2.15)].map(|(x, h)| on(x, y + 0.35).transform_point(Vec3::new(0.0, h, 0.05)));
                    b.face(Of::Wood, &corners, out, OAK);
                    if b.fine {
                        for (l, h, r, t) in [(-0.92, 0.0, -0.72, 2.35), (0.72, 0.0, 0.92, 2.35), (-0.72, 2.15, 0.72, 2.35), (-1.0, -0.16, 1.0, 0.0)] {
                            b.block(Of::Stone, on(0.0, y + 0.35), Vec3::new(l, h, 0.0), Vec3::new(r, t, 0.16), TRIM);
                        }
                    }
                } else {
                    b.light(on(0.0, y + 0.8), 1.1, 1.5);
                }
                for x in [-1.0f32, 1.0] {
                    b.light(on(x * half * 0.64, y + 0.75), 1.1, 1.55);
                }
                if b.fine {
                    b.block(Of::Stone, wall, Vec3::new(-half, y - 0.32, 0.0), Vec3::new(half, y - 0.12, 0.13), TRIM);
                }
            }
            b.light(on(0.0, eaves + 0.6), 1.0, 1.4);
            if water {
                // the beam with the pulley
                let y = ridge - 1.0;
                b.beam(Of::Wood, on(0.0, y).transform_point(Vec3::new(0.0, 0.0, -0.5)), on(0.0, y).transform_point(Vec3::new(0.0, 0.0, 1.9)), (0.26, 0.32), OAK);
                if b.fine {
                    let low = TOP + 1.6 + own(6) * 7.0;
                    let hook = |y: f32| wall.transform_point(Vec3::new(0.0, y, 1.65));
                    b.beam(Of::Wood, hook(y), hook(low), (0.05, 0.05), OAK);
                    if own(7) < 0.6 {
                        b.block(Of::Plaster, wall * Transform::from_xyz(0.0, low - 0.8, 1.65), Vec3::new(-0.6, 0.0, -0.4), Vec3::new(0.6, 0.8, 0.4), [0.9, 0.85, 0.74]);
                    }
                }
            }
        }
    }
}

/// The Water Hall over the dock: boats sail in at its gate and unload under its roof; above that lies the cloth. At its end stands the tower of the toll house.
fn water_hall(b: &mut Build) {
    let (e0, e1, half) = (15.0, 82.0, 14.0);
    let (floor, eaves, ridge) = (11.4, 18.6, 34.0);
    let bays = 11;
    let bay = (e1 - e0) / bays as f32;
    let steps = if b.fine { 5 } else { 2 };
    let line = arch(bay * 0.5 - 0.65, 3.4, steps);
    for side in [-1.0f32, 1.0] {
        let out = Vec3::Z * side;
        for k in 0..bays {
            let e = e0 + bay * (k as f32 + 0.5);
            let at = facing(Vec3::new(e, TOP, side * (half - 0.5)), out);
            b.pierced(Of::Stone, at, (-bay * 0.5, bay * 0.5), floor - TOP, &line, 1.0, PALE.map(|c| c * 0.66));
            let wall = facing(Vec3::new(e, 0.0, side * half), out);
            b.window(wall * Transform::from_xyz(0.0, floor + 1.3, 0.0), 1.0, 2.9);
            // a buttress on each pier, and a dormer on every other bay
            b.block(Of::Stone, wall, Vec3::new(-bay * 0.5 - 0.45, TOP - 0.3, 0.0), Vec3::new(-bay * 0.5 + 0.45, floor + 3.6, 0.75), TRIM.map(|c| c * 0.62));
            if b.fine {
                b.band(Of::Stone, at * Transform::from_xyz(0.0, 0.0, 0.5), (bay * 0.5 - 0.65, 3.4), 0.3, (0.0, 0.16), TRIM.map(|c| c * 0.7));
            }
            if k % 2 == 1 {
                let y = eaves + 3.0;
                let out_there = half - (y - eaves) / (ridge - eaves) * half;
                let dormer = facing(Vec3::new(e, 0.0, side * (out_there + 0.35)), out);
                b.block(Of::Planks, dormer, Vec3::new(-0.9, y - 0.4, -2.0), Vec3::new(0.9, y + 1.6, 0.0), DEAL);
                b.face(Of::Planks, &[Vec3::new(-0.9, y + 1.6, 0.0), Vec3::new(0.9, y + 1.6, 0.0), Vec3::new(0.0, y + 2.9, 0.0)].map(|v| dormer.transform_point(v)), out, DEAL);
                b.slopes(Of::Slate, dormer * Transform::from_rotation(Quat::from_rotation_y(-FRAC_PI_2)), (-3.0, 0.25), 0.9, (y + 1.6, y + 2.95));
                b.light(dormer * Transform::from_xyz(0.0, y - 0.05, 0.0), 1.0, 1.3);
            }
        }
        // the walls of the floor above
        let (l, r) = if side < 0.0 { (-half, -half + 0.8) } else { (half - 0.8, half) };
        b.block(Of::Brick, Transform::IDENTITY, Vec3::new(e0, floor, l), Vec3::new(e1, eaves, r), REDS[0]);
        b.block(Of::Stone, Transform::IDENTITY, Vec3::new(e0, floor - 0.2, if side < 0.0 { -half - 0.2 } else { half - 0.6 }), Vec3::new(e1, floor + 0.2, if side < 0.0 { -half + 0.6 } else { half + 0.2 }), TRIM.map(|c| c * 0.7));
        // inside, posts of oak stand along the water
        for k in 1..bays {
            let e = e0 + bay * k as f32;
            b.block(Of::Wood, Transform::from_xyz(e, QUAY, side * (WATER + 1.3)), Vec3::new(-0.3, 0.0, -0.3), Vec3::new(0.3, floor - QUAY, 0.3), OAK);
            if b.fine {
                b.beam(Of::Wood, Vec3::new(e, floor - 3.2, side * (WATER + 1.3)), Vec3::new(e, floor - 0.5, side * (WATER - 1.6)), (0.3, 0.32), OAK);
            }
        }
    }
    // the ceiling over the water, on its beams
    b.face(Of::Planks, &[Vec3::new(e0, floor - 0.1, -half), Vec3::new(e1, floor - 0.1, -half), Vec3::new(e1, floor - 0.1, half), Vec3::new(e0, floor - 0.1, half)], Vec3::NEG_Y, WORN);
    if b.fine {
        for k in 0..=bays {
            let e = (e0 + bay * k as f32).clamp(e0 + 0.7, e1 - 0.7);
            b.beam(Of::Wood, Vec3::new(e, floor - 0.4, -half + 0.4), Vec3::new(e, floor - 0.4, half - 0.4), (0.42, 0.55), OAK);
        }
    }
    let along = Transform::IDENTITY;
    b.slopes(Of::Slate, along, (e0 + 0.3, e1 - 0.3), half, (eaves, ridge));
    // the front over the water, with its gate
    let grey = PALE.map(|c| c * 0.7);
    let front = facing(Vec3::new(e0, 0.0, 0.0), Vec3::NEG_X);
    let gate: Vec<Vec2> = bow(WATER, 3.2, 6.9, if b.fine { 14 } else { 6 });
    b.pierced(Of::Stone, front * Transform::from_xyz(0.0, 0.0, -0.6), (-half, half), floor, &gate, 1.2, grey);
    b.block(Of::Stone, front, Vec3::new(-half, floor, -1.2), Vec3::new(half, eaves, 0.0), grey);
    b.stepped(Of::Stone, front, half, (eaves, ridge), 9, grey);
    b.rose(front * Transform::from_xyz(0.0, eaves + 4.2, 0.0), 2.9);
    for x in [-7.2, -3.6, 0.0, 3.6, 7.2] {
        b.window(front * Transform::from_xyz(x, floor + 1.2, 0.0), 1.0, 2.9);
    }
    // (the lion of Flanders over the gate, in gold on black)
    b.block(Of::Iron, front, Vec3::new(-1.0, floor - 1.05, 0.0), Vec3::new(1.0, floor + 0.75, 0.12), PLAIN);
    b.block(Of::Gold, front, Vec3::new(-0.6, floor - 0.6, 0.12), Vec3::new(0.6, floor + 0.35, 0.2), PLAIN);
    for side in [-1.0f32, 1.0] {
        // a round turret on each corner
        let at = Vec3::new(e0 + 0.2, 0.0, side * (half + 0.1));
        let sides = if b.fine { 10 } else { 6 };
        b.drum(Of::Stone, at, (1.7, 1.6), (TOP - 0.4, eaves + 4.6), (sides, 0.0, TAU), TRIM.map(|c| c * 0.62));
        b.drum(Of::Stone, at, (1.6, 2.0), (eaves + 4.6, eaves + 5.4), (sides, 0.0, TAU), TRIM.map(|c| c * 0.7));
        b.cone(Of::Slate, at + Vec3::Y * (eaves + 5.4), 2.15, 6.6, sides, PLAIN);
        b.block(Of::Gold, Transform::from_translation(at + Vec3::Y * (eaves + 11.8)), Vec3::splat(-0.12), Vec3::new(0.12, 1.1, 0.12), PLAIN);
    }
    // the back, to the square
    let rear = facing(Vec3::new(e1, 0.0, 0.0), Vec3::X);
    b.block(Of::Stone, rear, Vec3::new(-half, TOP - 0.4, -1.0), Vec3::new(half, eaves, 0.0), grey);
    b.stepped(Of::Stone, rear, half, (eaves, ridge), 9, grey);
    for x in [-10.4, 10.4] {
        b.window(rear * Transform::from_xyz(x, TOP + 2.2, 0.0), 1.1, 3.4);
        b.window(rear * Transform::from_xyz(x, floor + 1.2, 0.0), 1.1, 3.0);
    }
    toll_tower(b, e1);
}

/// The tower of the toll house: every ship pays here, and its bells tell when the gates close.
fn toll_tower(b: &mut Build, from: f32) {
    let half = 6.4;
    let grey = PALE.map(|c| c * 0.72);
    let middle = Vec3::new(TOLL, 0.0, 0.0);
    b.block(Of::Stone, Transform::IDENTITY, Vec3::new(from, TOP - 0.4, -4.6), Vec3::new(TOLL, 12.0, 4.6), grey);
    b.block(Of::Stone, Transform::from_translation(middle), Vec3::new(-half, TOP - 0.4, -half), Vec3::new(half, 44.0, half), grey);
    for (k, out) in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z].into_iter().enumerate() {
        let wall = facing(middle + out * half, out);
        let on = |x: f32, y: f32| wall * Transform::from_xyz(x, y, 0.0);
        if k == 0 {
            b.portal(on(0.0, TOP), 1.7, 2.9);
        } else if k != 2 {
            b.window(on(0.0, TOP + 1.8), 1.1, 3.0);
        }
        if k != 2 {
            for x in [-2.6, 2.6] {
                b.window(on(x, 12.4), 0.85, 3.0);
            }
        }
        for x in [-2.4, 2.4] {
            b.window(on(x, 34.6), 1.15, 4.6);
        }
        b.window(on(0.0, 21.5), 0.9, 2.8);
        // the clock
        b.ring(Of::Gold, on(0.0, 30.4), (2.0, 2.3), (0.0, 0.3), if b.fine { 24 } else { 8 }, PLAIN);
        b.ring(Of::Iron, on(0.0, 30.4), (0.02, 2.0), (0.0, 0.1), if b.fine { 24 } else { 8 }, PLAIN);
        if b.fine {
            for (turn, long, wide) in [(0.9f32, 1.7, 0.11), (2.6, 1.15, 0.16)] {
                let hand = on(0.0, 30.4) * Transform::from_rotation(Quat::from_rotation_z(turn));
                b.block(Of::Gold, hand, Vec3::new(-wide * 0.5, -0.3, 0.12), Vec3::new(wide * 0.5, long, 0.2), PLAIN);
            }
            for j in 0..12 {
                let mark = on(0.0, 30.4) * Transform::from_rotation(Quat::from_rotation_z(j as f32 * TAU / 12.0));
                b.block(Of::Gold, mark, Vec3::new(-0.06, 1.55, 0.1), Vec3::new(0.06, 1.9, 0.17), PLAIN);
            }
            for y in [10.8, 19.6, 26.6, 33.2] {
                b.block(Of::Stone, wall, Vec3::new(-half - 0.2, y, 0.0), Vec3::new(half + 0.2, y + 0.35, 0.3), TRIM.map(|c| c * 0.75));
            }
        }
        // the corners
        let corner = middle + (out + Vec3::Y.cross(out)) * half;
        b.block(Of::Stone, Transform::from_translation(corner), Vec3::new(-0.8, TOP - 0.4, -0.8), Vec3::new(0.8, 44.0, 0.8), TRIM.map(|c| c * 0.68));
        let sides = if b.fine { 8 } else { 5 };
        b.drum(Of::Stone, corner, (1.0, 1.5), (42.6, 44.0), (sides, 0.0, TAU), TRIM.map(|c| c * 0.7));
        b.drum(Of::Stone, corner, (1.5, 1.4), (44.0, 48.6), (sides, 0.0, TAU), TRIM.map(|c| c * 0.68));
        b.cone(Of::Slate, corner + Vec3::Y * 48.6, 1.75, 5.4, sides, PLAIN);
    }
    b.crown(middle, half + 0.3, 44.0);
    // the bells hang in the eight-sided top
    let sides = 8;
    let turn = PI / 8.0;
    b.drum(Of::Stone, middle, (4.5, 4.4), (44.0, 54.4), (sides, turn, TAU + turn), grey);
    for k in 0..sides {
        let a = k as f32 * FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.window(facing(middle + Vec3::Y * 46.2 + out * 4.1, out), 0.95, 4.2);
    }
    b.drum(Of::Stone, middle, (4.4, 5.0), (54.4, 55.2), (sides, turn, TAU + turn), TRIM.map(|c| c * 0.75));
    b.drum(Of::Copper, middle, (5.0, 2.7), (55.2, 59.0), (sides, turn, TAU + turn), PLAIN);
    b.drum(Of::Copper, middle, (2.7, 2.3), (59.0, 62.4), (sides, turn, TAU + turn), AGED);
    b.drum(Of::Copper, middle, (2.8, 0.06), (62.4, 72.0), (sides, turn, TAU + turn), PLAIN);
    // a gilded ship turns with the wind on top of it
    b.beam(Of::Gold, middle + Vec3::new(0.0, 71.6, 0.0), middle + Vec3::new(0.0, 76.4, 0.0), (0.12, 0.12), PLAIN);
    b.beam(Of::Gold, middle + Vec3::new(-1.3, 74.0, 0.0), middle + Vec3::new(1.3, 74.0, 0.0), (0.34, 0.5), PLAIN);
    b.face(Of::Gold, &[middle + Vec3::new(-0.7, 74.4, 0.05), middle + Vec3::new(0.9, 74.4, 0.05), middle + Vec3::new(0.0, 76.2, 0.05)], Vec3::Z, PLAIN);
    b.face(Of::Gold, &[middle + Vec3::new(-0.7, 74.4, -0.05), middle + Vec3::new(0.9, 74.4, -0.05), middle + Vec3::new(0.0, 76.2, -0.05)], Vec3::NEG_Z, PLAIN);
}

/// What stands in the yard beside the slip, round the ship that is being built there.
fn yard(b: &mut Build) {
    // the scaffold along her sides
    let water = |e: f32| (-3.4 + (TOP + 3.4) * (e / SLIP.2).clamp(0.0, 1.0)).max(-1.4);
    for side in [-1.0f32, 1.0] {
        let n = SLIP.0 + side * 8.4;
        for k in 0..9 {
            let e = 5.0 + k as f32 * 5.6;
            b.beam(Of::Planks, Vec3::new(e, QUAY - 0.2, n), Vec3::new(e, 13.0 + 0.4 * chance(k, 3), n), (0.2, 0.2), DEAL);
            if b.fine {
                // (the shores that keep her upright)
                b.beam(Of::Planks, Vec3::new(e + 1.6, water(e) + 0.2, SLIP.0 + side * 6.9), Vec3::new(e + 1.6, 6.6, SLIP.0 + side * 5.0), (0.24, 0.24), DEAL);
                b.beam(Of::Planks, Vec3::new(e, 6.0, n), Vec3::new(e, 6.0, n - side * 2.2), (0.14, 0.14), DEAL);
                b.beam(Of::Planks, Vec3::new(e, 9.6, n), Vec3::new(e, 9.6, n - side * 2.0), (0.14, 0.14), DEAL);
            }
        }
        for y in [6.1, 9.7] {
            for off in if b.fine { vec![0.5, 1.0, 1.5] } else { vec![1.0] } {
                b.beam(Of::Planks, Vec3::new(4.0, y + 0.1, n - side * off), Vec3::new(51.0, y + 0.1, n - side * off), (0.44, 0.07), WORN);
            }
        }
    }
    // the sheers: two poles that lean together, with a rope between, to lift the ribs
    let head = Vec3::new(31.0, 23.0, SLIP.0);
    for side in [-1.0f32, 1.0] {
        b.beam(Of::Wood, Vec3::new(28.0, QUAY, SLIP.0 + side * 9.4), head + Vec3::Z * side * -0.6, (0.42, 0.42), OAK);
        b.beam(Of::Wood, head, Vec3::new(57.0, QUAY, SLIP.0 + side * 9.0), (0.07, 0.07), OAK);
    }
    b.beam(Of::Wood, head, Vec3::new(31.0, 13.6, SLIP.0), (0.08, 0.08), OAK);
    // the oak that lies ready
    for (e, n, long) in [(6.0, 128.0, 9.0), (14.0, 128.4, 10.0), (59.5, 131.0, 9.0), (59.5, 160.0, 8.0)] {
        for j in 0..if b.fine { 12 } else { 3 } {
            let (row, high, size) = if b.fine { ([0, 1, 2, 3, 4, 0, 1, 2, 3, 0, 1, 2][j], usize::from(j > 4) + usize::from(j > 8), 0.42) } else { (0, j, 1.0) };
            let at = Vec3::new(e + (row as f32 + high as f32 * 0.5) * 0.5 - 1.1, TOP + 0.25 + high as f32 * 0.44, n);
            b.beam(Of::Planks, at - Vec3::Z * long * 0.5, at + Vec3::Z * long * 0.5, (size * if b.fine { 1.0 } else { 2.4 }, 0.42), if (row + high) % 2 == 0 { DEAL } else { WORN });
        }
    }
}

fn points(line: &[(f32, f32)]) -> Vec<Vec2> {
    let mut line: Vec<Vec2> = line.iter().map(|&(e, n)| Vec2::new(e, n)).collect();
    // (from the edge of the quay on)
    let t = (line[0].x - FACE) / (line[0].x - line[1].x);
    line[0] = line[0].lerp(line[1], t);
    line
}

/// A mole: a broad pavement with a road in its middle, and a parapet on the side of the sea.
fn mole(b: &mut Build, line: &[(f32, f32)], end: f32) {
    let line = points(line);
    let basin = Vec2::new(-90.0, 0.0);
    for side in [-1.0f32, 1.0] {
        // (the pavement goes right up to the middle: under it lies the road that the town drew there)
        let (inner, lane, outer) = (line.clone(), beside(&line, side * 2.1), beside(&line, side * BROAD));
        let middle = line.len() / 2;
        let sea = outer[middle].distance(basin) > line[middle].distance(basin);
        for k in 0..line.len() - 1 {
            let (a, c, d, f) = (inner[k], inner[k + 1], outer[k + 1], outer[k]);
            let out = ground(((d + f) - (a + c)) * 0.5, 0.0).normalize();
            b.face(Of::Rough, &[ground(a, PIER), ground(c, PIER), ground(lane[k + 1], PIER), ground(lane[k], PIER)], Vec3::Y, PALE);
            b.face(Of::Rough, &[ground(lane[k], PIER), ground(lane[k + 1], PIER), ground(d, PIER), ground(f, PIER)], Vec3::Y, AGED);
            if k == 0 {
                // a few steps up from the quay
                let (l, r) = if side < 0.0 { (a.y - BROAD + 1.0, a.y) } else { (a.y, a.y + BROAD - 1.0) };
                for step in 0..STEPS {
                    let top = QUAY + 0.05 + (STEPS - step) as f32 * STEP.1;
                    b.block(Of::Stone, Transform::IDENTITY, Vec3::new(FACE - 0.2, QUAY - 0.1, l), Vec3::new(FACE + (step + 1) as f32 * STEP.0, top, r), AGED);
                }
                b.face(Of::Rough, &[ground(a, PIER - 1.2), ground(f, PIER - 1.2), ground(f, PIER), ground(a, PIER)], ground(a - c, 0.0), AGED);
            }
            b.face(Of::Rough, &[ground(f, -5.0), ground(d, -5.0), ground(d, PIER), ground(f, PIER)], out, PALE);
            let long = f.distance(d);
            // (the last leg ends at the round head)
            let reach = if k + 2 == line.len() { long - end } else { long };
            let along = facing(ground(f.lerp(d, reach * 0.5 / long), 0.0), out);
            let half = reach * 0.5;
            if sea {
                b.battlements(Of::Rough, along * Transform::from_xyz(0.0, 0.0, -0.42), (-half, half), PIER, 0.42, PALE);
                if b.fine {
                    b.block(Of::Stone, along, Vec3::new(-half, PIER - 0.5, 0.0), Vec3::new(half, PIER - 0.15, 0.18), AGED);
                }
            } else {
                b.block(Of::Stone, along, Vec3::new(-half, PIER - 0.35, -0.8), Vec3::new(half, PIER + 0.12, 0.14), AGED);
            }
            // stones that break the waves, posts to moor at
            let steps = (reach / if b.fine { if sea { 1.5 } else { 3.4 } } else { 9.0 }) as usize;
            for j in 0..steps {
                let own = |what: u32| chance(j + k * 97 + if side > 0.0 { 1000 } else { 0 } + line.len() * 5000, what);
                let size = if b.fine { 0.8 + own(1) * 1.3 } else { 2.2 };
                let turn = Quat::from_euler(EulerRot::XYZ, own(2) * TAU, own(3) * TAU, own(4) * TAU);
                let at = along * Transform::from_xyz(-half + reach * (j as f32 + own(5)) / steps as f32, -0.75 + own(6) * 0.8, 0.5 + own(7) * 2.6) * Transform::from_rotation(turn);
                let bulk = Vec3::new(size, size * (0.6 + 0.3 * own(8)), size * (0.7 + 0.3 * own(9))) * 0.5;
                b.block(Of::Rough, at, -bulk, bulk, AGED.map(|c| c * (0.62 + own(10) * 0.25)));
                b.face(Of::Rough, &[Vec3::new(-bulk.x, -bulk.y, -bulk.z), Vec3::new(bulk.x, -bulk.y, -bulk.z), Vec3::new(bulk.x, -bulk.y, bulk.z), Vec3::new(-bulk.x, -bulk.y, bulk.z)].map(|v| at.transform_point(v)), at.rotation * Vec3::NEG_Y, AGED.map(|c| c * 0.6));
            }
            if !sea {
                for j in 0..(reach / 13.0) as usize {
                    let at = along.transform_point(Vec3::new(-half + 13.0 * (j as f32 + 0.5), PIER, -1.3));
                    b.drum(Of::Rough, at, (0.3, 0.24), (0.0, 0.85), (if b.fine { 9 } else { 4 }, 0.0, TAU), AGED);
                    if j % 3 == 1 {
                        b.cresset(at + ground(out.xz() * -0.9, 0.0), 2.6);
                    }
                }
            }
        }
    }
}

/// The head of the north mole: from its tower a chain goes over the mouth when the harbour is shut.
fn chain_tower(b: &mut Build) {
    let at = Vec3::new(NORTH_MOLE[5].0, 0.0, NORTH_MOLE[5].1);
    let sides = if b.fine { 20 } else { 10 };
    let radius = HEAD + 4.4;
    b.drum(Of::Rough, at, (radius + 0.5, radius), (-6.0, PIER + 0.12), (sides, 0.0, TAU), PALE);
    b.floor(Of::Rough, at + Vec3::Y * (PIER + 0.12), radius, sides, AGED);
    let (low, high) = (PIER, 21.0);
    let round = if b.fine { 16 } else { 8 };
    b.drum(Of::Rough, at, (5.6, 5.0), (low, high), (round, 0.0, TAU), PALE);
    b.drum(Of::Stone, at, (5.0, 5.9), (high, high + 1.1), (round, 0.0, TAU), AGED);
    b.floor(Of::Rough, at + Vec3::Y * (high + 1.1), 5.9, round, AGED);
    b.round_crown(Of::Rough, at + Vec3::Y * (high + 1.1), 5.9, round, 0.0, PALE);
    b.drum(Of::Rough, at, (2.5, 2.4), (high + 1.0, high + 6.0), (round / 2, 0.0, TAU), PALE);
    b.cone(Of::Slate, at + Vec3::Y * (high + 6.0), 3.1, 5.2, round / 2, PLAIN);
    // its door is on the side of the mole
    let back = (Vec2::from(NORTH_MOLE[4]) - Vec2::from(NORTH_MOLE[5])).normalize();
    let back = ground(back, 0.0);
    b.pane(Of::Wood, facing(at + Vec3::Y * (PIER + 0.12) + back * 5.52, back), (0.9, 1.7), 0.08);
    b.band(Of::Stone, facing(at + Vec3::Y * (PIER + 0.12) + back * 5.4, back), (0.9, 1.7), 0.3, (0.0, 0.45), TRIM);
    for k in 0..if b.fine { 6 } else { 0 } {
        let a = k as f32 * TAU / 6.0 + 0.4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        for y in [10.5, 16.2] {
            b.block(Of::Iron, facing(at + Vec3::Y * y + out * (5.6 - 0.6 * (y - low) / (high - low)), out), Vec3::new(-0.13, 0.0, -0.2), Vec3::new(0.13, 1.5, 0.02), PLAIN);
        }
    }
    // the chain goes down into the water, towards the lighthouse
    let way = ground((Vec2::from(SOUTH_MOLE[6]) - Vec2::from(NORTH_MOLE[5])).normalize(), 0.0);
    let (from, to) = (at + way * 5.2 + Vec3::Y * 9.0, at + way * 17.5 - Vec3::Y * 1.4);
    let links = if b.fine { 26 } else { 1 };
    for k in 0..links {
        let point = |t: f32| from.lerp(to, t) - Vec3::Y * 1.6 * (t * PI).sin();
        let (t0, t1) = (k as f32 / links as f32, (k as f32 + if b.fine { 0.86 } else { 1.0 }) / links as f32);
        let size = if k % 2 == 0 { (0.4, 0.12) } else { (0.12, 0.4) };
        b.beam(Of::Iron, point(t0), point(t1), size, PLAIN);
    }
    b.cresset(at + way.cross(Vec3::Y) * 9.6 + Vec3::Y * (PIER + 0.12), 3.0);
}

/// Where the fire of the lighthouse burns, over the middle of its bastion.
const FIRE: f32 = 82.0;

/// The great lighthouse, after the fire towers of the Flemish coast (that of Nieuwpoort, 1284, still stands), but as high as the one of Alexandria is said to have been.
fn lighthouse(b: &mut Build) {
    let at = ground(Vec2::from(SOUTH_MOLE[6]), 0.0);
    let sides = if b.fine { 24 } else { 12 };
    let radius = BASTION + 4.6;
    let deck = 9.6;
    b.drum(Of::Rough, at, (radius + 1.5, radius), (-6.0, deck), (sides, 0.0, TAU), PALE);
    b.drum(Of::Stone, at, (radius, radius + 0.35), (deck - 0.9, deck - 0.5), (sides, 0.0, TAU), AGED);
    b.drum(Of::Stone, at, (radius + 0.35, radius + 0.3), (deck - 0.5, deck), (sides, 0.0, TAU), AGED);
    b.floor(Of::Rough, at + Vec3::Y * deck, radius + 0.3, sides, AGED);
    b.round_crown(Of::Rough, at + Vec3::Y * deck, radius + 0.3, sides, 0.0, PALE);
    // the gate where the mole comes in
    let back = ground((Vec2::from(SOUTH_MOLE[5]) - Vec2::from(SOUTH_MOLE[6])).normalize(), 0.0);
    let gate = facing(at + Vec3::Y * PIER + back * (radius + 0.35), back);
    b.block(Of::Rough, gate, Vec3::new(-3.6, -1.0, -3.0), Vec3::new(3.6, 7.2, 0.6), PALE);
    b.battlements(Of::Rough, gate * Transform::from_xyz(0.0, 0.0, 0.25), (-3.6, 3.6), 7.2, 0.35, PALE);
    b.pane(Of::Wood, gate, (1.5, 2.2), 0.66);
    b.band(Of::Stone, gate, (1.5, 2.2), 0.4, (0.55, 0.95), TRIM);
    if b.fine {
        // guns that look out over the sea
        for k in 0..sides {
            let a = TAU * (k as f32 + 0.5) / sides as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            if k % 3 != 0 || out.dot(back) > 0.5 || out.x > 0.35 {
                continue;
            }
            let gun = at + Vec3::Y * (deck + 0.75);
            b.beam(Of::Iron, gun + out * (radius - 3.4), gun + out * (radius + 0.7), (0.5, 0.5), PLAIN);
            b.beam(Of::Wood, gun + out * (radius - 3.6) - Vec3::Y * 0.42, gun + out * (radius - 1.4) - Vec3::Y * 0.42, (1.0, 0.5), OAK);
        }
    }
    // the first part: a square tower of brick with corners of stone
    let (half, first) = (7.6, 40.0);
    let brick = REDS[1];
    b.drum(Of::Stone, at, ((half + 1.2) * 2f32.sqrt(), (half + 0.25) * 2f32.sqrt()), (deck, deck + 2.6), (4, FRAC_PI_4, TAU + FRAC_PI_4), AGED.map(|c| c * 0.8));
    b.block(Of::Brick, Transform::from_translation(at), Vec3::new(-half, deck, -half), Vec3::new(half, first, half), brick);
    for (k, out) in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z].into_iter().enumerate() {
        let wall = facing(at + out * half, out);
        let on = |x: f32, y: f32| wall * Transform::from_xyz(x, y, 0.0);
        if k == 1 {
            b.portal(on(0.0, deck) * Transform::from_xyz(0.0, 0.0, 0.9), 1.5, 2.9);
        }
        for y in [19.0, 28.6] {
            // blind arches with a window in the middle one
            for x in [-4.4, 0.0, 4.4] {
                if x == 0.0 {
                    b.window(on(x, y), 1.0, 3.6);
                } else {
                    b.band(Of::Stone, on(x, y), (1.0, 3.6), 0.3, (0.0, 0.3), AGED);
                }
            }
        }
        for y in [17.0, 26.6, 36.4] {
            b.block(Of::Stone, wall, Vec3::new(-half, y, 0.0), Vec3::new(half, y + 0.5, 0.32), AGED);
        }
        let corner = at + (out + Vec3::Y.cross(out)) * half;
        if b.fine {
            for j in 0..23 {
                let y = deck + 2.6 + j as f32 * 1.2;
                let long = if (j + k) % 2 == 0 { 0.8 } else { 1.35 };
                let own = |v: Vec3| if v.dot(out).abs() > 0.5 { long } else { 2.15 - long };
                let size = Vec3::new(own(Vec3::X), 0.0, own(Vec3::Z));
                b.block(Of::Stone, Transform::from_translation(corner), Vec3::new(-size.x, y, -size.z), Vec3::new(size.x, y + 1.2, size.z), AGED);
            }
        } else {
            b.block(Of::Stone, Transform::from_translation(corner), Vec3::new(-0.9, deck, -0.9), Vec3::new(0.9, first, 0.9), AGED);
        }
    }
    b.crown(at, half + 0.6, first);
    // the second has eight sides
    let (turn, second) = (PI / 8.0, 65.0);
    let eight = |k: f32| (8, turn, TAU * k + turn);
    b.drum(Of::Brick, at, (6.5, 5.7), (first, second), eight(1.0), brick);
    for y in [first, 47.6, 56.0] {
        let r = 6.5 - 0.8 * (y - first) / (second - first) + 0.25;
        b.drum(Of::Stone, at, (r, r), (y, y + 0.6), eight(1.0), AGED);
        b.drum(Of::Stone, at, (r, r - 0.3), (y + 0.6, y + 0.8), eight(1.0), AGED);
    }
    for k in 0..8 {
        let a = k as f32 * FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let r = |y: f32| (6.5 - 0.8 * (y - first) / (second - first)) * (PI / 8.0).cos();
        b.window(facing(at + Vec3::Y * 58.0 + out * r(61.0), out), 0.8, 3.0);
        if k % 2 == 0 {
            b.window(facing(at + Vec3::Y * 49.4 + out * r(52.0), out), 0.8, 3.0);
        }
        let edge = a + turn;
        let foot = |y: f32| at + Vec3::new(edge.cos(), 0.0, edge.sin()) * (r(y) / (PI / 8.0).cos()) + Vec3::Y * y;
        b.beam(Of::Stone, foot(first), foot(second), (0.7, 0.7), AGED);
    }
    b.drum(Of::Stone, at, (5.7, 7.0), (second, second + 1.5), eight(1.0), AGED);
    b.floor(Of::Rough, at + Vec3::Y * (second + 1.5), 7.0, 16, AGED);
    b.round_crown(Of::Stone, at + Vec3::Y * (second + 1.5), 7.0, 8, turn, AGED);
    // the third is round, and carries the fire
    let (round, third) = (if b.fine { 16 } else { 8 }, 78.0);
    b.drum(Of::Stone, at, (4.3, 3.9), (second + 1.4, third), (round, 0.0, TAU), AGED);
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2 + FRAC_PI_4;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.window(facing(at + Vec3::Y * 70.4 + out * 4.05, out), 0.75, 2.8);
    }
    b.drum(Of::Stone, at, (3.9, 5.0), (third, third + 1.0), (round, 0.0, TAU), AGED);
    b.floor(Of::Rough, at + Vec3::Y * (third + 1.0), 5.0, round, AGED);
    b.drum(Of::Iron, at, (1.0, 1.9), (third + 1.0, third + 2.9), (if b.fine { 12 } else { 6 }, 0.0, TAU), PLAIN);
    for k in 0..8 {
        let a = k as f32 * FRAC_PI_4;
        let foot = at + Vec3::new(a.cos() * 4.3, third + 1.0, a.sin() * 4.3);
        b.beam(Of::Stone, foot, foot + Vec3::Y * 7.6, (0.6, 0.6), AGED);
        if b.fine {
            let next = at + Vec3::new((a + FRAC_PI_4).cos() * 4.3, third + 1.0, (a + FRAC_PI_4).sin() * 4.3);
            b.beam(Of::Iron, foot + Vec3::Y * 1.1, next + Vec3::Y * 1.1, (0.1, 0.1), PLAIN);
        }
    }
    b.drum(Of::Stone, at, (4.6, 5.0), (third + 8.4, third + 9.4), (round, 0.0, TAU), AGED);
    for (r, y) in [((5.1, 4.6), (9.4, 11.0)), ((4.6, 3.3), (11.0, 12.8)), ((3.3, 1.2), (12.8, 14.2)), ((1.2, 0.5), (14.2, 16.0)), ((0.5, 0.05), (16.0, 19.0))] {
        b.drum(Of::Copper, at, r, (third + y.0, third + y.1), (round, 0.0, TAU), PLAIN);
    }
    b.face(Of::Rough, &(0..8).map(|k| at + Vec3::new((k as f32 * FRAC_PI_4).cos() * 4.6, third + 8.45, (k as f32 * FRAC_PI_4).sin() * 4.6)).collect::<Vec<_>>(), Vec3::NEG_Y, AGED.map(|c| c * 0.7));
    b.cross(at + Vec3::Y * (third + 18.8), 3.0);
}

/// One part of the harbour: its name, about where its middle lies, from how near its finest form is shown, and what builds it.
type Part = (&'static str, Vec3, f32, fn(&mut Build));
const PARTS: [Part; 9] = [
    ("The north quay", Vec3::new(4.0, 3.0, -90.0), 230.0, |b| quay(b, -1.0)),
    ("The south quay", Vec3::new(20.0, 3.0, 100.0), 230.0, |b| quay(b, 1.0)),
    ("The great crane", Vec3::new(0.0, 12.0, CRANE.1), 260.0, crane),
    ("The northern warehouses", Vec3::new(24.0, 10.0, -62.0), 240.0, |b| stores(b, -1.0)),
    ("The southern warehouses", Vec3::new(24.0, 10.0, 62.0), 240.0, |b| stores(b, 1.0)),
    ("The Water Hall", Vec3::new(60.0, 20.0, 0.0), 300.0, water_hall),
    ("The north mole", Vec3::new(-110.0, 4.0, -150.0), 260.0, |b| {
        mole(b, &NORTH_MOLE, HEAD + 4.0);
        chain_tower(b);
    }),
    ("The south mole", Vec3::new(-150.0, 4.0, 130.0), 260.0, |b| mole(b, &SOUTH_MOLE, BASTION + 4.2)),
    ("The great lighthouse", Vec3::new(SOUTH_MOLE[6].0, 40.0, SOUTH_MOLE[6].1), 330.0, lighthouse),
];

/// Small panes in lead, of glass that was blown and is never quite clear. Not all of them are lit alike at night.
pub(crate) fn panes() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    const SIZE: u32 = 64;
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (u, v) = ((x + y) as f32 / 16.0, (x as f32 - y as f32) / 16.0 + 8.0);
            let edge = u.fract().min(1.0 - u.fract()).min(v.fract().min(1.0 - v.fract()));
            let own = 0.75 + 0.5 * chance((u as usize % 4) * 7 + v as usize % 4, 5);
            let shade = crate::atmosphere::smooth(0.04, 0.13, edge) * own;
            data.extend([(118.0 * shade + 14.0) as u8, (132.0 * shade + 14.0) as u8, (128.0 * shade + 15.0) as u8, 255]);
        }
    }
    let size = Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    let repeat = bevy::image::ImageAddressMode::Repeat;
    image.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor { address_mode_u: repeat, address_mode_v: repeat, ..bevy::image::ImageSamplerDescriptor::linear() });
    crate::building_textures::mipmapped_at(&mut image, crate::building_textures::Kind::Colour, SIZE);
    image
}

pub(crate) struct GreatHarbourPlugin;

impl Plugin for GreatHarbourPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (raise, show, burn).chain());
    }
}

#[derive(Component)]
struct Section {
    fine: bool,
    near: f32,
    /// Where its middle is in the scene.
    at: Vec3,
}

/// The fire of the lighthouse, and the glow round it.
#[derive(Component)]
enum Blaze {
    Flame(f32),
    Glow,
}

#[derive(Resource)]
struct Lights {
    glass: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    last: f32,
}

type Forms = (Vec<[Vec<Option<Mesh>>; 2]>, crate::barriers::Cuts);

#[allow(clippy::too_many_arguments)]
fn raise(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Option<Res<WorldScene>>,
    there: Query<(), With<Section>>,
    paint: masonry::Paint,
    (mut meshes, mut materials, mut plain, mut images): (ResMut<Assets<Mesh>>, ResMut<Assets<BuildingMaterial>>, ResMut<Assets<StandardMaterial>>, ResMut<Assets<Image>>),
    time: Res<Time<Real>>,
    (mut since, mut job): (Local<f32>, Local<Option<bevy::tasks::Task<Forms>>>),
) {
    if !there.is_empty() {
        *since = 0.0;
        return;
    }
    let (Some(session), Some(scene)) = (session, scene) else { return };
    if session.harbour_city().is_none() {
        return;
    }
    *since += time.delta_secs();
    if paint.is_awaited(*since) {
        return;
    }
    let task = job.get_or_insert_with(|| {
        bevy::tasks::AsyncComputeTaskPool::get().spawn(async {
            let mut cuts = crate::barriers::Cuts::default();
            let forms = PARTS.iter().map(|part| [true, false].map(|fine| {
                let mut b = Build::new(fine);
                part.3(&mut b);
                if fine {
                    b.parts.iter().for_each(|shape| cuts.add(shape, walk::ground));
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
    let harbour = game_core::harbour(session.world().map_seed());
    let quay = Vec3::new(harbour.quay.0 - origin.x, 0.0, harbour.quay.1 - origin.y);
    commands.insert_resource(walk::HarbourWalk::new(quay.xz(), &cuts));
    let solid = paint.materials(&mut materials, origin);
    let picture = images.add(panes());
    let glass = plain.add(StandardMaterial {
        base_color_texture: Some(picture.clone()),
        emissive_texture: Some(picture),
        perceptual_roughness: 0.22,
        reflectance: 0.6,
        ..default()
    });
    for (&(name, middle, near, _), forms) in PARTS.iter().zip(shapes) {
        for (fine, parts) in [true, false].into_iter().zip(forms) {
            let root = commands.spawn((Name::new(name), Section { fine, near, at: quay + middle }, Transform::from_translation(quay), Visibility::Hidden)).id();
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
    let fire = quay + ground(Vec2::from(SOUTH_MOLE[6]), FIRE - 1.4);
    let flame = plain.add(StandardMaterial {
        base_color: Color::linear_rgb(5.2, 4.2, 3.4),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let tongues = meshes.add(crate::camp_art::flame());
    for k in 0..3 {
        let place = Transform::from_translation(fire + [Vec3::ZERO, Vec3::new(0.6, 0.0, 0.4), Vec3::new(-0.5, 0.0, 0.5)][k]);
        commands.spawn((Blaze::Flame(k as f32 * 2.3), Mesh3d(tongues.clone()), MeshMaterial3d(flame.clone()), place, NotShadowCaster));
    }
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
    commands.spawn((Blaze::Glow, Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))), MeshMaterial3d(glow.clone()), Transform::from_translation(fire + Vec3::Y * 1.6).with_scale(Vec3::splat(64.0)), NotShadowCaster));
    commands.insert_resource(Lights { glass, glow, last: -1.0 });
}

/// Light that spreads through the damp air round a fire.
pub(crate) fn halo() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    const SIZE: u32 = 128;
    let data = (0..SIZE * SIZE).flat_map(|i| {
        let p = (Vec2::new((i % SIZE) as f32, (i / SIZE) as f32) + 0.5) / SIZE as f32 * 2.0 - 1.0;
        let level = (1.0 - p.length()).max(0.0);
        let light = 0.32 * level.powi(2) + 0.68 * level.powi(7);
        [light, light, light, 1.0].map(|c| (c * 255.0) as u8)
    }).collect();
    let size = Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD)
}

fn show(camera: Single<&Transform, With<Camera3d>>, mut forms: Query<(&Section, &mut Visibility)>) {
    for (form, mut visibility) in &mut forms {
        let away = camera.translation.distance(form.at);
        let shown = away < SIGHT && (away < form.near) == form.fine;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Panes with a lamp behind them, as warm as the windows of the houses (night.rs). The glass itself goes dark: in the
/// moonlight its pale green made the lamps look white.
pub(crate) fn lamplight(glass: &mut StandardMaterial, night: f32) {
    let glow = 0.05 + night * 5.4;
    glass.emissive = LinearRgba::rgb(glow, glow * 0.27, glow * 0.07);
    glass.base_color = LinearRgba::gray(1.0 - 0.85 * night).into();
}

/// The fire leaps, and at night it and the windows give light.
fn burn(
    motion: Res<SceneMotion>,
    camera: Single<&Transform, (With<Camera3d>, Without<Blaze>)>,
    lights: Option<ResMut<Lights>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fires: Query<(&Blaze, &mut Transform)>,
) {
    let Some(mut lights) = lights else { return };
    let t = motion.elapsed_seconds();
    for (blaze, mut place) in &mut fires {
        match blaze {
            Blaze::Flame(own) => {
                let leap = 0.9 + 0.16 * (t * 8.0 + own).sin() * (t * 5.1 + own * 3.0).sin();
                place.scale = Vec3::new(3.4, 4.4 * leap, 3.4);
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
    if let Some(mut material) = materials.get_mut(&lights.glass) {
        lamplight(&mut material, night);
    }
    if let Some(mut material) = materials.get_mut(&lights.glow) {
        let level = night * 0.9;
        material.base_color = LinearRgba::rgb(level, level * 0.52, level * 0.2).into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_whole_and_looks_outwards() {
        let mut all = [0, 0];
        for (name, _, _, build) in PARTS {
            for fine in [true, false] {
                let mut b = Build::new(fine);
                build(&mut b);
                let triangles: usize = b.parts.iter().map(|part| part.indices.len() / 3).sum();
                eprintln!("{name}: {triangles} triangles");
                all[usize::from(fine)] += triangles;
                for part in &b.parts {
                    for p in part.positions.iter().map(|p| Vec3::from(*p)) {
                        assert!(p.is_finite() && p.y < 102.0 && p.x > -245.0 && p.x < 105.0 && p.z.abs() < 206.0, "{name} at {p}");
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
        assert!(all[1] < 190_000 && all[0] < 40_000, "{all:?}");
    }

    #[test]
    fn a_boat_can_sail_in_under_the_hall() {
        // (4.4 to each side of the middle and 7 over the water: a buss with her masts down)
        for (name, _, _, build) in PARTS {
            let mut b = Build::new(true);
            build(&mut b);
            for p in b.parts.iter().flat_map(|part| &part.positions).map(|p| Vec3::from(*p)) {
                let over_the_dock = p.z.abs() < 4.4 && (-3.0..DOCK.1 - 2.0).contains(&p.x);
                let free = if p.x < 13.0 { 3.6 } else { 7.0 };
                assert!(!over_the_dock || p.y > free || p.y < -3.0, "{name} is in the way at {p}");
            }
        }
    }
}
