//! What walls and gates carry besides their masonry, as in the browser (tools/assets/src/render/walls.ts
//! `decorate`, `decorateGate` and `door`; render/battery.ts; render/ivy.ts): banners, timber
//! hoardings, fire baskets, the great crossbows and guns of a rampart, spikes, ivy, and the low
//! doorways through the towers of a curtain wall.

use bevy::prelude::*;

use super::{Builder, GATE_HALF, HEIGHT, IRON, PARAPET, RAMPART, FARTHEST, WHITE, WIDTH, WOOD, WallDraw, vertex};
use crate::figure::Geo;

pub(super) const CROSSBOW: u32 = 32;
pub(super) const GUN: u32 = 64;
pub(super) const IVY: u32 = 128;
/// The styles after the masonry and the iron: ivy leaves, and what glows in a fire basket.
pub(super) const LEAVES: usize = 5;
pub(super) const EMBERS: usize = 6;
const BANNERS: u32 = 2;
const HOARDING: u32 = 4;
const BRAZIERS: u32 = 8;
const GATE_BANNERS: u32 = 1;
const GATE_BRAZIERS: u32 = 2;
const GATE_SPIKES: u32 = 4;
const CLOTH: [f32; 4] = [0.85, 0.2, 0.2, 1.0];
/// The guns are drawn larger than life: they must read from the game's camera.
const GUN_SCALE: f32 = 1.7;

/// Where a rampart's gun stands: on the run to piece `to`, this far along it.
#[derive(Clone, Copy)]
pub(super) struct Battery {
    pub to: usize,
    pub at: f32,
}

/// A wall piece as its fittings see it.
pub(super) struct Post<'a> {
    pub at: Vec2,
    /// The way each of its runs leaves it (at least one).
    pub ways: &'a [Vec2],
    /// For each of those the guns that fire over it, as how far along they stand.
    pub ports: &'a [Vec<f32>],
    pub level: usize,
    pub options: u32,
    /// A tower of the curtain wall, not just a joint in it.
    pub tower: bool,
    /// The way along the wall to its gun, and how far.
    pub gun: Option<(Vec2, f32)>,
}

impl Post<'_> {
    fn half(&self) -> f32 {
        WIDTH[self.level] * if self.options & RAMPART != 0 { 0.8 } else { 0.5 }
    }
}

