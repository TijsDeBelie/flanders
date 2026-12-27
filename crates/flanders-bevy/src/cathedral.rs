//! The cathedral of the Holy Isle and the bastion that carries it (docs/RELIGION.md): the one building of its kind, made here in place of the town hall of the holy city.
//!
//! Its own axes: x to the doors (east, towards the player's land), y up from the platform, z to the south. All of it is a few shapes, one for each material, in a detailed form for
//! who stands near and a lighter one for the rest. Stone, slate and copper are those of the other buildings, so the photo textures come along (pbr_textures.rs).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    atmosphere::SceneMotion,
    building_surfaces,
    building_textures::{Kind, mipmapped_at},
    pbr_textures::PhotoSets,
    scene::WorldScene,
    session::Session,
};

/// Nearer than this the detailed form is drawn, and past the second nothing at all: the haze hides it.
const NEAR: f32 = 330.0;
const SIGHT: f32 = 1700.0;
/// How far a metre of wall goes over the picture of the stone.
const REPEAT: f32 = 0.42;

/// What a part is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Of {
    /// Dressed limestone: the walls.
    Stone,
    /// Rough blocks: the bastion.
    Rough,
    Slate,
    Copper,
    Wood,
    Gold,
    Glass,
    Rose,
}
const PARTS: usize = 8;

const PALE: [f32; 3] = [1.0, 0.985, 0.95];
const TRIM: [f32; 3] = [1.12, 1.1, 1.05];
const AGED: [f32; 3] = [0.80, 0.78, 0.74];
/// The limestone of the cathedral is paler than that of the houses, and the blocks of its bastion a little: it is to be seen from the other side of the sea.
const WHITER: f32 = 2.5;
const PALER: f32 = 1.7;
const PLAIN: [f32; 3] = [1.0; 3];

#[derive(Default)]
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Shape {
    fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_indices(Indices::U32(self.indices));
        crate::mesh_memory::add_tangents(&mut mesh);
        mesh
    }
}

struct Build {
    parts: [Shape; PARTS],
    fine: bool,
}

/// The line of a pointed arch, from its left foot over the point to its right foot.
fn arch(half: f32, spring: f32, steps: usize) -> Vec<Vec2> {
    let mut line = vec![Vec2::new(-half, 0.0)];
    for k in 0..=steps {
        let a = PI - PI / 3.0 * k as f32 / steps as f32;
        line.push(Vec2::new(half + 2.0 * half * a.cos(), spring + 2.0 * half * a.sin()));
    }
    let right: Vec<Vec2> = line.iter().rev().skip(1).map(|p| Vec2::new(-p.x, p.y)).collect();
    line.extend(right);
    line
}

/// A place on a wall: x to the right along it, y up, z out of it.
fn on_wall(at: Vec3, out: Vec3) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, out.normalize()))
}

impl Build {
    fn new(fine: bool) -> Self {
        Self { parts: std::array::from_fn(|_| Shape::default()), fine }
    }

    /// A flat face through these corners, seen from the side of `out`.
    fn face(&mut self, of: Of, corners: &[Vec3], out: Vec3, tint: [f32; 3]) {
        let mut corners = corners.to_vec();
        let mut normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or(Vec3::Y);
        if normal.dot(out) < 0.0 {
            corners.reverse();
            normal = -normal;
        }
        let across = Vec3::Y.cross(normal).normalize_or(Vec3::X);
        let up = normal.cross(across);
        let uvs: Vec<[f32; 2]> = corners.iter().map(|p| [p.dot(across) * REPEAT, -p.dot(up) * REPEAT]).collect();
        self.painted(of, &corners, normal, &uvs, tint);
    }

    fn painted(&mut self, of: Of, corners: &[Vec3], normal: Vec3, uvs: &[[f32; 2]], tint: [f32; 3]) {
        let shape = &mut self.parts[of as usize];
        let first = shape.positions.len() as u32;
        for (p, uv) in corners.iter().zip(uvs) {
            // (stone of five centuries: no two courses have quite the same shade, and it is darker towards its foot)
            let own = 0.955 + 0.055 * (p.x * 0.31 + p.y * 0.17).sin() * (p.z * 0.27 - p.y * 0.09).cos();
            let foot = match of {
                Of::Stone => WHITER * (0.86 + 0.14 * (p.y / 9.0).clamp(0.0, 1.0)),
                Of::Rough => PALER,
                _ => 1.0,
            };
            shape.positions.push(p.to_array());
            shape.normals.push(normal.to_array());
            shape.uvs.push(*uv);
            shape.colours.push([tint[0] * own * foot, tint[1] * own * foot, tint[2] * own * foot, 1.0]);
        }
        for k in 1..corners.len() as u32 - 1 {
            shape.indices.extend([first, first + k, first + k + 1]);
        }
    }

    /// A block; its underside is left out.
    fn block(&mut self, of: Of, at: Transform, low: Vec3, high: Vec3, tint: [f32; 3]) {
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        let (l, h) = (low, high);
        let turn = at.rotation;
        self.face(of, &[p(h.x, l.y, l.z), p(h.x, h.y, l.z), p(h.x, h.y, h.z), p(h.x, l.y, h.z)], turn * Vec3::X, tint);
        self.face(of, &[p(l.x, l.y, l.z), p(l.x, h.y, l.z), p(l.x, h.y, h.z), p(l.x, l.y, h.z)], turn * Vec3::NEG_X, tint);
        self.face(of, &[p(l.x, l.y, h.z), p(l.x, h.y, h.z), p(h.x, h.y, h.z), p(h.x, l.y, h.z)], turn * Vec3::Z, tint);
        self.face(of, &[p(l.x, l.y, l.z), p(l.x, h.y, l.z), p(h.x, h.y, l.z), p(h.x, l.y, l.z)], turn * Vec3::NEG_Z, tint);
        self.face(of, &[p(l.x, h.y, l.z), p(l.x, h.y, h.z), p(h.x, h.y, h.z), p(h.x, h.y, l.z)], turn * Vec3::Y, tint);
    }

    /// A roof with two slopes along x, from eaves to ridge, with the stone gables under its ends (`gables`: at the low end, at the high end).
    fn roof(&mut self, at: Transform, (x0, x1): (f32, f32), half: f32, (eaves, ridge): (f32, f32), gables: [bool; 2]) {
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        let over = 0.6;
        let drop = over * (ridge - eaves) / half;
        for side in [-1.0, 1.0] {
            let out = at.rotation * Vec3::new(0.0, half, side * (ridge - eaves));
            self.face(Of::Slate, &[p(x0, eaves - drop, side * (half + over)), p(x1, eaves - drop, side * (half + over)), p(x1, ridge, 0.0), p(x0, ridge, 0.0)], out, PLAIN);
            if self.fine {
                // the edge of the slates, and the cornice under it
                let low = eaves - drop;
                self.face(Of::Slate, &[p(x0, low - 0.25, side * (half + over)), p(x1, low - 0.25, side * (half + over)), p(x1, low, side * (half + over)), p(x0, low, side * (half + over))], at.rotation * Vec3::Z * side, AGED);
            }
        }
        for (end, x, wanted) in [(-1.0, x0, gables[0]), (1.0, x1, gables[1])] {
            if wanted {
                self.face(Of::Stone, &[p(x, eaves, -half), p(x, eaves, half), p(x, ridge + 0.4, 0.0)], at.rotation * Vec3::X * end, PALE);
            }
        }
        // the ridge
        self.block(Of::Copper, at, Vec3::new(x0, ridge - 0.15, -0.22), Vec3::new(x1, ridge + 0.35, 0.22), PLAIN);
    }

