//! What the great buildings of the game are put together from, in code: walls, roofs, arches, windows and battlements, as a few shapes with one for each material (cathedral.rs, great_harbour.rs).
//! The materials are those of the other buildings, so the photo textures come along (pbr_textures.rs).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{
    atmosphere::SceneMotion,
    building_surfaces::{self, BuildingMaterial},
    graphics::Quality,
    pbr_textures::PhotoSets,
    renderer_options::{Group, RendererOptions},
    scene::{Graphics, WorldScene},
};

/// How far a metre of wall goes over the picture of the stone.
const REPEAT: f32 = 0.42;

/// What a part is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Of {
    /// Dressed limestone: the walls.
    Stone,
    /// Rough blocks: the bastion.
    Rough,
    Slate,
    Copper,
    /// Dark planks: doors, the beams of a crane.
    Wood,
    Gold,
    Brick,
    /// Red roof tiles.
    Tile,
    Planks,
    Plaster,
    Iron,
    Glass,
    Rose,
}
const PARTS: usize = 13;
/// How many of them are solid; the last two are glass.
pub(crate) const SOLIDS: usize = 11;

pub(crate) const PALE: [f32; 3] = [1.0, 0.985, 0.95];
pub(crate) const TRIM: [f32; 3] = [1.12, 1.1, 1.05];
pub(crate) const AGED: [f32; 3] = [0.80, 0.78, 0.74];
/// The limestone of the cathedral is paler than that of the houses, and the blocks of its bastion a little: it is to be seen from the other side of the sea.
const WHITER: f32 = 2.5;
const PALER: f32 = 1.7;
pub(crate) const PLAIN: [f32; 3] = [1.0; 3];

#[derive(Default)]
pub(crate) struct Shape {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl Shape {
    pub(crate) fn mesh(self) -> Mesh {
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

pub(crate) struct Build {
    pub parts: [Shape; PARTS],
    pub fine: bool,
}

/// The line of a pointed arch, from its left foot over the point to its right foot.
pub(crate) fn arch(half: f32, spring: f32, steps: usize) -> Vec<Vec2> {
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
pub(crate) fn on_wall(at: Vec3, out: Vec3) -> Transform {
    Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, out.normalize()))
}

impl Build {
    pub(crate) fn new(fine: bool) -> Self {
        Self { parts: std::array::from_fn(|_| Shape::default()), fine }
    }