impl WallDraw<'_> {
    pub(super) fn fit_post(&mut self, post: &Post) {
        if (post.at - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let (at, level, options) = (post.at, post.level, post.options);
        let walk = self.height(at) + HEIGHT[level];
        let half = post.half();
        if post.tower && level >= 1 {
            for &way in post.ways {
                self.doorway(at + way * (half + 0.295), way, walk, level);
            }
        }
        let axis = post.ways[0];
        let normal = axis.perp();
        if options & BANNERS != 0 {
            let top = if post.tower || level == 0 {
                walk + [0.35, 0.9, 0.9, 1.5][level]
            } else {
                walk
            };
            self.pennant(at, top, normal);
        }
        if options & HOARDING != 0 && level >= 2 {
            for (&way, ports) in post.ways.iter().zip(post.ports) {
                self.hoarding(at, way, ports, half, walk, level);
            }
        }
        if options & BRAZIERS != 0 && level >= 1 {
            self.brazier(at + normal * (half - 0.55), walk + 0.04);
        }
        if let Some((way, along)) = post.gun {
            let on = at + way * along;
            let across = way.perp();
            let outward = across * -self.inside(on, across);
            let foot = vertex(on - outward * 0.3 - self.origin, self.height(on) + HEIGHT[level] + 0.04);
            let place = Transform::from_translation(foot)
                .with_rotation(Quat::from_rotation_y((-outward.y).atan2(outward.x)))
                .with_scale(Vec3::splat(GUN_SCALE));
            let parts = if options & GUN != 0 { cannon() } else { crossbow() };
            for part in parts {
                self.batch(on, if part.metal { IRON } else { WOOD })
                    .piece(&part.geo, place, part.tint);
            }
        }
    }

    pub(super) fn fit_gate(&mut self, at: Vec2, axis: Vec2, level: usize, options: u32, half: f32, top: f32) {
        let normal = axis.perp();
        let cap = if level >= 1 { 0.3 } else { 0.0 };
        for side in [-1.0, 1.0] {
            let pillar = at + axis * GATE_HALF * side;
            if level >= 1 {
                let floor = self.height(pillar) + HEIGHT[level];
                self.doorway(at + axis * side * (GATE_HALF + half + 0.015), axis * side, floor, level);
            }
            if options & GATE_BANNERS != 0 {
                self.pennant(pillar, top + cap, normal * side);
            }
            if options & GATE_BRAZIERS != 0 {
                self.brazier(pillar + normal * (half + 0.35), top - 2.1);
            }
        }
        if options & GATE_SPIKES != 0 && level >= 1 {
            let origin = self.origin;
            let iron = self.batch(at, IRON);
            for k in -3..=3 {
                iron.block(
                    at + axis * (k as f32 * 0.62) - origin,
                    Vec2::X,
                    Vec2::splat(0.04),
                    [top - 0.1, top + 0.65],
                    WHITE,
                );
            }
        }
    }

    /// A low doorway in the face of a tower or gate pillar at the level of the wall walk: a dark
    /// opening in a pale frame.
    fn doorway(&mut self, at: Vec2, out: Vec2, floor: f32, level: usize) {
        let high = 1.15 + level as f32 * 0.05;
        let local = at - self.origin;
        let stone = self.batch(at, level);
        for (half, high, out_by, tint) in [
            (0.44, high + 0.1, 0.025, [1.15, 1.12, 1.05, 1.0]),
            (0.34, high, 0.05, [0.07, 0.05, 0.04, 1.0]),
        ] {
            stone.panel(local + out * out_by, out, half, [floor, floor + high], tint);
        }
    }

    /// A pennant on a pole, streaming towards `way`.
    fn pennant(&mut self, at: Vec2, foot: f32, way: Vec2) {
        const HIGH: f32 = 2.2;
        let local = at - self.origin;
        let wood = self.batch(at, WOOD);
        wood.block(local, Vec2::X, Vec2::splat(0.04), [foot, foot + HIGH], WHITE);
        let tip = local + way * 0.9;
        let cloth = [
            vertex(local, foot + HIGH - 0.1),
            vertex(tip, foot + HIGH - 0.2),
            vertex(tip, foot + HIGH - 0.7),
            vertex(local, foot + HIGH - 0.75),
        ];
        let uv = [[0.0, 0.0], [0.4, 0.0], [0.4, 0.3], [0.0, 0.3]];
        wood.face(cloth, uv, CLOTH);
        wood.face([cloth[3], cloth[2], cloth[1], cloth[0]], [uv[3], uv[2], uv[1], uv[0]], CLOTH);
    }

    /// An iron fire basket on a post.
    fn brazier(&mut self, at: Vec2, foot: f32) {
        let local = at - self.origin;
        let iron = self.batch(at, IRON);
        iron.block(local, Vec2::X, Vec2::splat(0.05), [foot, foot + 0.7], WHITE);
        iron.block(local, Vec2::X, Vec2::splat(0.22), [foot + 0.7, foot + 0.9], WHITE);
        self.batch(at, EMBERS)
            .block(local, Vec2::X, Vec2::splat(0.16), [foot + 0.9, foot + 1.15], WHITE);
    }

    /// A timber gallery hung over the outer face of the run leaving `at` along `way`: planks from
    /// just below the wall top to a roof slab above it, with a corbel under each length. Before a
    /// gun it is no higher than the gun's muzzle, and has no roof.
    fn hoarding(&mut self, at: Vec2, way: Vec2, ports: &[f32], half: f32, walk: f32, level: usize) {
        let across = way.perp();
        let outward = across * -self.inside(at + way * 2.8, across);
        let origin = self.origin;
        let top = walk + PARAPET[level] + 0.3;
        let place = |along: f32, out: f32| at + way * along + outward * (half + out) - origin;
        for along in [1.8, 3.8] {
            let wood = self.batch(at, WOOD);
            for (from, to, open) in lengths(along - 0.9, along + 0.9, ports) {
                let (middle, long) = ((from + to) * 0.5, (to - from) * 0.5);
                let high = if open { walk + 0.4 } else { top };
                wood.block(
                    place(middle, 0.22),
                    way,
                    Vec2::new(long, 0.3),
                    [walk - 0.7, high],
                    [0.8, 0.62, 0.45, 1.0],
                );
                if !open {
                    wood.block(
                        place(middle, 0.22),
                        way,
                        Vec2::new(long + 0.1, 0.4),
                        [top, top + 0.12],
                        [0.55, 0.42, 0.3, 1.0],
                    );
                }
            }
            wood.block(
                place(along, 0.12),
                way,
                Vec2::new(0.7, 0.12),
                [walk - 1.3, walk - 0.7],
                [0.55, 0.42, 0.3, 1.0],
            );
        }
    }

    /// Ivy on both faces of the stretch `range` of a run that leaves `start` along `axis`.
    /// `depth(s, h)` is how far the face stands from the run's middle, `s` along it and `h` up it.
    pub(super) fn ivy(
        &mut self,
        start: Vec2,
        axis: Vec2,
        range: [f32; 2],
        level: usize,
        id: usize,
        depth: impl Fn(f32, f32) -> f32,
    ) {
        let width = range[1] - range[0];
        if width < 0.3 || (start - self.origin).abs().max_element() > FARTHEST {
            return;
        }
        let mut leaves = Builder::default();
        for side in [1.0, -1.0] {
            let out = axis.perp() * side;
            let place = |s: f32, h: f32| {
                let at = start + axis * (range[0] + s) + out * depth(range[0] + s, h);
                vertex(at - self.origin, self.height(at) + h)
            };
            let seed = id as f64 * 2.37 + f64::from(side) + f64::from(range[0]) * 0.11;
            grow(&mut leaves, [width, HEIGHT[level] - 0.15], out, seed, place);
        }
        self.batch(start + axis * range[0], LEAVES).append(leaves);
    }
}

