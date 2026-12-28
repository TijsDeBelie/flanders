//! What the camp of an army is made of: tents of weathered canvas, the commander's pavilion, awnings with stores under
//! them, wagons, racks, screens, torches and fires. field_art.rs puts it up.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    atmosphere::smooth,
    building_textures::{Kind, mipmapped_at},
    camp_layout::Store,
    figure::Geo,
    joinery::{FRAME, Joinery, SAWN},
};

/// Bark, wood that was just cut, and wood that a fire has been at.
const BARK: [f32; 3] = [0.46, 0.35, 0.26];
const CUT: [f32; 3] = [1.0, 0.86, 0.64];
const CHARRED: [f32; 3] = [0.13, 0.10, 0.08];
/// Canvas in the weather, a little different for each tent, and the mud on its hem.
pub(crate) const CANVASES: [u32; 3] = [0xd2cab7, 0xc0b293, 0xdcd6c8];
const MUD: u32 = 0x6a5238;
const SACKING: u32 = 0xa88c5e;
const IRON: u32 = 0x4b4c50;
const ROPE: u32 = 0x8c7a58;
/// How far the canvas texture reaches: two strips of cloth.
const CANVAS_REACH: f32 = 1.8;

/// Half the width of a soldiers' tent, how far it reaches before and behind its place, and how high it is.
pub(crate) const TENT_HALF: f32 = 1.3;
pub(crate) const TENT_FRONT: f32 = 1.2;
pub(crate) const TENT_BACK: f32 = 1.55;
pub(crate) const TENT_HIGH: f32 = 2.1;
/// Where the pennant hangs on a tent and on the commander's pavilion.
pub(crate) const PENNANT_AT: Vec3 = Vec3::new(0.0, 2.72, TENT_FRONT);
pub(crate) const PAVILION_PENNANT_AT: Vec3 = Vec3::new(0.0, 4.25, 0.0);
/// The flame of a torch, above its foot.
pub(crate) const TORCH_FLAME: Vec3 = Vec3::new(0.0, 2.08, 0.0);

/// A piece of the camp. All that is of one material becomes one mesh.
#[derive(Default)]
pub(crate) struct Piece {
    /// Undyed cloth.
    pub canvas: Geo,
    /// Cloth in the colour of who owns the camp.
    pub dyed: Geo,
    pub wood: Joinery,
    /// Rope, iron, stone, straw: in the colours of the corners.
    pub plain: Geo,
    /// The dark inside of a tent, where a light burns at night.
    pub inside: Geo,
}

fn mixed(hex: u32) -> Vec3 {
    let c = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

/// A number from 0 to 1 that goes with these.
fn chance(a: u32, b: u32) -> f32 {
    let n = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77).rotate_left(13);
    let n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    ((n ^ (n >> 12)) & 0xffff) as f32 / 65535.0
}

/// Blotches about a metre across, from 0 to 1.
fn blotch(p: Vec3) -> f32 {
    0.5 + 0.25 * (p.x * 2.3 + p.z * 1.7 + 0.8 * (p.y * 2.1).sin()).sin() + 0.25 * (p.y * 3.1 - p.x * 1.3 + p.z * 2.9).cos()
}

/// Canvas that has stood outside: muddy at the hem, bleached here and stained there.
fn weathered(hex: u32, p: Vec3) -> Vec3 {
    let mud = (1.0 - p.y / 0.55).clamp(0.0, 1.0).powf(1.4) * (0.5 + 0.5 * blotch(p * 2.7));
    mixed(hex).lerp(mixed(MUD), mud * 0.72) * (0.84 + 0.24 * blotch(p))
}

impl Piece {
    pub(crate) fn mesh_parts(self) -> [Option<Mesh>; 5] {
        let cloth = |geo: Geo| (!geo.raw().0.is_empty()).then(|| geo.quick_mesh());
        let wood = (!self.wood.is_empty()).then(|| self.wood.mesh());
        [cloth(self.canvas), cloth(self.dyed), wood, cloth(self.plain), cloth(self.inside)]
    }