    /// A round or many-sided wall: from this width at the foot to that at the top.
    fn drum(&mut self, of: Of, at: Vec3, (r0, r1): (f32, f32), (y0, y1): (f32, f32), (sides, from, to): (usize, f32, f32), tint: [f32; 3]) {
        for k in 0..sides {
            let angle = |k: usize| from + (to - from) * k as f32 / sides as f32;
            let (a, b) = (angle(k), angle(k + 1));
            let p = |a: f32, r: f32, y: f32| at + Vec3::new(a.cos() * r, y, a.sin() * r);
            let middle = (a + b) * 0.5;
            let normal = Vec3::new(middle.cos() * (y1 - y0), r0 - r1, middle.sin() * (y1 - y0)).normalize_or(Vec3::Y);
            let (mut corners, mut uvs) = (Vec::new(), Vec::new());
            let slant = (y1 - y0).hypot(r0 - r1);
            for (a, r, y, v) in [(a, r0, y0, 0.0), (b, r0, y0, 0.0), (b, r1, y1, slant), (a, r1, y1, slant)] {
                corners.push(p(a, r, y));
                uvs.push([-a * r0.max(r1) * REPEAT, -(y0 + v) * REPEAT]);
            }
            if (corners[1] - corners[0]).cross(corners[2] - corners[0]).dot(normal) < 0.0 {
                corners.reverse();
                uvs.reverse();
            }
            self.painted(of, &corners, normal, &uvs, tint);
        }
    }

    fn cone(&mut self, of: Of, at: Vec3, radius: f32, height: f32, sides: usize, tint: [f32; 3]) {
        self.drum(of, at, (radius, 0.02), (0.0, height), (sides, PI / sides as f32, TAU + PI / sides as f32), tint);
    }

    /// The cross on top of things.
    fn cross(&mut self, at: Vec3, size: f32) {
        let place = Transform::from_translation(at);
        let t = 0.055 * size;
        self.block(Of::Gold, place, Vec3::new(-t, 0.0, -t), Vec3::new(t, size, t), PLAIN);
        self.block(Of::Gold, place, Vec3::new(-t, size * 0.6, -size * 0.27), Vec3::new(t, size * 0.7, size * 0.27), PLAIN);
    }

    /// A small tower with a point, as they stand on every buttress.
    fn pinnacle(&mut self, at: Vec3, half: f32, shaft: f32, point: f32) {
        self.block(Of::Stone, Transform::from_translation(at), Vec3::new(-half, 0.0, -half), Vec3::new(half, shaft, half), TRIM);
        self.drum(Of::Stone, at + Vec3::Y * shaft, (half * 1.75, 0.03), (0.0, point), (4, PI / 4.0, TAU + PI / 4.0), TRIM);
        if self.fine {
            self.block(Of::Stone, Transform::from_translation(at + Vec3::Y * (shaft + point - 0.25)), Vec3::splat(-0.14), Vec3::splat(0.2), TRIM);
            for k in 0..4 {
                // (leaves of stone up its edges)
                let a = PI / 4.0 + k as f32 * FRAC_PI_2;
                for j in 1..4 {
                    let t = j as f32 / 4.0;
                    let r = half * 1.75 * (1.0 - t) + 0.05;
                    let p = at + Vec3::new(a.cos() * r, shaft + point * t, a.sin() * r);
                    self.block(Of::Stone, Transform::from_translation(p), Vec3::splat(-0.1), Vec3::splat(0.12), TRIM);
                }
            }
        }
    }

    /// A band along the line of an arch, standing out of the wall from `back` to `front`.
    fn band(&mut self, of: Of, at: Transform, (half, spring): (f32, f32), wide: f32, (back, front): (f32, f32), tint: [f32; 3]) {
        let steps = if self.fine { 5 } else { 2 };
        let (inner, outer) = (arch(half, spring, steps), arch(half + wide, spring, steps));
        let p = |v: Vec2, z: f32| at.transform_point(v.extend(z));
        for k in 0..inner.len() - 1 {
            let (a, b, c, d) = (inner[k], inner[k + 1], outer[k + 1], outer[k]);
            let away = ((c + d) * 0.5 - (a + b) * 0.5).extend(0.0);
            self.face(of, &[p(a, front), p(b, front), p(c, front), p(d, front)], at.rotation * Vec3::Z, tint);
            self.face(of, &[p(d, back), p(c, back), p(c, front), p(d, front)], at.rotation * away, tint);
            self.face(of, &[p(a, back), p(b, back), p(b, front), p(a, front)], at.rotation * -away, [tint[0] * 0.72, tint[1] * 0.72, tint[2] * 0.74]);
        }
    }

    /// What fills an arch: glass, a door.
    fn pane(&mut self, of: Of, at: Transform, (half, spring): (f32, f32), z: f32) {
        let line = arch(half, spring, if self.fine { 5 } else { 2 });
        let corners: Vec<Vec3> = line.iter().rev().map(|v| at.transform_point(v.extend(z))).collect();
        let uvs: Vec<[f32; 2]> = line.iter().rev().map(|v| if of == Of::Glass { [(v.x + half) / (2.0 * half), -v.y / (4.0 * half)] } else { [v.y * REPEAT, v.x * REPEAT] }).collect();
        // (the line goes over the arch from left to right: seen from outside that is with the clock, so it is taken the other way round)
        self.painted(of, &corners, at.rotation * Vec3::Z, &uvs, PLAIN);
    }

    /// A pointed window with its frame, its bars and the tracery in its head. `at` is the middle of its sill.
    fn window(&mut self, at: Transform, half: f32, spring: f32) {
        self.pane(Of::Glass, at, (half, spring), 0.05);
        self.band(Of::Stone, at, (half, spring), 0.32, (0.0, 0.42), TRIM);
        if !self.fine {
            return;
        }
        let bar = |build: &mut Self, x0: f32, x1: f32, y0: f32, y1: f32| build.block(Of::Stone, at, Vec3::new(x0, y0, 0.04), Vec3::new(x1, y1, 0.2), TRIM);
        self.block(Of::Stone, at, Vec3::new(-half - 0.4, -0.3, 0.0), Vec3::new(half + 0.4, 0.0, 0.55), TRIM);
        let lights = if half > 1.1 { 3 } else { 2 };
        let wide = 2.0 * half / lights as f32;
        for k in 1..lights {
            let x = -half + wide * k as f32;
            bar(self, x - 0.07, x + 0.07, 0.0, spring);
        }
        for k in 0..lights {
            let middle = at * Transform::from_xyz(-half + wide * (k as f32 + 0.5), spring - wide * 0.55, 0.0);
            self.band(Of::Stone, middle, (wide * 0.5 - 0.07, 0.0), 0.1, (0.04, 0.2), TRIM);
        }
        self.ring(Of::Stone, at * Transform::from_xyz(0.0, spring + half * 0.78, 0.0), (half * 0.42, half * 0.42 + 0.13), (0.04, 0.2), 12, TRIM);
    }

    /// A flat ring, standing out of a wall.
    fn ring(&mut self, of: Of, at: Transform, (inner, outer): (f32, f32), (back, front): (f32, f32), sides: usize, tint: [f32; 3]) {
        for k in 0..sides {
            let v = |k: usize, r: f32, z: f32| {
                let a = k as f32 * TAU / sides as f32;
                at.transform_point(Vec3::new(a.cos() * r, a.sin() * r, z))
            };
            let a = (k as f32 + 0.5) * TAU / sides as f32;
            let away = at.rotation * Vec3::new(a.cos(), a.sin(), 0.0);
            self.face(of, &[v(k, inner, front), v(k + 1, inner, front), v(k + 1, outer, front), v(k, outer, front)], at.rotation * Vec3::Z, tint);
            self.face(of, &[v(k, outer, back), v(k + 1, outer, back), v(k + 1, outer, front), v(k, outer, front)], away, tint);
            self.face(of, &[v(k, inner, back), v(k + 1, inner, back), v(k + 1, inner, front), v(k, inner, front)], -away, [tint[0] * 0.7, tint[1] * 0.7, tint[2] * 0.7]);
        }
    }