impl Builder {
    /// An upright panel of this half width facing `out`.
    fn panel(&mut self, at: Vec2, out: Vec2, half: f32, range: [f32; 2], tint: [f32; 4]) {
        let side = out.perp() * half;
        let corners = [
            vertex(at - side, range[0]),
            vertex(at - side, range[1]),
            vertex(at + side, range[1]),
            vertex(at + side, range[0]),
        ];
        self.face(corners, [[0.0, 0.1], [0.0, 0.0], [0.1, 0.0], [0.1, 0.1]], tint);
    }

    /// A ready-made, smoothly shaded shape.
    fn piece(&mut self, geo: &Geo, place: Transform, tint: [f32; 3]) {
        let (positions, normals, _, indices) = geo.raw();
        let first = self.positions.len() as u32;
        self.positions
            .extend(positions.iter().map(|&at| place.transform_point(at.into()).to_array()));
        self.normals
            .extend(normals.iter().map(|&n| (place.rotation * Vec3::from(n)).to_array()));
        self.uv.extend(geo.uvs().iter().map(|uv| uv.map(|k| k * 0.5)));
        self.colors
            .extend(std::iter::repeat_n([tint[0], tint[1], tint[2], 1.0], positions.len()));
        self.indices.extend(indices.iter().map(|i| i + first));
    }

    fn append(&mut self, other: Builder) {
        let first = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.uv.extend(other.uv);
        self.colors.extend(other.colors);
        self.indices.extend(other.indices.into_iter().map(|i| i + first));
    }
}

// ---- the guns (battery.ts) -----------------------------------------------------------------------

/// A piece of a gun in its own frame: +x the way it fires, +y up, on the walk under its middle.
struct Part {
    geo: Geo,
    tint: [f32; 3],
    metal: bool,
}

const OAK: [f32; 3] = [1.0, 0.9, 0.82];
const DARK_OAK: [f32; 3] = [0.72, 0.6, 0.52];
const BRONZE: [f32; 3] = [0.7, 0.47, 0.22];
const DULL_IRON: [f32; 3] = [0.36, 0.36, 0.38];
const BLACK: [f32; 3] = [0.05; 3];
const ROPE: [f32; 3] = [0.92, 0.86, 0.72];
const PLAIN: u32 = 0xffffff;

fn timber(geo: Geo, tint: [f32; 3]) -> Part {
    Part { geo, tint, metal: false }
}

fn metal(geo: Geo, tint: [f32; 3]) -> Part {
    Part { geo, tint, metal: true }
}

fn block(size: [f32; 3], at: [f32; 3]) -> Geo {
    Geo::boxed(size.into(), PLAIN, at.into())
}