    /// A flat face through these corners, seen from the side of `out`.
    pub(crate) fn face(&mut self, of: Of, corners: &[Vec3], out: Vec3, tint: [f32; 3]) {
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

    pub(crate) fn painted(&mut self, of: Of, corners: &[Vec3], normal: Vec3, uvs: &[[f32; 2]], tint: [f32; 3]) {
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

    /// A block. Its underside is left out where nobody can look at it: near the ground, and from afar.
    pub(crate) fn block(&mut self, of: Of, at: Transform, low: Vec3, high: Vec3, tint: [f32; 3]) {
        let p = |x: f32, y: f32, z: f32| at.transform_point(Vec3::new(x, y, z));
        let (l, h) = (low, high);
        let turn = at.rotation;
        self.face(of, &[p(h.x, l.y, l.z), p(h.x, h.y, l.z), p(h.x, h.y, h.z), p(h.x, l.y, h.z)], turn * Vec3::X, tint);
        self.face(of, &[p(l.x, l.y, l.z), p(l.x, h.y, l.z), p(l.x, h.y, h.z), p(l.x, l.y, h.z)], turn * Vec3::NEG_X, tint);
        self.face(of, &[p(l.x, l.y, h.z), p(l.x, h.y, h.z), p(h.x, h.y, h.z), p(h.x, l.y, h.z)], turn * Vec3::Z, tint);
        self.face(of, &[p(l.x, l.y, l.z), p(l.x, h.y, l.z), p(h.x, h.y, l.z), p(h.x, l.y, l.z)], turn * Vec3::NEG_Z, tint);
        self.face(of, &[p(l.x, h.y, l.z), p(l.x, h.y, h.z), p(h.x, h.y, h.z), p(h.x, h.y, l.z)], turn * Vec3::Y, tint);
        if self.fine && p(l.x, l.y, l.z).y > 0.6 {
            self.face(of, &[p(l.x, l.y, l.z), p(l.x, l.y, h.z), p(h.x, l.y, h.z), p(h.x, l.y, l.z)], turn * Vec3::NEG_Y, tint);
        }
    }

    /// A roof with two slopes along x, from eaves to ridge, with the stone gables under its ends (`gables`: at the low end, at the high end).
    pub(crate) fn roof(&mut self, at: Transform, (x0, x1): (f32, f32), half: f32, (eaves, ridge): (f32, f32), gables: [bool; 2]) {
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
    pub(crate) fn drum(&mut self, of: Of, at: Vec3, (r0, r1): (f32, f32), (y0, y1): (f32, f32), (sides, from, to): (usize, f32, f32), tint: [f32; 3]) {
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

    pub(crate) fn cone(&mut self, of: Of, at: Vec3, radius: f32, height: f32, sides: usize, tint: [f32; 3]) {
        self.drum(of, at, (radius, 0.02), (0.0, height), (sides, PI / sides as f32, TAU + PI / sides as f32), tint);
    }

    /// The cross on top of things.
    pub(crate) fn cross(&mut self, at: Vec3, size: f32) {
        let place = Transform::from_translation(at);
        let t = 0.055 * size;
        self.block(Of::Gold, place, Vec3::new(-t, 0.0, -t), Vec3::new(t, size, t), PLAIN);
        self.block(Of::Gold, place, Vec3::new(-t, size * 0.6, -size * 0.27), Vec3::new(t, size * 0.7, size * 0.27), PLAIN);
    }

    /// A small tower with a point, as they stand on every buttress.
    pub(crate) fn pinnacle(&mut self, at: Vec3, half: f32, shaft: f32, point: f32) {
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
    pub(crate) fn band(&mut self, of: Of, at: Transform, (half, spring): (f32, f32), wide: f32, (back, front): (f32, f32), tint: [f32; 3]) {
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
    pub(crate) fn pane(&mut self, of: Of, at: Transform, (half, spring): (f32, f32), z: f32) {
        let line = arch(half, spring, if self.fine { 5 } else { 2 });
        let corners: Vec<Vec3> = line.iter().rev().map(|v| at.transform_point(v.extend(z))).collect();
        let uvs: Vec<[f32; 2]> = line.iter().rev().map(|v| if of == Of::Glass { [(v.x + half) / (2.0 * half), -v.y / (4.0 * half)] } else { [v.y * REPEAT, v.x * REPEAT] }).collect();
        // (the line goes over the arch from left to right: seen from outside that is with the clock, so it is taken the other way round)
        self.painted(of, &corners, at.rotation * Vec3::Z, &uvs, PLAIN);
    }

    /// A pointed window with its frame, its bars and the tracery in its head. `at` is the middle of its sill.
    pub(crate) fn window(&mut self, at: Transform, half: f32, spring: f32) {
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
    pub(crate) fn ring(&mut self, of: Of, at: Transform, (inner, outer): (f32, f32), (back, front): (f32, f32), sides: usize, tint: [f32; 3]) {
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
    pub(crate) fn rose(&mut self, at: Transform, radius: f32) {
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
    pub(crate) fn battlements(&mut self, of: Of, at: Transform, (x0, x1): (f32, f32), y: f32, thick: f32, tint: [f32; 3]) {
        let n = (((x1 - x0) / 1.7).round() as usize).max(1);
        let step = (x1 - x0) / n as f32;
        self.block(of, at, Vec3::new(x0, y, -thick), Vec3::new(x1, y + 0.7, thick), tint);
        for k in 0..n {
            let x = x0 + step * k as f32;
            self.block(of, at, Vec3::new(x + step * 0.2, y + 0.7, -thick), Vec3::new(x + step * 0.8, y + 1.7, thick), tint);
        }
    }

    /// Battlements round a square top.
    pub(crate) fn crown(&mut self, middle: Vec3, half: f32, y: f32) {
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
    pub(crate) fn portal(&mut self, at: Transform, half: f32, spring: f32) {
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
}

/// The textures of the other buildings, for what is built in code.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Paint<'w> {
    sets: Res<'w, PhotoSets>,
    sources: Res<'w, Assets<bevy::gltf::GltfMaterial>>,
    motion: Res<'w, SceneMotion>,
    quality: Res<'w, Quality>,
    graphics: Res<'w, Graphics>,
    options: Res<'w, RendererOptions>,
}

impl Paint<'_> {
    fn is_there(&self) -> bool {
        self.sets.source("limestone").is_some()
    }

    /// Whether to wait a little longer before building, after so many seconds: a wall is not to change while somebody looks at it. On Low there are only the painted ones, without the stone.
    pub(crate) fn is_awaited(&self, since: f32) -> bool {
        let low = self.options.resolve(*self.quality, &self.graphics, Group::Textures) == Quality::Low;
        self.sets.source(if low { "tile" } else { "limestone" }).is_none() && since < 20.0
    }

    /// The materials of the solid parts, in the order of [`Of`], each with what `repaint` has to know.
    pub(crate) fn materials(&self, materials: &mut Assets<BuildingMaterial>, origin: Vec2) -> [(MeshMaterial3d<BuildingMaterial>, Course); SOLIDS] {
        let painted = self.is_there();
        let mut of = 0;
        self::materials(&self.sets, &self.sources, materials, origin, &self.motion).map(|material| {
            of += 1;
            (MeshMaterial3d(material), Course { of: of - 1, painted })
        })
    }
}

/// A part of a great building: what it is made of (an [`Of`]), and whether it has its texture.
#[derive(Component, Clone, Copy)]
pub(crate) struct Course {
    of: usize,
    painted: bool,
}

/// What was built in plain stone gets its textures when these come after all: somebody chose a higher quality.
fn repaint(
    paint: Paint,
    scene: Option<Res<WorldScene>>,
    mut materials: ResMut<Assets<BuildingMaterial>>,
    mut parts: Query<(&mut Course, &mut MeshMaterial3d<BuildingMaterial>)>,
) {
    let Some(scene) = scene.filter(|_| paint.is_there()) else { return };
    if parts.iter().all(|(course, _)| course.painted) {
        return;
    }
    let solid = paint.materials(&mut materials, scene.ground().origin());
    for (mut course, mut material) in &mut parts {
        if !course.painted {
            (*material, *course) = solid[course.of].clone();
        }
    }
}

pub(crate) struct MasonryPlugin;

impl Plugin for MasonryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, repaint);
    }
}

/// The materials of the solid parts, in the order of [`Of`].
fn materials(
    sets: &PhotoSets,
    gltf_materials: &Assets<bevy::gltf::GltfMaterial>,
    materials: &mut Assets<BuildingMaterial>,
    origin: Vec2,
    motion: &SceneMotion,
) -> [Handle<BuildingMaterial>; SOLIDS] {
    let mut of = |name: &str, colour: [u8; 3], roughness: f32| {
        let base = sets.source(name).and_then(|source| gltf_materials.get(&source)).map_or_else(
            || StandardMaterial { base_color: Color::srgb_u8(colour[0], colour[1], colour[2]), perceptual_roughness: roughness, ..default() },
            bevy::pbr::gltf::standard_material_from_gltf_material,
        );
        materials.add(building_surfaces::material(base, origin, motion))
    };
    let [stone, rough, slate, copper, wood, brick, tile, planks, plaster] = [
        of("limestone", [196, 186, 164], 0.9),
        of("ashlar", [150, 142, 126], 0.95),
        of("slate", [81, 90, 105], 0.8),
        of("copper", [98, 150, 130], 0.7),
        of("darkwood", [75, 53, 38], 0.85),
        of("brick", [150, 84, 62], 0.9),
        of("tile", [168, 88, 60], 0.85),
        of("wood", [140, 108, 76], 0.85),
        of("plaster", [214, 202, 178], 0.95),
    ];
    let mut metal = |colour: Color, metallic: f32, perceptual_roughness: f32| {
        materials.add(building_surfaces::material(StandardMaterial { base_color: colour, metallic, perceptual_roughness, ..default() }, origin, motion))
    };
    let (gold, iron) = (metal(Color::srgb(0.95, 0.72, 0.28), 0.85, 0.34), metal(Color::srgb(0.09, 0.09, 0.1), 0.6, 0.6));
    [stone, rough, slate, copper, wood, gold, brick, tile, planks, plaster, iron]
}