    /// A rose window.
    fn rose(&mut self, at: Transform, radius: f32) {
        let sides = if self.fine { 32 } else { 12 };
        for k in 0..sides {
            let v = |k: usize| {
                let a = k as f32 * TAU / sides as f32;
                Vec2::new(a.cos(), a.sin())
            };
            let (a, b) = (v(k), v(k + 1));
            let corners = [Vec2::ZERO, a, b].map(|p| at.transform_point((p * radius).extend(0.06)));
            self.painted(Of::Rose, &corners, at.rotation * Vec3::Z, &[Vec2::ZERO, a, b].map(|p| [0.5 + p.x * 0.5, 0.5 - p.y * 0.5]), PLAIN);
        }
        self.ring(Of::Stone, at, (radius, radius + 0.55), (0.0, 0.6), sides, TRIM);
        if self.fine {
            self.ring(Of::Stone, at, (radius * 0.24, radius * 0.24 + 0.16), (0.05, 0.28), 16, TRIM);
            for k in 0..12 {
                let spoke = at * Transform::from_rotation(Quat::from_rotation_z(k as f32 * TAU / 12.0));
                self.block(Of::Stone, spoke, Vec3::new(radius * 0.26, -0.07, 0.05), Vec3::new(radius, 0.07, 0.26), TRIM);
                let petal = spoke * Transform::from_xyz(radius * 0.8, 0.0, 0.0) * Transform::from_rotation(Quat::from_rotation_z(PI / 12.0));
                self.ring(Of::Stone, petal, (radius * 0.13, radius * 0.13 + 0.1), (0.05, 0.24), 8, TRIM);
            }
        }
    }

    /// Battlements along x from `x0` to `x1`, on a wall top at `y`, `thick` deep on both sides of z = 0.
    fn battlements(&mut self, of: Of, at: Transform, (x0, x1): (f32, f32), y: f32, thick: f32, tint: [f32; 3]) {
        let n = (((x1 - x0) / 1.7).round() as usize).max(1);
        let step = (x1 - x0) / n as f32;
        self.block(of, at, Vec3::new(x0, y, -thick), Vec3::new(x1, y + 0.7, thick), tint);
        for k in 0..n {
            let x = x0 + step * k as f32;
            self.block(of, at, Vec3::new(x + step * 0.2, y + 0.7, -thick), Vec3::new(x + step * 0.8, y + 1.7, thick), tint);
        }
    }

    /// Battlements round a square top.
    fn crown(&mut self, middle: Vec3, half: f32, y: f32) {
        for k in 0..4 {
            let side = Transform::from_translation(middle) * Transform::from_rotation(Quat::from_rotation_y(k as f32 * FRAC_PI_2)) * Transform::from_xyz(0.0, 0.0, half);
            if self.fine {
                // (the floor of the walk stands out on brackets)
                for j in 0..7 {
                    let x = -half + half * (j as f32 + 0.5) / 3.5;
                    self.block(Of::Stone, side, Vec3::new(x - 0.18, y - 0.9, -0.2), Vec3::new(x + 0.18, y, 0.3), AGED);
                }
            }
            self.battlements(Of::Stone, side, (-half - 0.35, half + 0.35), y, 0.35, TRIM);
        }
    }

    /// Doors in a deep, stepped arch. `at` is the middle of the threshold.
    fn portal(&mut self, at: Transform, half: f32, spring: f32) {
        self.pane(Of::Wood, at, (half, spring), 0.06);
        for k in 0..4 {
            let k = k as f32;
            self.band(Of::Stone, at, (half + k * 0.38, spring), 0.4, (0.0, 0.4 + k * 0.42), if k as i32 % 2 == 0 { TRIM } else { PALE });
        }
        if self.fine {
            // the lintel, the post between the doors, the hinges
            self.block(Of::Stone, at, Vec3::new(-half, spring - 0.25, 0.06), Vec3::new(half, spring + 0.15, 0.3), TRIM);
            self.block(Of::Stone, at, Vec3::new(-0.16, 0.0, 0.06), Vec3::new(0.16, spring, 0.36), TRIM);
            self.block(Of::Gold, at, Vec3::new(-half * 0.45, spring + 0.35, 0.06), Vec3::new(half * 0.45, spring + half * 0.95, 0.2), PLAIN);
            for y in [0.22, 0.55, 0.85] {
                for side in [-1.0f32, 1.0] {
                    let (a, b) = (side * half * 0.95, side * half * 0.25);
                    self.block(Of::Rough, at, Vec3::new(a.min(b), spring * y, 0.06), Vec3::new(a.max(b), spring * y + 0.12, 0.13), [0.12, 0.12, 0.13]);
                }
            }
        }
    }

    /// An arch that leans from a pier against the wall of the nave: in the plane of z and y, `from` low and out, `to` high and in.
    fn flyer(&mut self, at: Transform, from: Vec2, to: Vec2) {
        let steps = if self.fine { 7 } else { 3 };
        let thick = 0.42;
        let top = |t: f32| from.lerp(to, t) + Vec2::Y * 0.75;
        // (its underside is a quarter of a circle, more or less)
        let under = |t: f32| {
            let a = t * FRAC_PI_2;
            let along = 1.0 - a.cos();
            // (where the curve would come through the top it runs along under it)
            Vec2::new(from.x + (to.x - from.x) * along, (from.y - 2.6 + (to.y - from.y + 2.2) * a.sin()).min(top(along).y - 0.55))
        };
        let p = |v: Vec2, x: f32| at.transform_point(Vec3::new(x, v.y, v.x));
        for k in 0..steps {
            let (s, t) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
            let (a, b) = (Vec2::new(under(s).x, top((under(s).x - from.x) / (to.x - from.x)).y), Vec2::new(under(t).x, top((under(t).x - from.x) / (to.x - from.x)).y));
            let (c, d) = (under(t), under(s));
            for side in [-1.0, 1.0] {
                self.face(Of::Stone, &[p(a, side * thick), p(b, side * thick), p(c, side * thick), p(d, side * thick)], at.rotation * Vec3::X * side, PALE);
            }
            self.face(Of::Stone, &[p(a, -thick), p(b, -thick), p(b, thick), p(a, thick)], at.rotation * Vec3::Y, TRIM);
            self.face(Of::Stone, &[p(c, -thick), p(d, -thick), p(d, thick), p(c, thick)], at.rotation * Vec3::NEG_Y, AGED);
        }
    }

    /// A buttress against the outer wall, with its pinnacle; its flying arch reaches the wall of the nave. In the frame of a side: z out, x along.
    fn buttress(&mut self, at: Transform, foot: f32, flies: Option<[f32; 2]>) {
        self.block(Of::Stone, at, Vec3::new(-0.8, -0.5, foot - 0.3), Vec3::new(0.8, 9.0, foot + 2.6), PALE);
        self.block(Of::Stone, at, Vec3::new(-0.7, 9.0, foot - 0.3), Vec3::new(0.7, 17.5, foot + 1.9), PALE);
        if self.fine {
            for (y, z) in [(9.0, 2.6), (17.5, 1.9)] {
                self.block(Of::Stone, at, Vec3::new(-0.95, y, foot - 0.3), Vec3::new(0.95, y + 0.35, foot + z + 0.15), TRIM);
            }
        }
        self.pinnacle(at.transform_point(Vec3::new(0.0, 17.6, foot + 0.9)), 0.62, 2.6, 4.6);
        if let Some([wall, high]) = flies {
            self.flyer(at, Vec2::new(foot + 0.4, high - 7.5), Vec2::new(wall, high));
            if self.fine {
                self.flyer(at, Vec2::new(foot + 0.4, high - 12.0), Vec2::new(wall, high - 5.0));
            }
        }
    }
}