fn between(geo: Geo, a: Vec3, b: Vec3) -> Geo {
    geo.turned(Quat::from_rotation_arc(Vec3::Y, (b - a).normalize()))
        .moved((a + b) * 0.5)
}

/// A squared beam from `a` to `b`.
fn beam(a: Vec3, b: Vec3, wide: f32, deep: f32) -> Geo {
    between(Geo::boxed(Vec3::new(wide, a.distance(b), deep), PLAIN, Vec3::ZERO), a, b)
}

/// A round rod from `a` to `b`, thinning from `r` to `tip`.
fn rod(a: Vec3, b: Vec3, r: f32, tip: f32, sides: u32) -> Geo {
    between(Geo::cylinder(tip, r, a.distance(b), sides, PLAIN), a, b)
}

/// A timber disc with an iron tyre and a hub on its axle, standing across the gun.
fn truck(parts: &mut Vec<Part>, at: Vec3, r: f32) {
    let wheel = |thick: f32, r: f32, sides: u32| rod(at - Vec3::Z * thick, at + Vec3::Z * thick, r, r, sides);
    parts.push(timber(wheel(0.04, r, 16), DARK_OAK));
    parts.push(metal(wheel(0.0256, r + 0.014, 16), DULL_IRON));
    parts.push(metal(wheel(0.072, r * 0.3, 10), DULL_IRON));
}

/// A bronze cannon on a garrison carriage: two stepped cheeks on four small wheels, the barrel
/// turned with its rings and a swell at the muzzle; a pile of shot and a rammer beside it.
fn cannon() -> Vec<Part> {
    let v = Vec3::new;
    let mut parts = Vec::new();
    for s in [-1.0, 1.0] {
        parts.push(timber(block([0.62, 0.46, 0.09], [0.2, 0.37, s * 0.2]), OAK));
        parts.push(timber(block([0.7, 0.3, 0.09], [-0.45, 0.29, s * 0.2]), OAK));
        for x in [0.02, 0.36, -0.3, -0.65] {
            let y = if x > 0.0 { 0.42 } else { 0.33 };
            parts.push(metal(rod(v(x, y, s * 0.24), v(x, y, s * 0.255), 0.025, 0.025, 8), DULL_IRON));
        }
        truck(&mut parts, v(0.3, 0.15, s * 0.3), 0.15);
        truck(&mut parts, v(-0.55, 0.13, s * 0.3), 0.13);
        parts.push(metal(block([0.16, 0.04, 0.11], [-0.08, 0.62, s * 0.2]), DULL_IRON));
    }
    for (size, at, tint) in [
        ([0.12, 0.18, 0.32], [0.42, 0.3, 0.0], OAK),
        ([0.12, 0.14, 0.32], [-0.72, 0.25, 0.0], OAK),
        ([1.2, 0.06, 0.32], [-0.15, 0.19, 0.0], DARK_OAK),
        ([0.22, 0.1, 0.24], [-0.62, 0.36, 0.0], DARK_OAK),
    ] {
        parts.push(timber(block(size, at), tint));
    }
    for x in [0.3, -0.55] {
        parts.push(metal(rod(v(x, 0.15, -0.36), v(x, 0.15, 0.36), 0.035, 0.035, 8), DULL_IRON));
    }
    // cascabel, base ring, breech, reinforce ring, chase, neck, the muzzle's swell and the bore
    const BARREL: [(f32, f32); 24] = [
        (0.001, -1.0), (0.045, -0.99), (0.055, -0.95), (0.03, -0.91), (0.03, -0.87), (0.15, -0.86),
        (0.205, -0.83), (0.21, -0.78), (0.192, -0.76), (0.188, -0.32), (0.205, -0.3), (0.205, -0.25),
        (0.182, -0.23), (0.165, 0.15), (0.178, 0.17), (0.178, 0.21), (0.158, 0.23), (0.135, 0.82),
        (0.148, 0.9), (0.172, 0.97), (0.172, 1.0), (0.085, 1.0), (0.085, 0.86), (0.001, 0.86),
    ];
    const RAISED: f32 = 0.05;
    let seat = v(0.12, 0.62, 0.0);
    let barrel = Geo::lathe(&[&BARREL[..21], &BARREL[20..]], 18, PLAIN)
        .turned(Quat::from_rotation_z(RAISED - std::f32::consts::FRAC_PI_2))
        .moved(seat);
    parts.push(metal(barrel, BRONZE));
    let along = v(RAISED.cos(), RAISED.sin(), 0.0);
    let bore = seat + along * 0.87;
    parts.push(metal(rod(bore, bore + along * 0.01, 0.084, 0.084, 14), BLACK));
    parts.push(metal(rod(v(-0.08, 0.6, -0.25), v(-0.08, 0.6, 0.25), 0.055, 0.055, 12), BRONZE));
    for at in [[-0.62, 0.09, 0.52], [-0.44, 0.09, 0.52], [-0.53, 0.09, 0.68], [-0.53, 0.23, 0.57]] {
        parts.push(metal(Geo::sphere(0.09, 12, 8, PLAIN).moved(at.into()), DULL_IRON));
    }
    parts.push(timber(rod(v(-0.9, 0.03, -0.5), v(0.6, 0.03, -0.5), 0.022, 0.022, 12), OAK));
    parts.push(timber(rod(v(0.6, 0.05, -0.5), v(0.78, 0.05, -0.5), 0.065, 0.065, 12), [0.42, 0.36, 0.3]));
    parts
}