    /// A cloth: `point` says where it is, from 0 to 1 across its strips and along them, `size` how large it is in metres.
    /// Its outside is on the side of `out`.
    fn sheet(
        into: &mut Geo,
        at: Transform,
        (steps, size): ([u32; 2], Vec2),
        out: Vec3,
        point: impl Fn(f32, f32) -> Vec3,
        colour: impl Fn(Vec3) -> Vec3,
    ) {
        const E: f32 = 0.004;
        let normal = |u: f32, v: f32| {
            let across = point((u + E).min(1.0), v) - point((u - E).max(0.0), v);
            let along = point(u, (v + E).min(1.0)) - point(u, (v - E).max(0.0));
            across.cross(along).normalize_or(out)
        };
        let facing = normal(0.5, 0.5).dot(out) >= 0.0;
        let own = into.raw().0.len() as f32 * 0.137;
        let (mut positions, mut normals, mut uvs, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for j in 0..=steps[1] {
            for i in 0..=steps[0] {
                let (u, v) = (i as f32 / steps[0] as f32, j as f32 / steps[1] as f32);
                let p = point(u, v);
                let n = if facing { normal(u, v) } else { -normal(u, v) };
                positions.push(at.transform_point(p).to_array());
                normals.push((at.rotation * n).to_array());
                uvs.push([u * size.x / CANVAS_REACH, v * size.y / CANVAS_REACH + own.fract()]);
                colours.push(colour(p).extend(1.0).to_array());
            }
        }
        let row = steps[0] + 1;
        for j in 0..steps[1] {
            for i in 0..steps[0] {
                let a = j * row + i;
                let (b, c, d) = (a + 1, a + row + 1, a + row);
                indices.extend(if facing { [a, b, c, a, c, d] } else { [a, c, b, a, d, c] });
            }
        }
        *into = std::mem::take(into).with(Geo::from_parts(positions, normals, uvs, colours, indices));
    }

    /// A round pole between two points.
    pub(crate) fn pole(&mut self, at: Transform, [from, to]: [Vec3; 2], [foot, tip]: [f32; 2], tint: [f32; 3]) {
        let way = to - from;
        let place = Transform::from_translation(from.midpoint(to)).with_rotation(Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y)));
        let sides = if foot > 0.06 { 8 } else { 5 };
        self.wood.round(&Geo::cylinder(tip, foot, way.length(), sides, 0xffffff), at * place, tint);
    }

    fn board(&mut self, at: Transform, middle: Vec3, size: Vec3, tint: [f32; 3]) {
        self.wood.board(at * Transform::from_translation(middle), size, tint);
    }

    pub(crate) fn add_plain(&mut self, at: Transform, geo: Geo) {
        self.plain = std::mem::take(&mut self.plain).with(geo.turned(at.rotation).moved(at.translation));
    }

    /// Adds all of another piece here.
    pub(crate) fn join(&mut self, other: Self, at: Transform) {
        let turn = |geo: Geo| geo.turned(at.rotation).moved(at.translation);
        self.canvas = std::mem::take(&mut self.canvas).with(turn(other.canvas));
        self.dyed = std::mem::take(&mut self.dyed).with(turn(other.dyed));
        self.plain = std::mem::take(&mut self.plain).with(turn(other.plain));
        self.inside = std::mem::take(&mut self.inside).with(turn(other.inside));
        self.wood.join(other.wood, at);
    }

    /// A tight rope to a peg in the ground.
    fn rope(&mut self, at: Transform, from: Vec3, peg: Vec3) {
        self.add_plain(at, Geo::taper(peg, from, 0.013, 0.013, ROPE));
        let lean = (peg - from).with_y(0.0).normalize_or(Vec3::X) * 0.05;
        self.pole(at, [peg - Vec3::Y * 0.12 - lean, peg + Vec3::Y * 0.1 + lean], [0.022, 0.028], SAWN);
    }

    /// A soldiers' tent: canvas over a ridge pole, pegged down, its front drawn open.
    pub(crate) fn tent(&mut self, at: Transform, hex: u32) {
        let (half, high, front, back) = (TENT_HALF, TENT_HIGH, TENT_FRONT, -TENT_BACK);
        // The cloth hangs a little between the ridge and the pegs, and its hem is drawn out at each peg.
        let roof = |z: f32, down: f32| {
            let hang = 0.11 * (PI * down).sin() * (0.45 + 0.55 * (PI * z).sin());
            let between = 0.5 - 0.5 * (z * TAU * 4.0).cos();
            let top = high - 0.08 * (PI * z).sin();
            let x = half * down - 0.8 * hang - 0.08 * between * smooth(0.55, 1.0, down);
            Vec3::new(x, (top * (1.0 - down) - 0.6 * hang + 0.05 * between * smooth(0.9, 1.0, down)).max(0.0), front + (back - front) * z)
        };
        let slant = half.hypot(high);
        for side in [-1.0, 1.0] {
            let aside = Vec3::new(side, 1.0, 1.0);
            Self::sheet(&mut self.canvas, at, ([8, 5], Vec2::new(front - back, slant)), Vec3::new(side, 0.6, 0.0), |z, down| roof(z, down) * aside, |p| weathered(hex, p));
            // The two halves of the front, drawn aside.
            let flap = |across: f32, down: f32| {
                let edge = roof(0.0, down);
                let open = 0.46 * smooth(0.10, 0.95, down);
                let fold = (0.03 + 0.05 * (across * 9.0).sin()) * down;
                Vec3::new((edge.x + (open - edge.x) * across) * side, edge.y, front + fold + 0.10 * across * down)
            };
            Self::sheet(&mut self.canvas, at, ([5, 6], Vec2::new(0.9, slant)), Vec3::Z, flap, |p| weathered(hex, p) * 0.94);
            let end = |across: f32, down: f32| {
                let edge = roof(1.0, down);
                Vec3::new(edge.x * across * side, edge.y, back - 0.10 * (PI * down).sin() * (1.0 - across))
            };
            Self::sheet(&mut self.canvas, at, ([3, 5], Vec2::new(1.3, high)), Vec3::NEG_Z, end, |p| weathered(hex, p) * 0.96);
            // The poles at both ends cross above the ridge.
            for z in [front + 0.015, back - 0.015] {
                self.pole(at, [Vec3::new(side * (half + 0.05), 0.0, z), Vec3::new(-side * 0.13, high + 0.2, z)], [0.04, 0.03], FRAME);
            }
            for z in [0.25, 0.75] {
                let hold = roof(z, 0.55) * aside + Vec3::Y * 0.02;
                self.rope(at, hold, Vec3::new(side * (half + 0.62), 0.03, hold.z));
            }
        }
        self.pole(at, [Vec3::new(0.0, high - 0.03, front + 0.2), Vec3::new(0.0, high - 0.03, back - 0.2)], [0.04, 0.04], FRAME);
        self.pole(at, [Vec3::new(0.0, high, front), Vec3::new(0.0, high + 0.8, front)], [0.022, 0.016], FRAME);
        let deep = front - 0.55;
        let floor = |x: f32, z: f32| Vec3::new(x, 0.03, z);
        let (a, b) = (half * 0.9, half * 0.72);
        let inside = Geo::triangles(
            &[
                [floor(-a, deep), floor(a, deep), Vec3::new(0.0, high * 0.92, deep)],
                [floor(-b, front), floor(b, front), floor(a, deep)],
                [floor(-b, front), floor(a, deep), floor(-a, deep)],
            ],
            0xffffff,
        );
        self.inside = std::mem::take(&mut self.inside).with(inside.turned(at.rotation).moved(at.translation));
    }

    /// The commander's pavilion: round, with a pointed roof of which every other strip is dyed, and a hem of tongues.
    pub(crate) fn pavilion(&mut self, at: Transform) {
        const STRIPS: usize = 16;
        const EAVES: f32 = 1.85;
        const TOP: f32 = 3.7;
        let hex = CANVASES[2];
        let round = |angle: f32, far: f32, y: f32| Vec3::new(angle.sin() * far, y, angle.cos() * far);
        let turn = TAU / STRIPS as f32;
        for k in 0..STRIPS {
            // (the first strip has its middle over the door)
            let angle = |across: f32| (k as f32 - 0.5 + across) * turn;
            let out = round(angle(0.5), 1.0, 0.0);
            let dyed = k % 2 == 0;
            let roof = |across: f32, up: f32| {
                let far = 2.25 * (1.0 - up).powf(1.22) + 0.05;
                round(angle(across), far * (1.0 - 0.035 * (PI * across).sin()), EAVES + (TOP - EAVES) * up)
            };
            let tongue = |across: f32, down: f32| {
                round(angle(across), 2.30 + 0.05 * down, EAVES + 0.01 - down * (0.16 + 0.14 * (PI * across).sin()))
            };
            let (over, under) = if dyed { (&mut self.dyed, &mut self.canvas) } else { (&mut self.canvas, &mut self.dyed) };
            let tone = |dyed: bool| move |p: Vec3| if dyed { Vec3::splat(0.72 + 0.28 * blotch(p)) } else { weathered(hex, p) };
            Self::sheet(over, at, ([3, 7], Vec2::new(0.9, 2.9)), out + Vec3::Y * 0.6, roof, tone(dyed));
            Self::sheet(under, at, ([4, 1], Vec2::new(0.9, 0.3)), out, tongue, tone(!dyed));
            if k > 0 {
                let wall = |across: f32, up: f32| {
                    let wave = 0.035 * (across * TAU).cos() + 0.02 * (across * 3.0 * TAU).sin() * (1.0 - up);
                    round(angle(across), 2.12 - 0.08 * up + wave, (EAVES + 0.02) * up)
                };
                Self::sheet(&mut self.canvas, at, ([5, 4], Vec2::new(0.9, EAVES)), out, wall, |p| weathered(hex, p));
            }
            if k % 2 == 1 {
                self.rope(at, round(angle(0.0), 2.28, EAVES), round(angle(0.0), 3.15, 0.03));
            }
        }
        for side in [-1.0, 1.0] {
            // the curtain of the door, held aside
            let edge = turn * 0.5;
            let curtain = |across: f32, down: f32| {
                let drawn = 1.0 - 0.72 * (PI * down * 0.62).sin();
                let angle = side * edge * (1.0 - across * drawn);
                round(angle, 2.16 + 0.05 * (across * 11.0).sin() * down, (EAVES + 0.02) * (1.0 - down))
            };
            Self::sheet(&mut self.dyed, at, ([6, 6], Vec2::new(0.6, EAVES)), Vec3::Z, curtain, |p| Vec3::splat(0.66 + 0.24 * blotch(p * 2.0)));
        }
        self.pole(at, [Vec3::ZERO, Vec3::Y * (TOP + 0.95)], [0.055, 0.03], FRAME);
        let deep = 1.45;
        let corner = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let inside = Geo::triangles(
            &[
                [corner(-0.9, 0.03, deep), corner(0.9, 0.03, deep), corner(0.9, EAVES, deep)],
                [corner(-0.9, 0.03, deep), corner(0.9, EAVES, deep), corner(-0.9, EAVES, deep)],
                [corner(-0.6, 0.03, 2.1), corner(0.6, 0.03, 2.1), corner(0.9, 0.03, deep)],
                [corner(-0.6, 0.03, 2.1), corner(0.9, 0.03, deep), corner(-0.9, 0.03, deep)],
            ],
            0xffffff,
        );
        self.inside = std::mem::take(&mut self.inside).with(inside.turned(at.rotation).moved(at.translation));
    }

    /// A cloth on four poles, to keep the stores dry.
    fn awning(&mut self, at: Transform) {
        let (wide, deep) = (1.55, 1.25);
        let cloth = |across: f32, along: f32| {
            let (x, z) = ((across * 2.0 - 1.0) * wide, (1.0 - along * 2.0) * deep);
            let sag = (PI * across).sin() * (PI * along).sin();
            let edge = 0.07 * (PI * across).sin() + 0.05 * (PI * along).sin();
            // (in front it hangs over the edge)
            Vec3::new(x, 2.12 - 0.42 * along - 0.16 * sag - edge, z)
        };
        Self::sheet(&mut self.canvas, at, ([8, 6], Vec2::new(wide * 2.0, deep * 2.0)), Vec3::Y, cloth, |p| weathered(CANVASES[1], p));
        let hem = |across: f32, down: f32| {
            let top = cloth(across, 0.0);
            top + Vec3::new(0.0, -down * (0.17 + 0.05 * (across * 5.0 * TAU).cos()), 0.03 * down + 0.02 * (across * 23.0).sin() * down)
        };
        Self::sheet(&mut self.dyed, at, ([20, 1], Vec2::new(wide * 2.0, 0.2)), Vec3::Z, hem, |p| Vec3::splat(0.7 + 0.25 * blotch(p * 2.0)));
        for x in [-1.0, 1.0] {
            for (z, high) in [(1.0, 2.2), (-1.0, 1.78)] {
                let foot = Vec3::new(x * (wide - 0.03), 0.0, z * (deep - 0.03));
                self.pole(at, [foot, foot + Vec3::Y * high], [0.045, 0.035], FRAME);
                self.rope(at, foot + Vec3::Y * (high - 0.1), foot + Vec3::new(x * 0.5, 0.03, z * 0.55));
            }
        }
    }

    fn barrel(&mut self, at: Transform) {
        let staves = [(0.29, 0.0), (0.335, 0.2), (0.355, 0.43), (0.335, 0.66), (0.29, 0.86)];
        let tint = SAWN.map(|c| c * 0.82);
        self.wood.round(&Geo::lathe(&[&staves, &[(0.29, 0.86), (0.265, 0.86)], &[(0.265, 0.86), (0.265, 0.82)], &[(0.265, 0.82), (0.0, 0.82)]], 14, 0xffffff), at, tint);
        for (y, r) in [(0.07, 0.309), (0.25, 0.345), (0.61, 0.345), (0.79, 0.309)] {
            self.add_plain(at, Geo::lathe(&[&[(r - 0.004, y - 0.025), (r + 0.004, y), (r - 0.004, y + 0.025)]], 14, IRON));
        }
    }

    /// Sacks of grain on a heap.
    fn sacks(&mut self, at: Transform) {
        for (k, (x, y, z, turn)) in [(-0.36, 0.17, 0.05, 0.2), (0.33, 0.17, 0.0, -0.3), (0.0, 0.17, -0.42, 1.5), (-0.02, 0.45, -0.1, 0.5)].into_iter().enumerate() {
            let lying = at * Transform::from_xyz(x, y, z).with_rotation(Quat::from_rotation_y(turn));
            let tone = 0.85 + 0.25 * chance(k as u32, 7);
            let sack = Geo::sphere(1.0, 10, 7, 0xffffff)
                .scaled(Vec3::new(0.27, 0.19, 0.40))
                .shaded(|p| tone * (0.8 + 0.2 * (p.y * 5.0).clamp(-1.0, 1.0)))
                .with(Geo::cone(0.07, 0.16, 6, 0xffffff).turned(Quat::from_rotation_x(-FRAC_PI_2 * 0.8)).moved(Vec3::new(0.0, 0.05, -0.42)))
                .tinted(SACKING)
                .textured(1.0 / CANVAS_REACH);
            self.canvas = std::mem::take(&mut self.canvas).with(sack.turned(lying.rotation).moved(lying.translation));
        }
    }

    fn crate_box(&mut self, at: Transform) {
        const SIZE: f32 = 0.74;
        for (axis, count) in [(0, 2), (2, 2)] {
            for side in [-0.5, 0.5] {
                for k in 0..4 {
                    let y = 0.095 + k as f32 * 0.178;
                    let (middle, size) = if axis == 0 { (Vec3::new(side * SIZE, y, 0.0), Vec3::new(0.03, 0.165, SIZE)) } else { (Vec3::new(0.0, y, side * SIZE), Vec3::new(SIZE, 0.165, 0.03)) };
                    self.board(at, middle, size, SAWN);
                }
                for post in 0..count {
                    let along = (post as f32 - 0.5) * (SIZE - 0.08);
                    let (middle, size) = if axis == 0 { (Vec3::new(side * (SIZE + 0.05), 0.36, along), Vec3::new(0.03, 0.70, 0.09)) } else { (Vec3::new(along, 0.36, side * (SIZE + 0.05)), Vec3::new(0.09, 0.70, 0.03)) };
                    self.board(at, middle, size, FRAME);
                }
            }
        }
        for k in 0..4 {
            self.board(at, Vec3::new((k as f32 - 1.5) * 0.187, 0.73, 0.0), Vec3::new(0.175, 0.03, SIZE + 0.04), SAWN);
        }
    }

    /// Hay on a heap, with a little beside it that fell off.
    fn hay(&mut self, at: Transform) {
        // Blades hang down all round it, some longer than others.
        let heap = |size: f32, middle: Vec3, seed: f32| {
            let outline: &[(f32, f32)] = &[(0.80, 0.0), (0.86, 0.16), (0.80, 0.36), (0.66, 0.60), (0.44, 0.82), (0.20, 0.96), (0.0, 1.0)];
            Geo::lathe(&[outline], 44, 0xa98f55).scaled(Vec3::splat(size)).shaded(move |p| {
                let around = p.x.atan2(p.z);
                let blades = (around * 13.0 + seed + p.y * 2.0).sin() * 0.5 + (around * 7.0 - seed + p.y * 5.0).sin() * 0.5;
                0.62 + 0.26 * (p.y / size).clamp(0.0, 1.0) + 0.30 * blades
            }).moved(middle)
        };
        let mut hay = heap(1.0, Vec3::ZERO, 0.0).with(heap(0.42, Vec3::new(0.82, 0.0, 0.42), 2.0));
        for k in 0..26 {
            let around = Vec2::from_angle(k as f32 * 2.4);
            let far = 0.86 + 0.5 * chance(k, 5);
            let foot = Vec3::new(around.x * far, 0.03, around.y * far);
            let tip = foot + Vec3::new(chance(k, 1) - 0.5, 0.16 * chance(k, 2), chance(k, 3) - 0.5) * 0.6;
            hay = hay.with(Geo::taper(foot, tip, 0.012, 0.006, 0xc4aa66));
        }
        self.add_plain(at, hay);
    }

    /// A log with its bark on, between two points; its ends are pale.
    fn log(&mut self, at: Transform, from: Vec3, to: Vec3, thick: f32) {
        self.pole(at, [from, to], [thick, thick * 0.92], BARK);
        let way = (to - from).normalize_or(Vec3::X);
        for (end, out) in [(from, -way), (to, way)] {
            self.pole(at, [end, end + out * 0.012], [thick * 0.86, thick * 0.84], CUT);
        }
    }

    fn log_pile(&mut self, at: Transform) {
        const THICK: f32 = 0.15;
        for (row, count) in [(0, 4), (1, 3), (2, 2)] {
            for k in 0..count {
                let z = (k as f32 - (count - 1) as f32 * 0.5) * THICK * 2.03;
                let slip = (chance(row, k) - 0.5) * 0.22;
                let y = THICK * (1.0 + row as f32 * 1.75);
                self.log(at, Vec3::new(-1.15 + slip, y, z), Vec3::new(1.15 + slip, y, z), THICK * (0.9 + 0.12 * chance(k, row + 9)));
            }
        }
        for x in [-0.75, 0.75] {
            for z in [-1.0, 1.0] {
                self.pole(at, [Vec3::new(x, 0.0, z * 0.66), Vec3::new(x, 0.75, z * 0.7)], [0.04, 0.035], FRAME);
            }
        }
        // the block to chop on, with the axe in it
        self.log(at, Vec3::new(1.75, 0.0, 0.1), Vec3::new(1.75, 0.42, 0.1), 0.22);
        self.pole(at, [Vec3::new(1.72, 0.44, 0.12), Vec3::new(1.42, 0.98, 0.3)], [0.02, 0.018], SAWN);
        self.add_plain(at, Geo::boxed(Vec3::new(0.20, 0.13, 0.03), 0x9aa0a8, Vec3::new(1.74, 0.45, 0.11)));
    }

    /// Spears on a rack, with shields leaning against it.
    fn spear_rack(&mut self, at: Transform) {
        for x in [-0.95, 0.95] {
            self.pole(at, [Vec3::new(x, 0.0, -0.05), Vec3::new(x, 1.22, -0.05)], [0.05, 0.045], FRAME);
            self.pole(at, [Vec3::new(x, 0.0, -0.55), Vec3::new(x, 1.0, -0.07)], [0.04, 0.035], FRAME);
        }
        self.board(at, Vec3::new(0.0, 1.08, -0.05), Vec3::new(2.05, 0.08, 0.07), FRAME);
        for i in 0..7 {
            let x = (i as f32 - 3.0) * 0.26;
            let lean = (chance(i, 3) - 0.5) * 0.12;
            let (foot, tip) = (Vec3::new(x, 0.0, 0.34), Vec3::new(x + lean, 2.25, -0.16));
            self.pole(at, [foot, tip], [0.018, 0.016], SAWN);
            self.add_plain(at, Geo::taper(tip, tip + (tip - foot).normalize() * 0.24, 0.032, 0.002, 0xa4aab2));
        }
        for (k, x) in [-0.55, 0.12, 0.72].into_iter().enumerate() {
            let leaning = at * Transform::from_xyz(x, 0.36, 0.48).with_rotation(Quat::from_rotation_x(FRAC_PI_2 - 0.36));
            let face = Geo::dome(0.75, 16, 3, 0.52, 0xffffff).moved(Vec3::Y * -0.62).shaded(|p| 0.72 + 0.2 * blotch(p * 4.0 + Vec3::splat(k as f32)));
            self.dyed = std::mem::take(&mut self.dyed).with(face.textured(0.6).turned(leaning.rotation).moved(leaning.translation));
            let rim = Geo::lathe(&[&[(0.36, 0.0), (0.385, 0.012), (0.375, 0.04), (0.355, 0.045)]], 16, IRON).with(Geo::dome(0.085, 8, 3, FRAC_PI_2, 0x8b9098).moved(Vec3::Y * 0.12));
            self.add_plain(leaning, rim);
        }
    }

    /// A wheel with its axle along z.
    fn wheel(&mut self, at: Transform, radius: f32) {
        let flat = at * Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2));
        let (inner, half) = (radius - 0.085, 0.04);
        let rim = Geo::lathe(&[&[(inner, -half), (radius, -half)], &[(radius, -half), (radius, half)], &[(radius, half), (inner, half)], &[(inner, half), (inner, -half)]], 18, 0xffffff);
        self.wood.round(&rim, flat, FRAME);
        self.wood.round(&Geo::cylinder(0.085, 0.085, 0.24, 10, 0xffffff), flat, FRAME);
        for k in 0..8 {
            let way = Vec2::from_angle(k as f32 * TAU / 8.0).extend(0.0);
            self.wood.beam(at.transform_point(way * 0.06), at.transform_point(way * (inner + 0.01)), 0.045, SAWN);
        }
        self.add_plain(flat, Geo::lathe(&[&[(radius + 0.008, -half * 0.9), (radius + 0.008, half * 0.9)]], 18, IRON));
    }

    /// A supply wagon with canvas over hoops; its length runs along x.
    fn wagon(&mut self, at: Transform) {
        for z in [-0.62, 0.62] {
            self.board(at, Vec3::new(0.0, 0.74, z * 0.8), Vec3::new(3.3, 0.12, 0.10), FRAME);
            for k in 0..3 {
                let up = k as f32 * 0.17;
                self.board(at, Vec3::new(0.0, 0.93 + up, z + z.signum() * up * 0.18), Vec3::new(3.1, 0.16, 0.035), SAWN);
            }
            for x in [-1.3, -0.45, 0.45, 1.3] {
                self.board(at, Vec3::new(x, 1.08, z * 1.09), Vec3::new(0.07, 0.56, 0.05), FRAME);
            }
        }
        for k in 0..6 {
            self.board(at, Vec3::new((k as f32 - 2.5) * 0.52, 0.82, 0.0), Vec3::new(0.5, 0.04, 1.26), SAWN);
        }
        for x in [-1.55, 1.55] {
            for k in 0..2 {
                self.board(at, Vec3::new(x, 0.93 + k as f32 * 0.17, 0.0), Vec3::new(0.035, 0.16, 1.26), SAWN);
            }
        }
        for (x, radius) in [(-0.98, 0.56), (1.02, 0.46)] {
            self.pole(at, [Vec3::new(x, radius, -0.95), Vec3::new(x, radius, 0.95)], [0.05, 0.05], FRAME);
            for z in [-0.88, 0.88] {
                self.wheel(at * Transform::from_xyz(x, radius, z), radius);
            }
        }
        // the pole that the horses are put to
        self.pole(at, [Vec3::new(1.2, 0.55, 0.0), Vec3::new(3.5, 0.12, 0.0)], [0.055, 0.04], FRAME);
        const HOOPS: f32 = 4.0;
        let tilt = |along: f32, over: f32| {
            let angle = (over - 0.5) * PI * 1.12;
            // between two hoops the cloth falls in
            let between = 0.5 - 0.5 * (along * HOOPS * TAU).cos();
            let tight = 1.0 - 0.045 * between;
            let flare = 0.10 * (2.0 * along - 1.0).powi(6);
            Vec3::new((along - 0.5) * 3.25, 1.36 + angle.cos() * (0.92 + flare) * tight, angle.sin() * (0.76 + flare) * tight)
        };
        Self::sheet(&mut self.canvas, at, ([16, 10], Vec2::new(3.25, 2.7)), Vec3::Y, tilt, |p| weathered(CANVASES[0], p));
        for side in [-1.0, 1.0] {
            // the ends are drawn together round a hole
            let end = |around: f32, inward: f32| {
                let rim = tilt(if side > 0.0 { 1.0 } else { 0.0 }, around);
                let hole = Vec3::new(side * 1.5, 1.55, 0.0) + (rim - Vec3::new(rim.x, 1.45, 0.0)) * 0.42;
                rim.lerp(hole, inward) + Vec3::X * side * 0.03 * (around * 40.0).sin() * inward
            };
            Self::sheet(&mut self.canvas, at, ([14, 2], Vec2::new(2.4, 0.6)), Vec3::X * side, end, |p| weathered(CANVASES[0], p) * 0.9);
            let deep = side * 1.36;
            let corner = |y: f32, z: f32| Vec3::new(deep, y, z);
            let dark = Geo::triangles(&[[corner(1.1, -0.6), corner(1.1, 0.6), corner(2.1, 0.45)], [corner(1.1, -0.6), corner(2.1, 0.45), corner(2.1, -0.45)]], 0x2a221a);
            self.add_plain(at, dark);
        }
    }

    /// A handcart with sacks on it; its shafts rest on the ground towards +x.
    fn cart(&mut self, at: Transform) {
        let tipped = at * Transform::from_xyz(0.0, 0.62, 0.0).with_rotation(Quat::from_rotation_z(-0.17));
        for k in 0..5 {
            self.board(tipped, Vec3::new((k as f32 - 2.0) * 0.33, 0.0, 0.0), Vec3::new(0.32, 0.035, 0.95), SAWN);
        }
        for z in [-0.48, 0.48] {
            self.board(tipped, Vec3::new(0.45, -0.05, z), Vec3::new(2.7, 0.07, 0.06), FRAME);
            self.board(tipped, Vec3::new(0.0, 0.15, z), Vec3::new(1.65, 0.15, 0.03), SAWN);
            self.board(tipped, Vec3::new(0.0, 0.33, z), Vec3::new(1.65, 0.13, 0.03), SAWN);
            for x in [-0.75, 0.0, 0.75] {
                self.board(tipped, Vec3::new(x, 0.19, z * 1.06), Vec3::new(0.05, 0.42, 0.035), FRAME);
            }
            self.wheel(at * Transform::from_xyz(-0.05, 0.52, z * 1.32), 0.52);
        }
        self.board(tipped, Vec3::new(-0.82, 0.22, 0.0), Vec3::new(0.03, 0.32, 0.95), SAWN);
        self.sacks(tipped * Transform::from_xyz(-0.1, 0.03, 0.08).with_scale(Vec3::ONE));
    }

    /// A slanted screen of planks to shoot from behind.
    fn screen(&mut self, at: Transform) {
        let leaning = at * Transform::from_rotation(Quat::from_rotation_x(-0.33));
        for k in 0..7 {
            let high = 1.72 + 0.16 * chance(k, 5);
            self.board(leaning, Vec3::new((k as f32 - 3.0) * 0.25, high * 0.5, 0.0), Vec3::new(0.24, high, 0.055), SAWN.map(|c| c * 0.86));
        }
        for y in [0.4, 1.35] {
            self.board(leaning, Vec3::new(0.0, y, -0.06), Vec3::new(1.76, 0.12, 0.06), FRAME);
        }
        for x in [-0.6, 0.6] {
            self.pole(at, [Vec3::new(x, 1.45, -0.55), Vec3::new(x * 1.05, 0.0, -1.35)], [0.045, 0.05], FRAME);
        }
        for (x, y) in [(-0.62, 0.42), (0.62, 0.42), (-0.62, 1.37), (0.62, 1.37)] {
            self.add_plain(leaning, Geo::dome(0.035, 6, 2, FRAC_PI_2, IRON).turned(Quat::from_rotation_x(FRAC_PI_2)).moved(Vec3::new(x, y, 0.028)));
        }
    }

    /// A lookout on four legs, with a ladder and a roof of canvas.
    fn tower(&mut self, at: Transform) {
        let foot = |x: f32, z: f32, y: f32| Vec3::new(x * (1.08 - y * 0.07), y, z * (1.08 - y * 0.07));
        for x in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                self.pole(at, [foot(x, z, 0.0), foot(x, z, 5.0)], [0.11, 0.07], BARK);
            }
        }
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        for side in 0..4 {
            let ((ax, az), (bx, bz)) = (corners[side], corners[(side + 1) % 4]);
            self.wood.beam(at.transform_point(foot(ax, az, 0.35)), at.transform_point(foot(bx, bz, 2.7)), 0.075, FRAME);
            self.wood.beam(at.transform_point(foot(ax, az, 2.95)), at.transform_point(foot(bx, bz, 2.95)), 0.13, FRAME);
            // (the ladder comes up at the back)
            if side != 0 {
                for y in [3.45, 3.85] {
                    self.wood.beam(at.transform_point(foot(ax, az, y)), at.transform_point(foot(bx, bz, y)), 0.07, SAWN);
                }
            }
        }
        for k in 0..8 {
            self.board(at, Vec3::new((k as f32 - 3.5) * 0.235, 3.06, 0.0), Vec3::new(0.225, 0.05, 1.95), SAWN);
        }
        for x in [-0.22, 0.22] {
            self.pole(at, [Vec3::new(x, 0.0, -1.75), Vec3::new(x, 3.6, -0.92)], [0.035, 0.03], FRAME);
        }
        for k in 0..9 {
            let up = 0.3 + k as f32 * 0.34;
            let z = -1.75 + 0.83 * up / 3.6;
            self.board(at, Vec3::new(0.0, up, z), Vec3::new(0.48, 0.04, 0.05), SAWN);
        }
        for side in 0..4 {
            let turned = Quat::from_rotation_y(side as f32 * FRAC_PI_2);
            let roof = |across: f32, up: f32| {
                let far = 1.08 * (1.0 - up);
                let hang = 0.09 * (PI * across).sin() * (1.0 - up);
                turned * Vec3::new((across * 2.0 - 1.0) * far, 4.78 + 0.95 * up - hang - 0.08 * (PI * up).sin(), far)
            };
            Self::sheet(&mut self.canvas, at, ([6, 4], Vec2::new(2.2, 1.4)), turned * Vec3::new(0.0, 1.0, 0.6), roof, |p| weathered(CANVASES[1], p));
        }
    }

    fn torch(&mut self, at: Transform) {
        self.pole(at, [Vec3::ZERO, Vec3::Y * 1.9], [0.042, 0.034], FRAME);
        for k in 0..6 {
            let out = Vec2::from_angle(k as f32 * TAU / 6.0);
            let (low, high) = (out * 0.045, out * 0.12);
            self.add_plain(at, Geo::taper(Vec3::new(low.x, 1.84, low.y), Vec3::new(high.x, 2.14, high.y), 0.011, 0.009, 0x35322f));
        }
        for (y, r) in [(1.9, 0.062), (2.10, 0.112)] {
            self.add_plain(at, Geo::lathe(&[&[(r, y - 0.014), (r + 0.006, y), (r, y + 0.014)]], 10, 0x35322f));
        }
    }

    /// One of the stores round a camp, standing at `at`.
    pub(crate) fn store(&mut self, at: Transform, kind: Store) {
        match kind {
            Store::Barrel => self.barrel(at),
            Store::Crate => self.crate_box(at),
            Store::Hay => self.hay(at),
            Store::Bench => self.log(at, Vec3::new(-0.72, 0.17, 0.0), Vec3::new(0.72, 0.17, 0.0), 0.17),
            Store::SpearRack => self.spear_rack(at),
            Store::Wagon => self.wagon(at),
            Store::Tower => self.tower(at),
            Store::Sacks => self.sacks(at),
            Store::Awning => self.awning(at),
            Store::Cart => self.cart(at),
            Store::Logs => self.log_pile(at),
            Store::Screen => self.screen(at),
            Store::Torch => self.torch(at),
        }
    }

    /// The gate of the fence: its beam runs along z.
    pub(crate) fn gate(&mut self) {
        let at = Transform::IDENTITY;
        for z in [-2.7, 2.7] {
            self.log(at, Vec3::new(0.0, 0.0, z), Vec3::new(0.0, 3.35, z), 0.17);
            self.wood.beam(Vec3::new(0.0, 2.2, z), Vec3::new(0.0, 3.1, z - z.signum() * 0.95), 0.12, FRAME);
            for y in [2.95, 3.25] {
                self.add_plain(at, Geo::lathe(&[&[(0.185, y - 0.05), (0.195, y), (0.185, y + 0.05)]], 10, ROPE).moved(Vec3::Z * z));
            }
            self.torch(Transform::from_xyz(0.0, 1.55, z));
        }
        self.log(at, Vec3::new(0.0, 3.1, -3.15), Vec3::new(0.0, 3.1, 3.15), 0.13);
    }

    pub(crate) fn trough(&mut self) {
        let at = Transform::IDENTITY;
        for z in [-0.36, 0.36] {
            self.board(at, Vec3::new(0.0, 0.36, z), Vec3::new(4.2, 0.42, 0.06), SAWN);
        }
        for x in [-2.05, 2.05] {
            self.board(at, Vec3::new(x, 0.36, 0.0), Vec3::new(0.06, 0.42, 0.68), SAWN);
        }
        self.board(at, Vec3::new(0.0, 0.18, 0.0), Vec3::new(4.1, 0.06, 0.68), SAWN);
        for x in [-1.6, 0.0, 1.6] {
            self.board(at, Vec3::new(x, 0.09, 0.0), Vec3::new(0.14, 0.18, 0.92), FRAME);
            for z in [-0.42, 0.42] {
                self.board(at, Vec3::new(x, 0.32, z), Vec3::new(0.12, 0.50, 0.07), FRAME);
            }
        }
    }

    /// A sharpened log of the fence.
    pub(crate) fn stake(&mut self) {
        let at = Transform::IDENTITY;
        self.pole(at, [Vec3::ZERO, Vec3::Y * 1.45], [0.115, 0.10], BARK);
        self.pole(at, [Vec3::Y * 1.45, Vec3::Y * 1.92], [0.10, 0.008], CUT);
    }

    /// What a fire burns on: a ring of stones, logs, and at some a pot over it.
    pub(crate) fn hearth(&mut self, pot: bool) {
        let at = Transform::IDENTITY;
        for k in 0..10 {
            let out = Vec2::from_angle((k as f32 + 0.35 * chance(k, 1)) * TAU / 10.0) * (0.56 + 0.05 * chance(k, 2));
            let size = 0.115 + 0.05 * chance(k, 3);
            let stone = Geo::ellipsoid(Vec3::new(size * 1.15, size * 0.8, size), 0x77716a, Vec3::ZERO, 0.3, 0)
                .faceted()
                .turned(Quat::from_rotation_y(chance(k, 4) * TAU))
                .moved(Vec3::new(out.x, size * 0.55, out.y))
                // (sooty on the side of the fire)
                .shaded(|p| 0.35 + 0.65 * smooth(0.42, 0.62, p.xz().length()));
            self.add_plain(at, stone);
        }
        for k in 0..5 {
            let out = Vec2::from_angle((k as f32 + 0.3) * TAU / 5.0);
            self.pole(at, [Vec3::new(out.x * 0.46, 0.06, out.y * 0.46), Vec3::new(-out.x * 0.04, 0.34, -out.y * 0.04)], [0.055, 0.045], CHARRED);
        }
        if pot {
            for k in 0..3 {
                let out = Vec2::from_angle((k as f32 + 0.15) * TAU / 3.0) * 0.86;
                self.pole(at, [Vec3::new(out.x, 0.0, out.y), Vec3::new(-out.x * 0.08, 1.75, -out.y * 0.08)], [0.032, 0.024], FRAME);
            }
            let dark = 0x2b2a2b;
            let kettle = Geo::lathe(&[&[(0.0, 0.70), (0.13, 0.72), (0.215, 0.82), (0.225, 0.94), (0.19, 1.03), (0.215, 1.07)], &[(0.19, 1.05), (0.0, 1.0)]], 14, dark)
                .with(Geo::cylinder(0.008, 0.008, 0.62, 4, dark).moved(Vec3::Y * 1.36));
            self.add_plain(at, kettle);
        }
    }
}