/// Along the axis: the front, the crossing, the middle of the round east end, all from the middle of the platform.
const FRONT: f32 = 36.0;
const CROSSING: (f32, f32) = (-19.0, -8.0);
const APSE: f32 = -30.0;
const NAVE: f32 = 5.5;
const AISLE: f32 = 11.5;
const VAULT: f32 = 30.0;
const RIDGE: f32 = 40.5;
const LOW: f32 = 13.0;

/// The part of the church that lies along the axis from `x0` to `x1`, with this many bays.
fn vessel(b: &mut Build, (x0, x1): (f32, f32), bays: usize) {
    let here = Transform::IDENTITY;
    b.block(Of::Stone, here, Vec3::new(x0, 0.0, -NAVE), Vec3::new(x1, VAULT, NAVE), PALE);
    b.block(Of::Stone, here, Vec3::new(x0, -0.5, -AISLE), Vec3::new(x1, LOW, AISLE), PALE);
    b.roof(here, (x0, x1), NAVE, (VAULT, RIDGE), [false; 2]);
    let bay = (x1 - x0) / bays as f32;
    for side in [-1.0f32, 1.0] {
        let turn = Quat::from_rotation_y(if side > 0.0 { 0.0 } else { PI });
        let wall = |x: f32, y: f32, z: f32| Transform::from_xyz(x, y, side * z).with_rotation(turn);
        // the roof of the aisle leans against the nave
        b.face(Of::Slate, &[Vec3::new(x0, LOW + 0.3, side * (AISLE - 0.4)), Vec3::new(x1, LOW + 0.3, side * (AISLE - 0.4)), Vec3::new(x1, LOW + 4.6, side * NAVE), Vec3::new(x0, LOW + 4.6, side * NAVE)], Vec3::new(0.0, 1.0, side), PLAIN);
        for (y, z, thick) in [(LOW, AISLE, 0.35), (VAULT - 0.4, NAVE, 0.3)] {
            let along = Transform::from_xyz(0.0, 0.0, side * z);
            b.battlements(Of::Stone, along, (x0, x1), y, thick, TRIM);
        }
        if b.fine {
            for (y, z) in [(1.0, AISLE), (VAULT - 1.6, NAVE), (LOW + 4.8, NAVE)] {
                b.block(Of::Stone, Transform::from_xyz(0.0, y, side * z), Vec3::new(x0, 0.0, -0.3), Vec3::new(x1, 0.35, 0.3), TRIM);
            }
        }
        for k in 0..bays {
            let middle = x0 + bay * (k as f32 + 0.5);
            b.window(wall(middle, 3.0, AISLE), 1.25, 5.4);
            b.window(wall(middle, LOW + 6.0, NAVE), 1.35, 5.8);
        }
        for k in 0..=bays {
            if (k == 0 && x0 > -10.0) || (k == bays && x1 < -10.0) {
                continue; // (the transept stands there)
            }
            b.buttress(wall(x0 + bay * k as f32, 0.0, 0.0), AISLE, Some([NAVE, VAULT - 3.0]));
        }
    }
}

/// An arm of the transept, to the south (1) or the north (-1).
fn transept(b: &mut Build, side: f32) {
    let (x0, x1) = CROSSING;
    let middle = (x0 + x1) * 0.5;
    let half = (x1 - x0) * 0.5;
    let reach = 21.0;
    // (its own x runs outwards)
    let along = Transform::from_xyz(middle, 0.0, 0.0).with_rotation(Quat::from_rotation_y(-side * FRAC_PI_2));
    b.block(Of::Stone, along, Vec3::new(NAVE, -0.5, -half), Vec3::new(reach, VAULT, half), PALE);
    b.roof(along, (0.0, reach), half, (VAULT, RIDGE), [false, true]);
    let front = on_wall(Vec3::new(middle, 0.0, side * reach), Vec3::Z * side);
    b.portal(front, 1.7, 4.2);
    b.rose(front * Transform::from_xyz(0.0, 21.0, 0.0), 3.7);
    for x in [-3.0, 0.0, 3.0] {
        b.window(front * Transform::from_xyz(x, 10.2, 0.0), 0.85, 3.4);
    }
    b.cross(front.transform_point(Vec3::new(0.0, RIDGE + 0.3, -0.1)), 2.6);
    if b.fine {
        for y in [9.2, 15.6, VAULT - 0.4] {
            b.block(Of::Stone, front, Vec3::new(-half, y, 0.0), Vec3::new(half, y + 0.35, 0.4), TRIM);
        }
    }
    for s in [-1.0, 1.0] {
        // a turret with a stair on each corner
        let at = front.transform_point(Vec3::new(s * half, 0.0, -0.2));
        let sides = if b.fine { 12 } else { 8 };
        b.drum(Of::Stone, at, (1.7, 1.55), (-0.5, VAULT + 4.5), (sides, 0.0, TAU), PALE);
        b.drum(Of::Stone, at, (1.55, 1.95), (VAULT + 3.7, VAULT + 4.5), (sides, 0.0, TAU), TRIM);
        b.cone(Of::Slate, at + Vec3::Y * (VAULT + 4.5), 2.0, 7.0, sides, PLAIN);
        for z in [13.8, 17.4] {
            let wall = on_wall(Vec3::new(middle + s * half, 14.0, side * z), Vec3::X * s);
            b.window(wall, 0.9, 8.0);
        }
        b.battlements(Of::Stone, Transform::from_xyz(middle + s * half, 0.0, 0.0).with_rotation(Quat::from_rotation_y(-FRAC_PI_2)), if side > 0.0 { (NAVE, reach - 1.5) } else { (1.5 - reach, -NAVE) }, VAULT - 0.4, 0.3, TRIM);
    }
}

/// The round end behind the high altar, with its ring of chapels.
fn apse(b: &mut Build) {
    let at = Vec3::new(APSE, 0.0, 0.0);
    let (from, to) = (FRAC_PI_2, 1.5 * PI);
    let sides = if b.fine { 14 } else { 7 };
    b.drum(Of::Stone, at, (AISLE, AISLE), (-0.5, LOW), (sides, from, to), PALE);
    b.drum(Of::Stone, at, (NAVE, NAVE), (LOW, VAULT), (sides, from, to), PALE);
    b.drum(Of::Slate, at, (AISLE - 0.3, NAVE), (LOW + 0.3, LOW + 4.6), (sides, from, to), PLAIN);
    b.drum(Of::Slate, at, (NAVE + 0.6, 0.02), (VAULT - 1.0, RIDGE), (sides, from, to), PLAIN);
    b.drum(Of::Stone, at, (AISLE + 0.3, AISLE + 0.3), (LOW - 0.4, LOW + 0.9), (sides, from, to), TRIM);
    b.drum(Of::Stone, at, (NAVE + 0.3, NAVE + 0.3), (VAULT - 1.4, VAULT - 0.4), (sides, from, to), TRIM);
    b.cross(at + Vec3::Y * RIDGE, 2.2);
    for k in 0..7 {
        let a = from + PI * (k as f32 + 0.5) / 7.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.window(on_wall(at + out * NAVE * 0.975 + Vec3::Y * (LOW + 6.0), out), 0.85, 6.4);
    }
    for k in 0..5 {
        let a = from + PI * (k as f32 + 0.5) / 5.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let chapel = at + out * (AISLE + 1.0);
        b.drum(Of::Stone, chapel, (2.9, 2.9), (-0.5, 9.0), (if b.fine { 12 } else { 8 }, 0.0, TAU), PALE);
        b.drum(Of::Stone, chapel, (3.15, 3.15), (8.4, 9.1), (if b.fine { 12 } else { 8 }, 0.0, TAU), TRIM);
        b.cone(Of::Slate, chapel + Vec3::Y * 9.0, 3.4, 5.0, if b.fine { 12 } else { 8 }, PLAIN);
        for turn in [-0.9f32, 0.0, 0.9] {
            let out = Vec3::new((a + turn).cos(), 0.0, (a + turn).sin());
            b.window(on_wall(chapel + out * 2.83 + Vec3::Y * 2.4, out), 0.62, 3.0);
        }
    }
    for k in 0..=5 {
        let a = from + PI * k as f32 / 5.0;
        if k == 0 || k == 5 {
            continue; // (the last buttresses of the choir stand there)
        }
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.buttress(on_wall(at, out), AISLE, Some([NAVE, VAULT - 3.0]));
    }
}