/// A great crossbow on a trestle: splayed legs and an iron pivot, a long grooved stock, a bow of
/// tapering limbs swept back from an iron-bound head, the string drawn to the nut, a windlass at
/// the tail and a bolt in the groove.
fn crossbow() -> Vec<Part> {
    const TOP: f32 = 0.66;
    let v = Vec3::new;
    let mut parts = vec![timber(block([0.13, TOP, 0.13], [0.0, TOP * 0.5, 0.0]), OAK)];
    for (x, z) in [(0.42, 0.36), (0.42, -0.36), (-0.42, 0.36), (-0.42, -0.36)] {
        parts.push(timber(beam(v(0.0, TOP - 0.12, 0.0), v(x, 0.0, z), 0.08, 0.08), OAK));
    }
    parts.push(metal(rod(v(0.0, TOP - 0.02, 0.0), v(0.0, TOP + 0.08, 0.0), 0.075, 0.075, 12), DULL_IRON));
    parts.push(timber(beam(v(-0.95, TOP + 0.1, 0.0), v(0.95, TOP + 0.2, 0.0), 0.12, 0.17), OAK));
    let groove = beam(v(-0.6, TOP + 0.175, 0.0), v(0.9, TOP + 0.255, 0.0), 0.02, 0.05);
    parts.push(timber(groove, [0.25, 0.18, 0.12]));
    parts.push(timber(block([0.26, 0.26, 0.36], [0.9, TOP + 0.2, 0.0]), DARK_OAK));
    for x in [0.81, 0.99] {
        parts.push(metal(block([0.035, 0.285, 0.385], [x, TOP + 0.2, 0.0]), DULL_IRON));
    }
    let nut = v(-0.1, TOP + 0.2, 0.0);
    for s in [-1.0, 1.0] {
        let mut last = v(0.9, TOP + 0.2, s * 0.17);
        for k in 1..=5 {
            let t = k as f32 / 5.0;
            let next = v(0.9 - 0.34 * t * t, TOP + 0.2, s * (0.17 + 1.1 * t));
            let wide = 0.11 - 0.06 * t;
            parts.push(timber(beam(last, next, wide, wide * 0.8), DARK_OAK));
            last = next;
        }
        let nock = rod(last - Vec3::Z * s * 0.05, last + Vec3::Z * s * 0.04, 0.04, 0.03, 10);
        parts.push(metal(nock, DULL_IRON));
        parts.push(timber(rod(last, nut, 0.012, 0.012, 6), ROPE));
        for turn in [0.0, std::f32::consts::FRAC_PI_2] {
            let hub = v(-0.82, TOP + 0.14, s * 0.27);
            let arm = v(turn.cos(), turn.sin(), 0.0) * 0.17;
            parts.push(timber(beam(hub - arm, hub + arm, 0.035, 0.035), OAK));
        }
    }
    parts.push(metal(block([0.1, 0.07, 0.1], [nut.x, TOP + 0.19, 0.0]), DULL_IRON));
    let windlass = rod(v(-0.82, TOP + 0.14, -0.3), v(-0.82, TOP + 0.14, 0.3), 0.04, 0.04, 10);
    parts.push(metal(windlass, DULL_IRON));
    parts.push(timber(rod(v(-0.6, TOP + 0.18, 0.0), nut, 0.01, 0.01, 6), ROPE));
    let bolt = TOP + 0.29;
    let shaft = rod(v(-0.05, bolt, 0.0), v(1.3, bolt + 0.07, 0.0), 0.022, 0.022, 8);
    parts.push(timber(shaft, [0.85, 0.72, 0.55]));
    let head = rod(v(1.3, bolt + 0.07, 0.0), v(1.48, bolt + 0.08, 0.0), 0.05, 0.002, 8);
    parts.push(metal(head, DULL_IRON));
    for third in 0..3 {
        let a = third as f32 * std::f32::consts::TAU / 3.0;
        let vane = Geo::boxed(v(0.22, 0.004, 0.075), PLAIN, Vec3::ZERO)
            .turned(Quat::from_rotation_x(a))
            .moved(v(0.06, bolt + a.sin() * 0.04, a.cos() * 0.04));
        parts.push(timber(vane, [0.9, 0.88, 0.82]));
    }
    parts
}