/// The flame of a fire or torch: tongues that are clear at their edges, and the glow they rise from.
pub(crate) fn flame() -> Mesh {
    let (mut positions, mut colours, mut indices): (Vec<[f32; 3]>, Vec<[f32; 4]>, Vec<u32>) = (Vec::new(), Vec::new(), Vec::new());
    const ROWS: [(f32, f32, [f32; 4]); 6] = [
        (0.0, 0.55, [1.0, 0.30, 0.04, 0.15]),
        (0.14, 1.0, [1.0, 0.46, 0.08, 0.80]),
        (0.34, 0.90, [1.0, 0.66, 0.20, 0.95]),
        (0.58, 0.56, [1.0, 0.50, 0.09, 0.80]),
        (0.82, 0.22, [1.0, 0.28, 0.03, 0.42]),
        (1.0, 0.02, [0.9, 0.16, 0.01, 0.0]),
    ];
    for blade in 0..7_u32 {
        let own = |salt| chance(blade, salt);
        let turn = Vec2::from_angle(blade as f32 * PI / 7.0 + own(1) * 0.3);
        let foot = Vec2::from_angle(blade as f32 * TAU * 0.38) * (0.15 * own(2));
        let (high, wide) = (0.62 + 0.38 * own(3), 0.13 + 0.07 * own(4));
        let lean = (Vec2::new(own(5), own(6)) - 0.5) * 0.24;
        let first = positions.len() as u32;
        for (up, broad, colour) in ROWS {
            let bend = foot * (1.0 - up * 0.6) + lean * up * up + turn.perp() * 0.05 * (up * 6.0 + blade as f32).sin() * up;
            for side in [-1.0_f32, 0.0, 1.0] {
                let at = bend + turn * side * wide * broad;
                positions.push([at.x, 0.05 + up * high, at.y]);
                colours.push([colour[0], colour[1], colour[2], if side == 0.0 { colour[3] } else { 0.0 }]);
            }
        }
        for row in 0..ROWS.len() as u32 - 1 {
            for half in 0..2 {
                let a = first + row * 3 + half;
                indices.extend([a, a + 1, a + 4, a, a + 4, a + 3]);
            }
        }
    }
    // the embers under it
    let middle = positions.len() as u32;
    positions.push([0.0, 0.09, 0.0]);
    colours.push([1.0, 0.36, 0.06, 0.95]);
    for k in 0..12 {
        let out = Vec2::from_angle(k as f32 * TAU / 12.0) * 0.42;
        positions.push([out.x, 0.05, out.y]);
        colours.push([0.8, 0.12, 0.01, 0.0]);
        indices.extend([middle, middle + 1 + (k + 1) % 12, middle + 1 + k]);
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices))
}