/// The tower over the crossing with its spire: the highest thing in the world.
fn crossing(b: &mut Build) {
    let middle = Vec3::new((CROSSING.0 + CROSSING.1) * 0.5, 0.0, 0.0);
    let (half, top) = (5.7, 55.0);
    b.block(Of::Stone, Transform::from_translation(middle), Vec3::new(-half, VAULT - 1.0, -half), Vec3::new(half, top, half), PALE);
    for k in 0..4 {
        let out = Quat::from_rotation_y(k as f32 * FRAC_PI_2) * Vec3::Z;
        let wall = on_wall(middle + out * half, out);
        for x in [-2.5, 2.5] {
            b.window(wall * Transform::from_xyz(x, 42.5, 0.0), 1.35, 7.2);
        }
        if b.fine {
            for y in [41.2, 53.2] {
                b.block(Of::Stone, wall, Vec3::new(-half, y, 0.0), Vec3::new(half, y + 0.4, 0.35), TRIM);
            }
        }
        let corner = Quat::from_rotation_y(k as f32 * FRAC_PI_2) * Vec3::new(half, 0.0, half);
        b.block(Of::Stone, Transform::from_translation(middle + corner), Vec3::new(-0.9, VAULT + 2.0, -0.9), Vec3::new(0.9, top, 0.9), PALE);
        b.pinnacle(middle + corner + Vec3::Y * top, 0.85, 4.2, 7.5);
    }
    b.crown(middle, half, top);
    // eight-sided, of copper that has turned green, with dormers at its foot
    let foot = middle + Vec3::Y * top;
    b.drum(Of::Stone, foot, (5.0, 5.0), (0.0, 2.4), (8, PI / 8.0, TAU + PI / 8.0), PALE);
    b.drum(Of::Copper, foot, (5.3, 3.2), (2.2, 12.0), (8, PI / 8.0, TAU + PI / 8.0), PLAIN);
    b.drum(Of::Copper, foot, (3.2, 0.12), (12.0, 36.0), (8, PI / 8.0, TAU + PI / 8.0), PLAIN);
    if b.fine {
        b.drum(Of::Copper, foot, (3.5, 3.5), (11.7, 12.2), (8, PI / 8.0, TAU + PI / 8.0), TRIM);
        b.drum(Of::Copper, foot, (1.75, 1.75), (23.6, 24.0), (8, PI / 8.0, TAU + PI / 8.0), TRIM);
    }
    for k in 0..4 {
        let out = Quat::from_rotation_y(k as f32 * FRAC_PI_2) * Vec3::Z;
        let dormer = on_wall(foot + out * 3.6 + Vec3::Y * 4.0, out);
        b.block(Of::Copper, dormer, Vec3::new(-0.9, -0.6, -1.5), Vec3::new(0.9, 2.4, 1.0), PLAIN);
        b.window(dormer * Transform::from_xyz(0.0, 0.0, 1.0), 0.5, 1.0);
        b.roof(dormer.with_rotation(dormer.rotation * Quat::from_rotation_y(-FRAC_PI_2)), (-1.5, 1.3), 1.0, (2.4, 4.6), [false, true]);
    }
    b.drum(Of::Gold, foot, (0.62, 0.62), (35.6, 36.8), (8, 0.0, TAU), PLAIN);
    b.cross(foot + Vec3::Y * 36.6, 4.6);
}

/// The front to the stair: two towers of a castle, the three doors and the great rose between them.
fn front(b: &mut Build) {
    let (half, top) = (4.9, 47.0);
    for side in [-1.0, 1.0] {
        let middle = Vec3::new(FRONT - half + 0.8, 0.0, side * (NAVE + half));
        let here = Transform::from_translation(middle);
        b.block(Of::Stone, here, Vec3::new(-half, -0.5, -half), Vec3::new(half, top, half), PALE);
        // battered feet and clasping corners, as on a keep
        for (x, z) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let corner = Transform::from_translation(middle + Vec3::new(x * half, 0.0, z * half));
            b.block(Of::Stone, corner, Vec3::new(-1.15, -0.5, -1.15), Vec3::new(1.15, 16.0, 1.15), PALE);
            b.block(Of::Stone, corner, Vec3::new(-0.9, 16.0, -0.9), Vec3::new(0.9, top - 1.0, 0.9), PALE);
            let turret = corner.translation + Vec3::Y * top;
            let sides = if b.fine { 10 } else { 6 };
            b.drum(Of::Stone, turret, (0.9, 1.35), (-3.0, -1.4), (sides, 0.0, TAU), TRIM);
            b.drum(Of::Stone, turret, (1.35, 1.35), (-1.4, 3.6), (sides, 0.0, TAU), PALE);
            b.cone(Of::Slate, turret + Vec3::Y * 3.6, 1.65, 4.6, sides, PLAIN);
        }
        b.crown(middle, half, top);
        b.cone(Of::Slate, middle + Vec3::Y * (top - 0.2), half * 1.28, 13.0, 4, PLAIN);
        b.cross(middle + Vec3::Y * (top + 12.6), 2.4);
        for k in 0..4 {
            let out = Quat::from_rotation_y(k as f32 * FRAC_PI_2) * Vec3::Z;
            if out.z * side < -0.5 {
                continue; // (the nave is on this side)
            }
            let wall = on_wall(middle + out * half, out);
            for x in [-1.75, 1.75] {
                b.window(wall * Transform::from_xyz(x, 34.0, 0.0), 1.05, 7.4);
            }
            if out.x > -0.5 {
                b.window(wall * Transform::from_xyz(0.0, 18.5, 0.0), 1.2, 7.0);
            }
            if b.fine {
                for y in [1.0, 14.6, 31.4, 45.0] {
                    b.block(Of::Stone, wall, Vec3::new(-half, y, 0.0), Vec3::new(half, y + 0.4, 0.4), TRIM);
                }
            }
        }
        b.portal(on_wall(Vec3::new(FRONT + 0.8, 0.0, side * (NAVE + half)), Vec3::X), 1.5, 4.0);
    }
    let wall = on_wall(Vec3::new(FRONT, 0.0, 0.0), Vec3::X);
    b.block(Of::Stone, Transform::IDENTITY, Vec3::new(FRONT - 8.0, -0.5, -NAVE), Vec3::new(FRONT, VAULT + 2.0, NAVE), PALE);
    b.portal(wall, 2.3, 5.6);
    b.rose(wall * Transform::from_xyz(0.0, 22.6, 0.0), 4.3);
    b.roof(Transform::IDENTITY, (FRONT - 8.0, FRONT), NAVE, (VAULT + 2.0, RIDGE + 2.0), [false, true]);
    b.cross(Vec3::new(FRONT - 0.2, RIDGE + 2.2, 0.0), 3.0);
    // the kings and prophets, each in his niche
    for k in 0..9 {
        let at = wall * Transform::from_xyz((k as f32 - 4.0) * 1.16, 12.9, 0.0);
        b.band(Of::Stone, at, (0.36, 1.9), 0.18, (0.0, 0.5), TRIM);
        if b.fine {
            b.block(Of::Stone, at, Vec3::new(-0.2, 0.1, 0.05), Vec3::new(0.2, 1.55, 0.4), AGED);
            b.block(Of::Stone, at, Vec3::new(-0.13, 1.55, 0.1), Vec3::new(0.13, 1.88, 0.36), AGED);
        }
    }
    b.block(Of::Stone, wall, Vec3::new(-NAVE, 12.3, 0.0), Vec3::new(NAVE, 12.8, 0.7), TRIM);
    b.block(Of::Stone, wall, Vec3::new(-NAVE, 16.1, 0.0), Vec3::new(NAVE, 16.6, 0.7), TRIM);
}