/// The stretch from `from` to `to` in lengths before a gun (true) and beside it.
fn lengths(from: f32, to: f32, ports: &[f32]) -> Vec<(f32, f32, bool)> {
    let mut lengths = Vec::new();
    let mut at = from;
    let mut ports = ports.to_vec();
    ports.sort_by(f32::total_cmp);
    for port in ports {
        let (first, last) = ((port - 0.75).max(at), (port + 0.75).min(to));
        if last > first {
            lengths.push((at, first, false));
            lengths.push((first, last, true));
            at = last;
        }
    }
    lengths.push((at, to, false));
    // (a sliver beside a gun goes with it)
    lengths.retain(|(from, to, _)| to - from > 0.12);
    lengths
}

// ---- ivy (ivy.ts) --------------------------------------------------------------------------------

/// One leaf about every this far, on a jittered grid.
const SPACING: f32 = 0.2;

fn hash(a: f64, b: f64) -> f32 {
    let x = (a * 127.1 + b * 311.7).sin() * 43758.5453;
    (x - x.floor()) as f32
}

/// Smooth noise along a line, 0..1.
fn noise(x: f32, seed: f64) -> f32 {
    let (i, f) = (x.floor(), x - x.floor());
    let u = f * f * (3.0 - 2.0 * f);
    hash(f64::from(i), seed) * (1.0 - u) + hash(f64::from(i) + 1.0, seed) * u
}

/// How high the ivy climbs (0..1 of the face): broad tongues and narrow shoots, and bare stone.
fn reach(s: f32, seed: f64) -> f32 {
    let r = 0.2 + 0.95 * noise(s * 0.32, seed) + 0.25 * (noise(s * 1.3, seed + 7.7) - 0.5);
    if r < 0.3 { 0.0 } else { r.min(0.97) }
}

fn grow(
    leaves: &mut Builder,
    [width, height]: [f32; 2],
    out: Vec2,
    seed: f64,
    place: impl Fn(f32, f32) -> Vec3,
) {
    for i in 0..(width / SPACING).ceil() as u32 {
        for j in 0..(height / SPACING).ceil() as u32 {
            let (a, b) = (f64::from(i), f64::from(j));
            let r = [
                hash(a + seed * 13.1, b),
                hash(b + seed * 7.3, a + 0.5),
                hash(a * 1.7 + b, seed),
            ];
            let (s, h) = ((i as f32 + r[0]) * SPACING, (j as f32 + r[1]) * SPACING);
            let top = reach(s, seed) * height;
            if s > width || h > height || h > top {
                continue;
            }
            // thinner towards the top of each tongue, with patches of stone showing through
            let edge = h / top.max(0.01);
            let thin = ((edge - 0.6) / 0.4).max(0.0);
            if r[2] < thin * thin * 0.85 || noise(s * 2.3 + h * 1.7, seed + 3.1) < 0.1 {
                continue;
            }
            leaf(leaves, place(s, h), out, r, edge);
        }
    }
}