/// Coarse canvas, its colours and its relief: two strips of cloth of 90 centimetres with the seams between them.
pub(crate) fn canvas() -> [Image; 2] {
    const SIZE: usize = 512;
    // blotches that go on at the far edge
    let noise = |x: f32, y: f32, across: u32, along: u32, salt: u32| {
        let (x, y) = (x * across as f32, y * along as f32);
        let (i, j) = (x.floor() as u32, y.floor() as u32);
        let ease = |k: f32| k * k * (3.0 - 2.0 * k);
        let (fx, fy) = (ease(x.fract()), ease(y.fract()));
        let at = |i: u32, j: u32| chance((i % across) + (j % along) * 1009, salt);
        let (low, high) = (at(i, j).lerp(at(i + 1, j), fx), at(i, j + 1).lerp(at(i + 1, j + 1), fx));
        low.lerp(high, fy)
    };
    let (mut tone, mut height) = (vec![0.0_f32; SIZE * SIZE], vec![0.0_f32; SIZE * SIZE]);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (u, v) = (x as f32 / SIZE as f32, y as f32 / SIZE as f32);
            // threads that are thicker here and thinner there, both ways
            let warp = noise(u, v, SIZE as u32, 9, 1) - 0.5;
            let weft = noise(u, v, 9, SIZE as u32, 2) - 0.5;
            let stain = noise(u, v, 3, 4, 3) * 0.6 + noise(u, v, 9, 11, 4) * 0.4 - 0.5;
            let crease = noise(u, v, 5, 3, 5) * 0.7 + noise(u, v, 13, 8, 6) * 0.3;
            let away = (x as f32 + 0.5) % 256.0;
            let away = away.min(256.0 - away);
            let seam = 1.0 - smooth(6.0, 9.0, away);
            let edge = 1.0 - smooth(0.0, 2.5, (away - 8.0).abs());
            let stitch = if (away - 4.5).abs() < 1.0 && y % 11 < 6 { 1.0 } else { 0.0 };
            let at = y * SIZE + x;
            tone[at] = (0.86 + 0.15 * warp + 0.15 * weft + 0.20 * stain) * (1.0 + 0.05 * seam) * (1.0 - 0.30 * edge) * (1.0 - 0.34 * stitch);
            height[at] = 0.55 * (warp + weft) + 9.0 * crease + 1.7 * seam - 0.8 * stitch;
        }
    }
    let coloured = tone.iter().flat_map(|tone| {
        let grey = (Color::linear_rgb(*tone, *tone, *tone).to_srgba().red.clamp(0.0, 1.0) * 255.0).round() as u8;
        [grey, grey, grey, 255]
    });
    let relief = (0..SIZE * SIZE).flat_map(|at| {
        let (x, y) = (at % SIZE, at / SIZE);
        let of = |x: usize, y: usize| height[(y % SIZE) * SIZE + x % SIZE];
        let slope = Vec2::new(of(x + SIZE - 1, y) - of(x + 1, y), of(x, y + 1) - of(x, y + SIZE - 1)) * 0.5;
        let normal = slope.extend(1.0).normalize() * 0.5 + 0.5;
        [(normal.x * 255.0) as u8, (normal.y * 255.0) as u8, (normal.z * 255.0) as u8, 255]
    });
    let image = |data: Vec<u8>, format, kind| {
        let size = Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 };
        let mut image = Image::new(size, TextureDimension::D2, data, format, RenderAssetUsages::RENDER_WORLD);
        mipmapped_at(&mut image, kind, SIZE as u32);
        let mut sampler = ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        };
        sampler.set_anisotropic_filter(8);
        image.sampler = ImageSampler::Descriptor(sampler);
        image
    };
    [
        image(coloured.collect(), TextureFormat::Rgba8UnormSrgb, Kind::Colour),
        image(relief.collect(), TextureFormat::Rgba8Unorm, Kind::Normal),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(mesh: &Mesh) -> (Vec3, Vec3) {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(at)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
            panic!("no corners");
        };
        at.iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), p| (low.min((*p).into()), high.max((*p).into())))
    }

    fn whole(piece: Piece) -> (Vec3, Vec3) {
        piece.mesh_parts().iter().flatten().map(bounds).fold((Vec3::MAX, Vec3::MIN), |(low, high), (a, b)| (low.min(a), high.max(b)))
    }

    #[test]
    fn stores_stand_on_the_ground() {
        for kind in Store::ALL {
            let mut piece = Piece::default();
            piece.store(Transform::IDENTITY, kind);
            let (low, high) = whole(piece);
            assert!((-0.25..0.12).contains(&low.y), "{kind:?} stands at {}", low.y);
            assert!(high.y > 0.25, "{kind:?} is {} high", high.y);
        }
    }

    #[test]
    fn a_tent_is_as_large_as_the_layout_thinks() {
        let mut piece = Piece::default();
        piece.tent(Transform::IDENTITY, CANVASES[0]);
        let canvas = piece.canvas.quick_mesh();
        let (low, high) = bounds(&canvas);
        assert!(high.x <= TENT_HALF + 0.02 && low.x >= -TENT_HALF - 0.02, "{low} to {high}");
        assert!(high.z <= TENT_FRONT + 0.25 && low.z >= -TENT_BACK - 0.12, "{low} to {high}");
        assert!((high.y - TENT_HIGH).abs() < 0.05 && low.y >= 0.0, "{low} to {high}");
    }

    #[test]
    fn cloth_is_lit_on_its_outside() {
        let mut piece = Piece::default();
        piece.pavilion(Transform::IDENTITY);
        let (positions, normals, _, indices) = piece.canvas.raw();
        let mut outward = 0;
        for face in indices.chunks_exact(3) {
            let at = |k: usize| Vec3::from(positions[face[k] as usize]);
            let across = (at(1) - at(0)).cross(at(2) - at(0));
            let normal = Vec3::from(normals[face[0] as usize]);
            assert!(across.length() < 1e-6 || across.dot(normal) > 0.0, "a face turned the other way than its light at {}", at(0));
            outward += i32::from(normal.dot(at(0).with_y(0.0)) > 0.0);
        }
        assert!(outward as usize * 10 > indices.len() / 3 * 9);
    }

    #[test]
    fn the_canvas_goes_on_at_its_edges() {
        let [colours, relief] = canvas();
        assert!(colours.texture_descriptor.mip_level_count > 6 && relief.texture_descriptor.mip_level_count > 6);
        let data = colours.data.as_ref().unwrap();
        let level = |x: usize, y: usize| i32::from(data[(y * 512 + x) * 4]);
        let jump: i32 = (0..512).map(|x| (level(x, 0) - level(x, 511)).abs()).sum();
        let inside: i32 = (0..512).map(|x| (level(x, 200) - level(x, 201)).abs()).sum();
        assert!(jump < inside * 2 + 512, "{jump} at the edge, {inside} inside");
    }
}