/// The square walk of the canons on the south side, and the house where they meet on the north.
fn close(b: &mut Build) {
    let middle = Vec3::new(12.0, 0.0, 27.0);
    let (half, walk, high) = (9.5, 3.4, 4.6);
    for k in 0..4 {
        let turn = Quat::from_rotation_y(k as f32 * FRAC_PI_2);
        let side = Transform::from_translation(middle).with_rotation(turn);
        b.block(Of::Stone, side, Vec3::new(-half, -0.5, half - 0.5), Vec3::new(half, high, half), PALE);
        let p = |x: f32, y: f32, z: f32| side.transform_point(Vec3::new(x, y, z));
        let inner = half - walk;
        // (the roof slopes to the garden in the middle, on the arches round it)
        b.face(Of::Slate, &[p(-half - 0.3, high + 1.3, half + 0.3), p(half + 0.3, high + 1.3, half + 0.3), p(inner - 0.4, 3.5, inner - 0.4), p(0.4 - inner, 3.5, inner - 0.4)], turn * Vec3::new(0.0, 1.0, -0.4), PLAIN);
        b.block(Of::Stone, side, Vec3::new(-half - 0.3, high, half - 0.6), Vec3::new(half + 0.3, high + 1.5, half + 0.3), TRIM);
        for j in 0..5 {
            b.window(side * Transform::from_xyz((j as f32 - 2.0) * 3.4, 1.6, half), 0.55, 1.5);
        }
        let arcade = side * Transform::from_xyz(0.0, 0.0, inner) * Transform::from_rotation(Quat::from_rotation_y(PI));
        for j in 0..5 {
            let at = arcade * Transform::from_xyz((j as f32 - 2.0) * inner * 0.4, 0.0, 0.0);
            b.band(Of::Stone, at, (inner * 0.2 - 0.24, 2.1), 0.24, (-0.25, 0.25), TRIM);
        }
    }
    b.drum(Of::Stone, middle, (1.3, 1.3), (0.0, 0.8), (8, 0.0, TAU), TRIM);
    let house = Vec3::new(10.0, 0.0, -26.5);
    b.drum(Of::Stone, house, (7.0, 7.0), (-0.5, 11.0), (8, PI / 8.0, TAU + PI / 8.0), PALE);
    b.drum(Of::Stone, house, (7.4, 7.4), (10.4, 11.4), (8, PI / 8.0, TAU + PI / 8.0), TRIM);
    b.cone(Of::Slate, house + Vec3::Y * 11.0, 7.9, 10.5, 8, PLAIN);
    b.cross(house + Vec3::Y * 21.3, 2.0);
    for k in 0..8 {
        let a = k as f32 * PI / 4.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.window(on_wall(house + out * 6.47 + Vec3::Y * 2.6, out), 1.35, 4.6);
        let a = a + PI / 8.0;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        b.block(Of::Stone, on_wall(house + out * 7.0, out), Vec3::new(-0.6, -0.5, -0.5), Vec3::new(0.6, 9.6, 1.1), PALE);
    }
    // the way from the choir to that house
    b.block(Of::Stone, Transform::IDENTITY, Vec3::new(8.6, -0.5, -21.0), Vec3::new(11.4, 4.4, -AISLE), PALE);
    b.roof(Transform::from_xyz(10.0, 0.0, 0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_2)), (AISLE, 21.0), 1.5, (4.4, 6.4), [false; 2]);
}

/// The walls that hold up the upper and the middle terrace of the town: how high they stand and how far out, foot and top, and the ramp that comes through (angles).
const TERRACES: [([f32; 2], [f32; 2], [f32; 2]); 2] = [([-21.9, -13.4], [91.0, 86.6], [3.16, 3.60]), ([-28.4, -20.9], [120.0, 115.6], [0.67, 1.04])];

fn terraces(b: &mut Build) {
    for ([y0, y1], [r0, r1], [from, to]) in TERRACES {
        let sides = if b.fine { 120 } else { 60 };
        let span = (sides, to, from + TAU);
        b.drum(Of::Rough, Vec3::ZERO, (r0, r1), (y0, y1 - 0.4), span, PLAIN);
        b.drum(Of::Rough, Vec3::ZERO, (r1 + 0.3, r1 + 0.3), (y1 - 0.5, y1), span, TRIM);
        b.drum(Of::Rough, Vec3::ZERO, (r1 + 0.3, r1 - 0.5), (y1, y1 + 0.02), span, TRIM);
        for k in 0..sides {
            let a = |k: usize| to + (from + TAU - to) * k as f32 / sides as f32;
            let p = |a: f32, y: f32| Vec3::new(a.cos() * (r1 - 0.5), y, a.sin() * (r1 - 0.5));
            let middle = a(k).midpoint(a(k + 1));
            b.face(Of::Rough, &[p(a(k), y1 - 1.2), p(a(k + 1), y1 - 1.2), p(a(k + 1), y1), p(a(k), y1)], -p(middle, 0.0), AGED);
            if k % 5 == 2 {
                // a buttress now and then
                let wall = on_wall(Vec3::ZERO, p(middle, 0.0));
                let q = |x: f32, y: f32, z: f32| wall.transform_point(Vec3::new(x, y, z));
                for side in [-0.6f32, 0.6] {
                    b.face(Of::Rough, &[q(side, y0, r0 - 1.5), q(side, y0, r0 + 0.9), q(side, y1 - 1.6, r1 + 0.4), q(side, y1 - 1.6, r1 - 0.6)], wall.rotation * Vec3::X * side, PLAIN);
                }
                b.face(Of::Rough, &[q(-0.6, y0, r0 + 0.9), q(0.6, y0, r0 + 0.9), q(0.6, y1 - 1.6, r1 + 0.4), q(-0.6, y1 - 1.6, r1 + 0.4)], wall.rotation * Vec3::Z + Vec3::Y * 0.3, PLAIN);
            }
        }
    }
}

/// How far down the foot of the bastion is, its width there and at the top.
const FOOT: f32 = -15.0;
const BASTION: (f32, f32) = (59.0, 53.6);
/// The stair, as in the rules (holy_isle.rs): from where to where, half its width, and how far down.
const STAIR: (f32, f32, f32, f32) = (50.5, 69.0, 6.4, 14.0);