/// A pointed diamond lying close on the face, turned at random and tipped a little away from it.
fn leaf(leaves: &mut Builder, at: Vec3, out: Vec2, r: [f32; 3], edge: f32) {
    let out = Vec3::new(out.x, 0.0, out.y);
    let along = Vec3::new(-out.z, 0.0, out.x);
    let size = 0.26 + 0.16 * r[1];
    let centre = at + out * (0.03 + 0.08 * r[2]);
    let (sin, cos) = ((r[0] - 0.5) * 2.6 + std::f32::consts::FRAC_PI_2).sin_cos();
    let long = (along * cos + Vec3::Y * sin + out * (0.25 + 0.5 * r[1]) * 0.6).normalize();
    let wide = Vec3::Y * cos - along * sin;
    let mut normal = wide.cross(long);
    if normal.dot(out) < 0.0 {
        normal = -normal;
    }
    let normal = (normal * 0.5 + out * 0.6 + Vec3::Y * 0.25).normalize();
    let half = wide * size * 0.31;
    let corners = [
        centre + long * size * 0.62,
        centre + half,
        centre - long * size * 0.38,
        centre - half,
    ];
    // deep green in the thick of it, fresher and lighter at the reaching tips
    let shade = 0.75 + 0.35 * r[0];
    let fresh = edge * edge;
    let green = [0.13 + 0.12 * fresh, 0.27 + 0.16 * fresh, 0.09 + 0.04 * fresh].map(|c| c * shade);
    let first = leaves.positions.len() as u32;
    leaves.positions.extend(corners.map(|p| p.to_array()));
    leaves.normals.extend([normal.to_array(); 4]);
    leaves.uv.extend([[0.0; 2]; 4]);
    leaves.colors.extend([[green[0], green[1], green[2], 1.0]; 4]);
    leaves
        .indices
        .extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
}

/// The colour of the browser's foliage material (buildings.ts `foliage`, 0xc4ccbc), under the colour
/// each leaf has of its own; in autumn its greens go red and gold (snow.ts `autumnTint`).
pub(super) fn leaf_colour(autumn: f32) -> Color {
    let tint = Vec3::ONE.lerp(Vec3::new(3.3, 0.72, 0.55), autumn.clamp(0.0, 1.0));
    let tint = tint * Vec3::from(Color::srgb_u8(0xc4, 0xcc, 0xbc).to_linear().to_f32_array_no_alpha());
    Color::linear_rgb(tint.x, tint.y, tint.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gallery_is_low_before_a_gun() {
        assert_eq!(lengths(0.9, 2.7, &[]), [(0.9, 2.7, false)]);
        assert_eq!(lengths(0.9, 2.7, &[4.0]), [(0.9, 2.7, false)]);
        assert_eq!(lengths(1.0, 3.0, &[3.0]), [(1.0, 2.25, false), (2.25, 3.0, true)]);
        assert_eq!(lengths(1.0, 4.0, &[2.0]), [(1.0, 1.25, false), (1.25, 2.75, true), (2.75, 4.0, false)]);
    }

    #[test]
    fn guns_point_along_x_and_stand_on_the_walk() {
        for parts in [cannon(), crossbow()] {
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            for part in &parts {
                let (a, b) = part.geo.bounds();
                low = low.min(a);
                high = high.max(b);
            }
            assert!(low.y > -0.05, "below the walk: {low}");
            assert!(high.x > 1.0 && high.x > high.y, "the muzzle leads: {high}");
            assert!((low.z + high.z).abs() < 0.4, "it stands in the middle: {low} {high}");
        }
    }

    #[test]
    fn a_panel_is_seen_from_the_side_it_faces() {
        for out in [Vec2::X, Vec2::NEG_Y, Vec2::new(0.6, 0.8)] {
            let mut wall = Builder::default();
            wall.panel(Vec2::ZERO, out, 0.4, [0.0, 1.0], WHITE);
            let normal = Vec3::from(wall.normals[0]);
            assert!(normal.dot(vertex(out, 0.0)) > 0.99, "{out} {normal}");
        }
    }

    #[test]
    fn ivy_climbs_in_tongues_and_leaves_stone_bare() {
        let mut leaves = Builder::default();
        grow(&mut leaves, [20.0, 3.65], Vec2::X, 4.2, |s, h| Vec3::new(0.0, h, s));
        let count = leaves.positions.len() / 4;
        let everywhere = (20.0 / SPACING * 3.65 / SPACING) as usize;
        assert!(count > everywhere / 8 && count < everywhere * 4 / 5, "{count} of {everywhere}");
        assert!(leaves.normals.iter().all(|n| n[0] > 0.2), "every leaf looks out from the wall");
    }
}