/// The wall that holds up the platform, its round towers, and the stair up to the doors.
fn bastion(b: &mut Build) {
    // (open where the stair comes up)
    let gap = 0.165;
    let sides = if b.fine { 96 } else { 48 };
    let (from, to) = (gap, TAU - gap);
    b.drum(Of::Rough, Vec3::ZERO, BASTION, (FOOT, 0.6), (sides, from, to), PLAIN);
    b.drum(Of::Rough, Vec3::ZERO, (BASTION.1 + 0.55, BASTION.1 + 0.55), (0.2, 1.3), (sides, from, to), TRIM);
    b.drum(Of::Rough, Vec3::ZERO, (BASTION.1 - 0.5, BASTION.1 + 0.55), (1.28, 1.3), (sides, from, to), TRIM);
    // (seen from the platform)
    for k in 0..sides {
        let a = |k: usize| from + (to - from) * k as f32 / sides as f32;
        let p = |a: f32, y: f32| Vec3::new(a.cos() * (BASTION.1 - 0.5), y, a.sin() * (BASTION.1 - 0.5));
        let (s, t) = (a(k), a(k + 1));
        b.face(Of::Rough, &[p(s, -0.4), p(t, -0.4), p(t, 1.3), p(s, 1.3)], -p((s + t) * 0.5, 0.0), AGED);
        let at = on_wall(p((s + t) * 0.5, 0.0) * 1.005, p((s + t) * 0.5, 0.0));
        let half = (t - s) * BASTION.1 * 0.31 * if b.fine { 1.0 } else { 0.8 };
        b.block(Of::Rough, at, Vec3::new(-half, 1.3, -0.3), Vec3::new(half, 2.4, 0.75), TRIM);
        if b.fine {
            b.block(Of::Rough, at, Vec3::new(-0.24, -0.9, 0.2), Vec3::new(0.24, 0.25, 0.8), AGED);
        }
    }
    for k in 0..32 {
        let a = (k as f32 + 0.5) * TAU / 32.0;
        if a < gap + 0.12 || a > TAU - gap - 0.12 || k % 4 == 1 {
            continue;
        }
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        // a buttress as high as a house
        let wall = on_wall(Vec3::ZERO, out);
        let p = |x: f32, y: f32, z: f32| wall.transform_point(Vec3::new(x, y, z));
        let (low, high) = (BASTION.0 + 2.2, BASTION.1 + 0.4);
        for side in [-1.1f32, 1.1] {
            b.face(Of::Rough, &[p(side, FOOT, BASTION.0 - 2.0), p(side, FOOT, low), p(side, -2.4, high), p(side, -2.4, BASTION.1 - 1.0)], wall.rotation * Vec3::X * side, PLAIN);
        }
        b.face(Of::Rough, &[p(-1.1, FOOT, low), p(1.1, FOOT, low), p(1.1, -2.4, high), p(-1.1, -2.4, high)], out + Vec3::Y * 0.3, PLAIN);
    }
    // round towers: a pair beside the stair, and six more
    let sides = if b.fine { 18 } else { 10 };
    let mut tower = |a: f32, radius: f32, high: f32| {
        let at = Vec3::new(a.cos(), 0.0, a.sin()) * (BASTION.1 + 0.6);
        b.drum(Of::Rough, at, (radius + 1.0, radius), (FOOT - 1.0, 0.0), (sides, 0.0, TAU), PLAIN);
        b.drum(Of::Rough, at, (radius, radius), (0.0, high), (sides, 0.0, TAU), PLAIN);
        b.drum(Of::Rough, at, (radius, radius + 0.6), (high - 1.0, high), (sides, 0.0, TAU), TRIM);
        b.drum(Of::Rough, at, (radius + 0.6, radius + 0.6), (high, high + 0.9), (sides, 0.0, TAU), TRIM);
        for j in 0..sides / 2 {
            let a = j as f32 * TAU / (sides / 2) as f32;
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            b.block(Of::Rough, on_wall(at + out * (radius + 0.25), out), Vec3::new(-0.5, high + 0.9, -0.3), Vec3::new(0.5, high + 1.8, 0.35), TRIM);
        }
        b.cone(Of::Slate, at + Vec3::Y * (high + 0.4), radius + 0.1, radius * 2.3, sides, PLAIN);
        b.cross(at + Vec3::Y * (high + 0.2 + radius * 2.3), 1.6);
        for turn in [-0.8f32, 0.0, 0.8] {
            let out = Vec3::new((a + turn).cos(), 0.0, (a + turn).sin());
            b.block(Of::Wood, on_wall(at + out * (radius + 0.02), out), Vec3::new(-0.14, high - 4.2, -0.1), Vec3::new(0.14, high - 2.4, 0.05), [0.14, 0.13, 0.13]);
        }
    };
    for side in [-1.0f32, 1.0] {
        tower(side * 0.205, 3.3, 8.5);
        for k in 1..=3 {
            tower(side * (0.25 + k as f32 * 0.7854), 4.2, 5.5);
        }
    }
    // the stair
    let (x0, x1, half, drop) = STAIR;
    let steps = if b.fine { 40 } else { 14 };
    let here = Transform::IDENTITY;
    for k in 0..steps {
        let t = |k: usize| k as f32 / steps as f32;
        let y = -drop * t(k) + 0.06;
        b.block(Of::Stone, here, Vec3::new(x0 + (x1 - x0) * t(k) - 0.6, y - 1.6, -half), Vec3::new(x0 + (x1 - x0) * t(k + 1), y, half), if k % 10 == 0 { TRIM } else { PALE });
    }
    b.block(Of::Stone, here, Vec3::new(FRONT + 0.5, -1.0, -NAVE - 5.0), Vec3::new(x0, 0.07, NAVE + 5.0), PALE);
    for side in [-1.0f32, 1.0] {
        let z = side * (half + 0.5);
        for k in 0..6 {
            let (s, t) = (k as f32 / 6.0, (k + 1) as f32 / 6.0);
            let (xs, xt) = (x0 + 3.0 + (x1 - x0 - 3.0) * s, x0 + 3.0 + (x1 - x0 - 3.0) * t);
            let y = -drop * ((xs - x0) / (x1 - x0));
            b.block(Of::Stone, here, Vec3::new(xs, y - 4.6, z - 0.5), Vec3::new(xt, y + 1.1, z + 0.5), PALE);
            b.block(Of::Stone, here, Vec3::new(xs - 0.1, y + 1.1, z - 0.65), Vec3::new(xt, y + 1.35, z + 0.65), TRIM);
            // a saint on every landing
            b.pinnacle(Vec3::new(xs + 0.7, y + 1.35, z), 0.36, 1.5, 1.1);
        }
    }
}

fn build(fine: bool) -> Build {
    let mut b = Build::new(fine);
    vessel(&mut b, (CROSSING.1, FRONT - 9.0), 6);
    vessel(&mut b, (APSE, CROSSING.0), 2);
    transept(&mut b, 1.0);
    transept(&mut b, -1.0);
    apse(&mut b);
    crossing(&mut b);
    front(&mut b);
    close(&mut b);
    bastion(&mut b);
    terraces(&mut b);
    b
}

/// The stained glass of a window, twice as high as it is wide, and of a rose.
fn glass(rose: bool) -> Image {
    const JEWELS: [[u8; 3]; 6] = [[26, 48, 150], [150, 20, 26], [205, 150, 38], [30, 112, 66], [92, 36, 128], [40, 104, 168]];
    let (w, h) = if rose { (256u32, 256u32) } else { (128, 256) };
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    let mixed = |n: u32| (n.wrapping_mul(0x9e37_79b1) ^ (n >> 7)).wrapping_mul(0x85eb_ca77) >> 16;
    for y in 0..h {
        for x in 0..w {
            // which piece of glass this is, and how far its lead is
            let (piece, lead) = if rose {
                let p = Vec2::new(x as f32 + 0.5 - 128.0, y as f32 + 0.5 - 128.0) / 128.0;
                let (r, a) = (p.length(), (p.y.atan2(p.x) / TAU + 1.0).fract());
                let band = (r * 6.0).floor();
                let parts = [6.0, 12.0, 12.0, 24.0, 24.0, 24.0][(band as usize).min(5)];
                let turn = a * parts + 0.5 * (band % 2.0);
                let edge = ((r * 6.0).fract().min(1.0 - (r * 6.0).fract()) * 21.0).min(turn.fract().min(1.0 - turn.fract()) / parts * TAU * r * 128.0);
                (band as u32 * 31 + turn as u32 % 2 * 7, edge)
            } else {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let medallion = Vec2::new(64.0, 64.0 + 128.0 * (p.y / 128.0).floor());
                let r = p.distance(medallion);
                let border = p.x.min(128.0 - p.x);
                if border < 13.0 {
                    ((p.y / 16.0) as u32 % 2 + 101, (border - 13.0).abs().min((p.y % 16.0).min(16.0 - p.y % 16.0)))
                } else if r < 44.0 {
                    let a = ((p - medallion).to_angle() / TAU + 1.0).fract() * 8.0;
                    let ring = u32::from(r > 20.0);
                    ((ring * 11 + if ring == 1 { a as u32 % 2 } else { 0 }) + 40 + (p.y / 128.0) as u32 * 3, (r - 44.0).abs().min((r - 20.0).abs()).min(if ring == 1 { a.fract().min(1.0 - a.fract()) * r * 0.78 } else { 9.0 }))
                } else {
                    let (u, v) = ((p.x + p.y) / 15.0, (p.x - p.y) / 15.0 + 40.0);
                    let edge = (u.fract().min(1.0 - u.fract())).min(v.fract().min(1.0 - v.fract())) * 15.0;
                    ((u as u32 * 3 + v as u32) % 5 / 4 + 7, edge.min(r - 44.0))
                }
            };
            let jewel = JEWELS[(mixed(piece) % 6) as usize].map(f32::from);
            let grain = 0.82 + 0.36 * (mixed(x / 3 + y / 3 * 97) % 100) as f32 / 100.0;
            let shade = crate::atmosphere::smooth(0.6, 2.4, lead) * grain;
            data.extend(jewel.map(|c| (c * shade + 6.0).min(255.0) as u8));
            data.push(255);
        }
    }
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    if rose {
        mipmapped_at(&mut image, Kind::Colour, 256);
    }
    image
}

pub(crate) struct CathedralPlugin;

impl Plugin for CathedralPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (raise, show, light_the_windows).chain());
    }
}

#[derive(Component)]
struct Cathedral {
    fine: bool,
    /// Where its middle stands in the scene.
    at: Vec3,
}

/// The glass, that glows at night.
#[derive(Resource)]
struct Windows([Handle<StandardMaterial>; 2], f32);

/// Builds it once the stone of the other buildings is there.
#[allow(clippy::too_many_arguments)]
fn raise(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Option<Res<WorldScene>>,
    there: Query<(), With<Cathedral>>,
    (sets, gltf_materials, motion): (Res<PhotoSets>, Res<Assets<bevy::gltf::GltfMaterial>>, Res<SceneMotion>),
    (mut meshes, mut materials, mut plain, mut images): (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<building_surfaces::BuildingMaterial>>,
        ResMut<Assets<StandardMaterial>>,
        ResMut<Assets<Image>>,
    ),
    time: Res<Time<Real>>,
    (mut since, mut job): (Local<f32>, Local<Option<bevy::tasks::Task<[Vec<Option<Mesh>>; 2]>>>),
) {
    if !there.is_empty() {
        *since = 0.0;
        return;
    }
    let (Some(session), Some(scene)) = (session, scene) else { return };
    let Some(city) = session.holy_city() else { return };
    *since += time.delta_secs();
    if sets.source("limestone").is_none() && *since < 20.0 {
        return; // (without the textures it is plain stone)
    }
    let task = job.get_or_insert_with(|| {
        bevy::tasks::AsyncComputeTaskPool::get().spawn(async {
            [true, false].map(|fine| build(fine).parts.into_iter().map(|part| (!part.indices.is_empty()).then(|| part.mesh())).collect())
        })
    });
    let Some(shapes) = bevy::tasks::block_on(bevy::tasks::poll_once(task)) else { return };
    *job = None;
    let origin = scene.ground().origin();
    let at = Vec2::new(city.origin_x() as f32, city.origin_y() as f32);
    let middle = Vec3::new(at.x - origin.x, city.height_at(at.x, at.y), at.y - origin.y);
    let mut stone = |name: &str, colour: Color, roughness: f32| {
        let base = sets.source(name).and_then(|source| gltf_materials.get(&source)).map_or_else(
            || StandardMaterial { base_color: colour, perceptual_roughness: roughness, ..default() },
            bevy::pbr::gltf::standard_material_from_gltf_material,
        );
        materials.add(building_surfaces::material(base, origin, &motion))
    };
    let solid = [
        stone("limestone", Color::srgb_u8(196, 186, 164), 0.9),
        stone("ashlar", Color::srgb_u8(150, 142, 126), 0.95),
        stone("slate", Color::srgb_u8(81, 90, 105), 0.8),
        stone("copper", Color::srgb_u8(98, 150, 130), 0.7),
        stone("darkwood", Color::srgb_u8(75, 53, 38), 0.85),
        materials.add(building_surfaces::material(
            StandardMaterial { base_color: Color::srgb(0.95, 0.72, 0.28), metallic: 0.85, perceptual_roughness: 0.34, ..default() },
            origin,
            &motion,
        )),
    ];
    let panes = [false, true].map(|rose| {
        let picture = images.add(glass(rose));
        plain.add(StandardMaterial {
            base_color: Color::srgb(0.75, 0.75, 0.8),
            base_color_texture: Some(picture.clone()),
            emissive_texture: Some(picture),
            perceptual_roughness: 0.28,
            reflectance: 0.6,
            ..default()
        })
    });
    for (fine, parts) in [true, false].into_iter().zip(shapes) {
        let root = commands
            .spawn((Name::new("The cathedral"), Cathedral { fine, at: middle }, Transform::from_translation(middle), Visibility::Hidden))
            .id();
        for (index, mesh) in parts.into_iter().enumerate() {
            let Some(mesh) = mesh else { continue };
            let part = (Mesh3d(meshes.add(mesh)), ChildOf(root));
            match index.checked_sub(solid.len()) {
                None => commands.spawn((part, MeshMaterial3d(solid[index].clone()))),
                Some(pane) => commands.spawn((part, MeshMaterial3d(panes[pane].clone()), bevy::light::NotShadowCaster)),
            };
        }
    }
    commands.insert_resource(Windows(panes, -1.0));
}

fn show(camera: Single<&Transform, With<Camera3d>>, mut forms: Query<(&Cathedral, &mut Visibility)>) {
    for (form, mut visibility) in &mut forms {
        let away = camera.translation.distance(form.at + Vec3::Y * 20.0);
        let shown = away < SIGHT && (away < NEAR) == form.fine;
        visibility.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

fn light_the_windows(motion: Res<SceneMotion>, windows: Option<ResMut<Windows>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let Some(mut windows) = windows else { return };
    let glow = 0.03 + motion.night() * 2.6;
    if (windows.1 - glow).abs() < 0.03 {
        return;
    }
    windows.1 = glow;
    for pane in &windows.0 {
        if let Some(mut material) = materials.get_mut(pane) {
            material.emissive = LinearRgba::rgb(glow, glow * 0.86, glow * 0.7);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_on_its_platform_and_above_everything() {
        for fine in [true, false] {
            let b = build(fine);
            let corners = || b.parts.iter().flat_map(|part| &part.positions).map(|p| Vec3::from(*p));
            let high = corners().fold(0.0f32, |high, p| high.max(p.y));
            assert!((90.0..105.0).contains(&high), "{high}");
            assert!(corners().all(|p| p.is_finite() && p.xz().length() < 122.0));
            // the church itself stays inside the walls of its platform
            assert!(corners().filter(|p| p.y > 9.5).all(|p| p.xz().length() < BASTION.1 + 6.0));
            let triangles: usize = b.parts.iter().map(|part| part.indices.len() / 3).sum();
            eprintln!("{triangles} triangles, {:?}", b.parts.each_ref().map(|part| part.indices.len() / 3));
            assert!(if fine { (20_000..140_000).contains(&triangles) } else { triangles < 24_000 }, "{triangles}");
            for part in &b.parts {
                assert!(!part.indices.is_empty());
                for corner in part.indices.chunks_exact(3) {
                    let at = |i: usize| Vec3::from(part.positions[corner[i] as usize]);
                    let face = (at(1) - at(0)).cross(at(2) - at(0));
                    assert!(face.dot(Vec3::from(part.normals[corner[0] as usize])) >= -1e-3, "a face looks inwards at {}", at(0));
                }
            }
        }
    }
}
