//! The ships of the sea, after those that came to Flanders in the late Middle Ages, in their real size (a unit is a metre):
//! the cog of the Hansa (that of Bremen, 1380: 23.3 by 7.6), the herring buss, the caravel, the great galley that Venice sent to
//! Bruges every year (37 by 6, two masts) and the carrack (the Peter von Danzig, 1462: 51 by 12, 31 on the keel, three masts).
//! They are built in code: the bow looks to +x, starboard is +z, and the water stands at y = 0.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    building_textures::{Kind as Picture, mipmapped_at},
    figure::{Look, hat, tool},
    wardrobe::Wear,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Cog,
    Buss,
    Caravel,
    Galley,
    Carrack,
}

pub(super) const KINDS: [Kind; 5] = [Kind::Cog, Kind::Buss, Kind::Caravel, Kind::Galley, Kind::Carrack];

#[derive(Default)]
struct Shape {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Shape {
    fn point(&mut self, at: Vec3, normal: Vec3, uv: Vec2, tint: Vec3) {
        self.positions.push(at.to_array());
        self.normals.push(normal.normalize_or(Vec3::Y).to_array());
        self.uvs.push(uv.to_array());
        self.colours.push([tint.x, tint.y, tint.z, 1.0]);
    }

    /// Four corners in turn, seen from the side their normals point to.
    fn quad(&mut self, corners: [Vec3; 4], normals: [Vec3; 4], uvs: [Vec2; 4], tint: Vec3) {
        let first = self.positions.len() as u32;
        for k in 0..4 {
            self.point(corners[k], normals[k], uvs[k], tint);
        }
        let across = (corners[2] - corners[0]).cross(corners[3] - corners[1]);
        let order = if across.dot(normals[0] + normals[2]) >= 0.0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
        self.indices.extend(order.map(|k| first + k));
    }

    fn mesh(self) -> Option<Mesh> {
        (!self.indices.is_empty()).then(|| {
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
                .with_inserted_indices(Indices::U32(self.indices))
        })
    }
}

fn hex(colour: u32) -> Vec3 {
    let [_, r, g, b] = colour.to_be_bytes();
    Color::srgb_u8(r, g, b).to_linear().to_vec3()
}

const TAR: u32 = 0x463b34;
const OAK: u32 = 0xa88c6c;
const DARK: u32 = 0x6f5846;
const DECK: u32 = 0xbfa688;
const SPAR: u32 = 0x9a8068;
const ROPE: u32 = 0x6b5c43;
const IRON: u32 = 0x2b2a2a;
const RED: u32 = 0x9c2f26;
const GOLD: u32 = 0xd0a03a;
const BLUE: u32 = 0x3f5c8c;
const WHITE: u32 = 0xe0d8c6;

/// Four planks lie in the picture of the wood, one above the other, and it is this long.
const PLANKS: f32 = 4.0;
const PLANK_LONG: f32 = 5.0;

/// The pictures of the sails, side by side in one: which one is which.
const CELLS: Vec2 = Vec2::new(4.0, 2.0);
const CROSS: usize = 0;
const HANSA: usize = 1;
const BURGUNDY: usize = 2;
const TANNED: usize = 3;
const VENICE: usize = 4;
const ORDER: usize = 5;
const FLANDERS: usize = 6;
const NETS: usize = 7;

fn cell(which: usize, uv: Vec2) -> Vec2 {
    let corner = Vec2::new((which % 4) as f32, (which / 4) as f32);
    // (not to the very edge: the pictures would run into each other far off)
    (corner + 0.02 + uv.clamp(Vec2::ZERO, Vec2::ONE) * 0.96) / CELLS
}

/// The lines of a hull. `t` goes from the stern (-1) to the bow (1), `u` from the keel (0) to the rail (1).
struct Hull {
    long: f32,
    /// The share of the length that rests on the keel: the less, the more the ends lean out.
    keel: f32,
    beam: f32,
    deep: f32,
    /// The height of the rail amidships, and how much higher it is at the stern and at the bow.
    waist: f32,
    rise: [f32; 2],
    /// How full the stern and the bow are.
    full: [f32; 2],
    strakes: usize,
    /// How far each strake lies over the one below it; smooth hulls have none.
    lap: f32,
    deck: f32,
}

impl Hull {
    fn sheer(&self, t: f32) -> f32 {
        self.waist + self.rise[usize::from(t > 0.0)] * t.abs().powf(2.4)
    }

    fn deck_at(&self, t: f32) -> f32 {
        self.deck + self.rise[usize::from(t > 0.0)] * 0.55 * t.abs().powf(2.4)
    }

    fn at(&self, t: f32, u: f32) -> Vec3 {
        let end = t.abs().powf(self.full[usize::from(t > 0.0)]);
        let half = self.beam * 0.5 * (1.0 - end).max(0.0).powf(0.6).max(0.02);
        // (round at the bilge amidships, sharper towards the ends)
        let round = 3.4 - 1.7 * t * t;
        let bilge = (1.0 - (1.0 - u).max(0.0).powf(round)).powf(0.7);
        let x = t * self.long * 0.5 * self.keel.lerp(1.0, u.max(0.0).powf(0.8));
        Vec3::new(x, (-self.deep).lerp(self.sheer(t), u), half * bilge)
    }

    /// Where a height lies between the keel and the rail.
    fn level(&self, t: f32, y: f32) -> f32 {
        ((y + self.deep) / (self.sheer(t) + self.deep)).clamp(0.0, 1.0)
    }

    fn outward(&self, t: f32, u: f32) -> Vec3 {
        let along = self.at((t + 0.02).min(1.0), u) - self.at((t - 0.02).max(-1.0), u);
        let up = self.at(t, (u + 0.03).min(1.0)) - self.at(t, (u - 0.03).max(0.0));
        let normal = along.cross(up);
        if normal.z < 0.0 { -normal } else { normal }.normalize_or(Vec3::Z)
    }
}

struct Build {
    /// With ropes, battlements and all planks, for near by.
    fine: bool,
    /// The sails are rolled up on their yards, as in a harbour.
    furled: bool,
    /// Without ropes and shrouds: what one can walk on and against.
    bare: bool,
    /// Where a parapet across the ship is open for a ladder: how far along the ship, and from where to where across it.
    gaps: Vec<[f32; 3]>,
    wood: Shape,
    cloth: Shape,
}

impl Build {
    fn new(fine: bool, furled: bool) -> Self {
        Self { fine, furled, bare: false, gaps: Vec::new(), wood: Shape::default(), cloth: Shape::default() }
    }

    fn wall(&mut self, corners: [Vec3; 4], tint: Vec3) {
        let normal = (corners[2] - corners[0]).cross(corners[3] - corners[1]);
        let (long, tall) = (corners[0].distance(corners[1]), corners[1].distance(corners[2]));
        let (u, v) = (long / PLANK_LONG, (tall / 0.28).max(0.2) / PLANKS);
        let shift = Vec2::new(corners[0].x * 0.137 + corners[0].z * 0.091, 0.0);
        self.wood.quad(corners, [normal; 4], [Vec2::ZERO, Vec2::new(u, 0.0), Vec2::new(u, v), Vec2::new(0.0, v)].map(|uv| uv + shift), tint);
    }

    /// A box between two corners.
    fn block(&mut self, low: Vec3, high: Vec3, tint: Vec3) {
        let p = |x: usize, y: usize, z: usize| Vec3::new([low.x, high.x][x], [low.y, high.y][y], [low.z, high.z][z]);
        for corners in [
            [p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)],
            [p(1, 0, 0), p(0, 0, 0), p(0, 1, 0), p(1, 1, 0)],
            [p(1, 0, 1), p(1, 0, 0), p(1, 1, 0), p(1, 1, 1)],
            [p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)],
            [p(0, 1, 1), p(1, 1, 1), p(1, 1, 0), p(0, 1, 0)],
            [p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)],
        ] {
            self.wall(corners, tint);
        }
    }

    /// A beam that follows a line; `side` is the way its width goes where that is always the same.
    fn sweep(&mut self, line: &[Vec3], wide: f32, tall: f32, side: Option<Vec3>, tint: Vec3) {
        let frames: Vec<[Vec3; 4]> = (0..line.len()).map(|i| {
            let along = (line[(i + 1).min(line.len() - 1)] - line[i.saturating_sub(1)]).normalize_or(Vec3::X);
            let side = side.unwrap_or_else(|| along.cross(Vec3::Y).normalize_or(Vec3::Z));
            let (w, h) = (side * wide * 0.5, side.cross(along).normalize_or(Vec3::Y) * tall * 0.5);
            [line[i] - w - h, line[i] + w - h, line[i] + w + h, line[i] - w + h]
        }).collect();
        for pair in frames.windows(2) {
            let middle = pair[0].iter().chain(&pair[1]).sum::<Vec3>() / 8.0;
            for k in 0..4 {
                let n = (k + 1) % 4;
                let corners = [pair[0][k], pair[1][k], pair[1][n], pair[0][n]];
                let out = corners.iter().sum::<Vec3>() / 4.0 - middle;
                let uv = Vec2::new(corners[0].distance(corners[1]) / PLANK_LONG, 0.22);
                self.wood.quad(corners, [out; 4], [Vec2::new(0.0, 0.02), Vec2::new(uv.x, 0.02), uv, Vec2::new(0.0, uv.y)], tint);
            }
        }
    }

    /// A round pole, or a rope.
    fn spar(&mut self, from: Vec3, to: Vec3, (r0, r1): (f32, f32), tint: u32) {
        let sides = if r0 < 0.06 { 3 } else if self.fine { 9 } else { 5 };
        let along = (to - from).normalize_or(Vec3::Y);
        let (a, b) = along.any_orthonormal_pair();
        let tint = hex(tint);
        for k in 0..sides {
            let way = |k: usize| {
                let turn = k as f32 / sides as f32 * TAU;
                a * turn.cos() + b * turn.sin()
            };
            let (p, q) = (way(k), way(k + 1));
            let (v0, v1) = (k as f32 / sides as f32 * 0.5, (k + 1) as f32 / sides as f32 * 0.5);
            let long = from.distance(to) / PLANK_LONG;
            self.wood.quad([from + p * r0, from + q * r0, to + q * r1, to + p * r1], [p, q, q, p], [Vec2::new(0.0, v0), Vec2::new(0.0, v1), Vec2::new(long, v1), Vec2::new(long, v0)], tint);
        }
    }

    fn oar(&mut self, at: Vec3, side: f32) {
        let [hand, neck, tip] = [(0.55, -1.6), (-1.5, 4.6), (-2.0, 6.1)].map(|(y, z)| at + Vec3::new(0.0, y, side * z));
        self.spar(hand, neck, (0.065, 0.055), SPAR);
        self.sweep(&[neck, tip], 0.3, 0.06, Some(Vec3::X), hex(SPAR));
    }

    fn rope(&mut self, from: Vec3, to: Vec3) {
        if self.fine && !self.bare {
            self.spar(from, to, (0.035, 0.035), ROPE);
        }
    }

    /// A steep stair along the ship, from a deck up to the edge of a floor, and the opening in the parapet there.
    fn stair(&mut self, foot: Vec3, head: Vec3, edge: f32) {
        const HALF: f32 = 0.42;
        self.gaps.push([edge, foot.z - HALF - 0.1, foot.z + HALF + 0.1]);
        for side in [-HALF, HALF] {
            self.sweep(&[foot + Vec3::Z * side, head + Vec3::Z * side], 0.08, 0.24, Some(Vec3::Z), hex(DARK));
        }
        // (the sill, over the edge of the floor)
        let (low, high) = (head.x.min(edge) - 0.02, head.x.max(edge) + 0.02);
        self.block(Vec3::new(low, head.y - 0.06, head.z - HALF), Vec3::new(high, head.y + 0.05, head.z + HALF), hex(OAK));
        let treads = ((head.y - foot.y) / 0.3).ceil();
        for k in 1..if self.fine { treads as usize } else { 0 } {
            let at = foot.lerp(head, k as f32 / treads);
            self.block(at - Vec3::new(0.13, 0.06, HALF), at + Vec3::new(0.13, 0.0, HALF), hex(OAK));
        }
    }

    /// A tub: a barrel, the top at a mast.
    fn tub(&mut self, foot: Vec3, (r0, r1): (f32, f32), high: f32, tint: u32) {
        let sides = if self.fine { 10 } else { 6 };
        let tint = hex(tint);
        let ring = |k: usize, r: f32, y: f32| foot + Vec3::new((k as f32 / sides as f32 * TAU).cos() * r, y, (k as f32 / sides as f32 * TAU).sin() * r);
        for k in 0..sides {
            self.wall([ring(k + 1, r0, 0.0), ring(k, r0, 0.0), ring(k, r1, high), ring(k + 1, r1, high)], tint);
            self.wall([ring(k, r1, high * 0.82), ring(k + 1, r1, high * 0.82), foot + Vec3::Y * high * 0.82, foot + Vec3::Y * high * 0.82], tint * 0.7);
        }
    }

    fn hull(&mut self, hull: &Hull, paint: impl Fn(f32) -> u32) {
        let stations = if self.fine { 30 } else { 12 };
        // (closer together at the ends, where the lines bend most)
        let at = |i: usize| (i as f32 / stations as f32 * PI - PI / 2.0).sin();
        let strakes = if self.fine { hull.strakes } else { 4 };
        let lap = if self.fine { hull.lap } else { 0.0 };
        for side in [-1.0f32, 1.0] {
            let turned = |v: Vec3| Vec3::new(v.x, v.y, v.z * side);
            for j in 0..strakes {
                let (low, high) = (j as f32 / strakes as f32, (j + 1) as f32 / strakes as f32);
                if (-hull.deep).lerp(hull.waist, high) < -0.8 {
                    continue; // (nobody sees that far under water)
                }
                let shade = 0.88 + 0.2 * ((j * 7 + 3) % 5) as f32 / 5.0;
                let tint = hex(paint((low + high) * 0.5)) * shade;
                let shift = (j * 5 % 7) as f32 / 7.0;
                for i in 0..stations {
                    let (s, t) = (at(i), at(i + 1));
                    let ends = [(s, low), (t, low), (t, high), (s, high)];
                    let normals = ends.map(|(t, u)| turned(hull.outward(t, u)));
                    let mut corners = ends.map(|(t, u)| turned(hull.at(t, u)));
                    let edges = [corners[0], corners[1]];
                    for k in 0..2 {
                        corners[k] += normals[k] * lap;
                    }
                    let v = |k: usize| (j % 4) as f32 / PLANKS + [0.0, 0.25][k];
                    let along = |k: usize| corners[k].x / PLANK_LONG + shift;
                    let uvs = [Vec2::new(along(0), v(1)), Vec2::new(along(1), v(1)), Vec2::new(along(2), v(0)), Vec2::new(along(3), v(0))];
                    self.wood.quad(corners, normals, uvs, tint);
                    if lap > 0.0 {
                        self.wood.quad([edges[0], edges[1], corners[1], corners[0]], [Vec3::NEG_Y; 4], [Vec2::ZERO; 4], tint * 0.35);
                    }
                }
            }
            // the rail, and the posts that carry it
            let rail: Vec<Vec3> = (0..=stations).map(|i| turned(hull.at(at(i), 1.0)) + Vec3::Y * 0.06).collect();
            self.sweep(&rail, 0.26, 0.16, None, hex(DARK));
            if self.fine {
                for i in 2..stations - 1 {
                    let t = at(i);
                    let (foot, head) = (turned(hull.at(t, hull.level(t, hull.deck_at(t)))), turned(hull.at(t, 0.98)));
                    let inward = Vec3::Z * -side * 0.09;
                    self.sweep(&[foot + inward, head + inward], 0.16, 0.14, Some(Vec3::X), hex(DARK));
                }
            }
        }
        // the deck
        for i in 0..stations {
            let (s, t) = (at(i), at(i + 1));
            let edge = |t: f32| {
                let y = hull.deck_at(t);
                Vec3::new(0.0, y, 0.0) + hull.at(t, hull.level(t, y)) * Vec3::new(1.0, 0.0, 0.985)
            };
            let (a, b) = (edge(s), edge(t));
            let mirror = Vec3::new(1.0, 1.0, -1.0);
            let uv = |p: Vec3| Vec2::new(p.x / PLANK_LONG, p.z / 0.3 / PLANKS);
            let corners = [a * mirror, b * mirror, b, a];
            self.wood.quad(corners, [Vec3::Y; 4], corners.map(uv), hex(DECK));
        }
        // keel, stem and sternpost
        let steps = if self.fine { 8 } else { 3 };
        for (t, thick) in [(-1.0, 0.34), (1.0, 0.36)] {
            let post: Vec<Vec3> = (0..=steps).map(|k| {
                let u = k as f32 / steps as f32 * 1.06;
                let p = hull.at(t, u.min(1.0));
                Vec3::new(p.x + t * 0.1, (-hull.deep).lerp(hull.sheer(t), u), 0.0)
            }).collect();
            self.sweep(&post, thick, 0.4, Some(Vec3::Z), hex(DARK));
        }
        // the rudder hangs at the sternpost
        let (low, high) = (hull.at(-1.0, 0.15), hull.at(-1.0, 0.8));
        self.sweep(&[Vec3::new(low.x - 0.55, low.y, 0.0), Vec3::new(high.x - 0.4, high.y, 0.0)], 0.2, 0.9, Some(Vec3::Z), hex(DARK));
    }

    /// Strong planks along the hull that stand out of it.
    fn wales(&mut self, hull: &Hull, at: &[f32], tint: u32) {
        let steps = if self.fine { 26 } else { 10 };
        for side in [-1.0f32, 1.0] {
            for &u in at {
                let line: Vec<Vec3> = (0..=steps).map(|i| {
                    let t = (i as f32 / steps as f32 * PI - PI / 2.0).sin() * 0.995;
                    (hull.at(t, u) + hull.outward(t, u) * 0.05) * Vec3::new(1.0, 1.0, side)
                }).collect();
                self.sweep(&line, 0.2, 0.24, None, hex(tint));
            }
        }
    }

    /// A castle that stands on the hull from `from` to `to`, as wide as it and `out` more: its sides on the rail, and the wall
    /// towards the middle of the ship on the deck.
    fn castle(&mut self, hull: &Hull, (from, to): (f32, f32), out: f32, floor: f32, parapet: f32, battlements: bool, paint: (u32, u32)) {
        let half: Vec<(f32, f32)> = (0..=5).map(|k| {
            let x = from + (to - from) * k as f32 / 5.0;
            (x, hull.at((x / (hull.long * 0.5)).clamp(-1.0, 1.0), 1.0).z + out)
        }).collect();
        let inner = if from.abs() < to.abs() { from } else { to };
        let foot = |at: Vec2, across: bool| {
            let t = (at.x / (hull.long * 0.5)).clamp(-1.0, 1.0);
            if across && (at.x - inner).abs() < 0.01 { hull.deck_at(t) - 0.1 } else { (hull.sheer(t) - 0.05).min(floor) }
        };
        self.walls(&half, foot, floor, parapet, battlements, paint);
    }

    /// A deckhouse or a castle with a flat foot, round an outline: its starboard half, from the stern on.
    fn house(&mut self, half: &[(f32, f32)], (foot, floor): (f32, f32), parapet: f32, battlements: bool, paint: (u32, u32)) {
        self.walls(half, |_, _| foot, floor, parapet, battlements, paint);
    }

    /// Walls, a floor on top, and round that a parapet, with battlements where soldiers stand. `foot` tells how low a wall goes,
    /// and hears whether it runs across the ship.
    fn walls(&mut self, half: &[(f32, f32)], foot: impl Fn(Vec2, bool) -> f32, floor: f32, parapet: f32, battlements: bool, (tint, trim): (u32, u32)) {
        let outline: Vec<Vec2> = half.iter().map(|&(x, z)| Vec2::new(x, z)).chain(half.iter().rev().map(|&(x, z)| Vec2::new(x, -z))).collect();
        let count = outline.len();
        let p = |v: Vec2, y: f32| Vec3::new(v.x, y, v.y);
        // (the shields along the finest castles are of many colours)
        let shields = if trim == GOLD { [RED, GOLD, BLUE, WHITE] } else { [trim, WHITE, trim, WHITE] }.map(hex);
        let (tint, trim) = (hex(tint), hex(trim));
        for i in 0..count {
            let (a, b) = (outline[i], outline[(i + 1) % count]);
            let long = a.distance(b);
            if long < 0.05 {
                continue;
            }
            let along = (b - a) / long;
            // (the outline goes from the stern to the bow on the starboard side: out is to the right of it)
            let out = along.perp();
            let across = (a.x - b.x).abs() < 0.01;
            let (low_a, low_b) = (foot(a, across), foot(b, across));
            if floor - low_a.min(low_b) > 0.05 {
                self.wall([p(b, low_b), p(a, low_a), p(a, floor), p(b, floor)], tint);
                if self.fine && floor - low_a.max(low_b) > 1.5 {
                    // windows
                    let windows = (long / 1.5) as usize;
                    for k in 0..windows {
                        let at = a + along * long * (k as f32 + 0.5) / windows as f32 + out * 0.03;
                        let (l, r) = (at - along * 0.26, at + along * 0.26);
                        let (y0, y1) = (floor - 1.3, floor - 0.55);
                        self.wall([p(r, y0), p(l, y0), p(l, y1), p(r, y1)], hex(IRON));
                        self.wall([p(r + along * 0.08, y1), p(l - along * 0.08, y1), p(l - along * 0.08, y1 + 0.12), p(r + along * 0.08, y1 + 0.12)], trim);
                    }
                }
            }
            // the floor sticks out a little, and its edge is painted
            let (oa, ob) = (a + out * 0.14, b + out * 0.14);
            self.wall([p(ob, floor - 0.16), p(oa, floor - 0.16), p(oa, floor + 0.14), p(ob, floor + 0.14)], trim);
            if parapet <= 0.0 {
                continue;
            }
            // (where a stair comes up it is open)
            let gap = self.gaps.iter().find(|gap| across && (gap[0] - a.x).abs() < 0.02).map(|gap| {
                let part = |z: f32| ((z - oa.y) / (ob.y - oa.y)).clamp(0.0, 1.0);
                (part(gap[1]).min(part(gap[2])), part(gap[1]).max(part(gap[2])))
            });
            let mut board = |from: f32, to: f32, low: f32, high: f32, tint: Vec3| {
                let pieces = gap.map_or([(from, to), (0.0, 0.0)], |(open, shut)| [(from, to.min(open)), (from.max(shut), to)]);
                for (from, to) in pieces.into_iter().filter(|(from, to)| to - from > 0.004) {
                    let (l, r) = (oa + (ob - oa) * from, oa + (ob - oa) * to);
                    let (li, ri) = (l - out * 0.12, r - out * 0.12);
                    let (y0, y1) = (floor + low, floor + high);
                    self.wall([p(r, y0), p(l, y0), p(l, y1), p(r, y1)], tint);
                    self.wall([p(li, y0), p(ri, y0), p(ri, y1), p(li, y1)], tint * 0.8);
                    self.wall([p(l, y1), p(li, y1), p(ri, y1), p(r, y1)], tint);
                    if gap.is_some() {
                        self.wall([p(r, y0), p(ri, y0), p(ri, y1), p(r, y1)], tint * 0.9);
                        self.wall([p(l, y0), p(li, y0), p(li, y1), p(l, y1)], tint * 0.9);
                    }
                }
            };
            if battlements {
                board(0.0, 1.0, 0.1, parapet * 0.62, tint);
                let teeth = (long / 1.1).round().max(1.0);
                for k in 0..teeth as usize {
                    let k = k as f32;
                    board((k + 0.18) / teeth, (k + 0.82) / teeth, parapet * 0.3, parapet, shields[k as usize % 4]);
                }
            } else {
                board(0.0, 1.0, 0.1, parapet * 0.7, tint);
                board(0.0, 1.0, parapet * 0.7, parapet, trim);
            }
        }
        let middle = outline.iter().sum::<Vec2>() / count as f32;
        for i in 0..count {
            let (a, b) = (outline[i], outline[(i + 1) % count]);
            let corners = [p(a, floor + 0.1), p(b, floor + 0.1), p(middle, floor + 0.1), p(middle, floor + 0.1)];
            self.wood.quad(corners, [Vec3::Y; 4], corners.map(|p| Vec2::new(p.x / PLANK_LONG, p.z / 0.3 / PLANKS)), hex(DECK));
        }
    }

    /// A mast with its shrouds to both sides of the hull, and the ropes between them to climb on.
    fn mast(&mut self, hull: &Hull, x: f32, (foot, head): (f32, f32), thick: f32, top: bool) {
        self.spar(Vec3::new(x, foot, 0.0), Vec3::new(x, head, 0.0), (thick, thick * 0.55), SPAR);
        let hold = head - if top { 1.9 } else { 0.7 };
        if top {
            self.tub(Vec3::new(x, hold - 0.1, 0.0), (thick * 1.6, thick * 1.6 + 0.8), 1.25, OAK);
        }
        if !self.fine || self.bare {
            return;
        }
        for side in [-1.0f32, 1.0] {
            let feet: Vec<Vec3> = (0..4).map(|k| {
                let at = x - 0.5 - k as f32 * thick * 2.6;
                let t = (at / (hull.long * 0.5)).clamp(-0.95, 0.95);
                (hull.at(t, 0.97) + Vec3::Z * 0.12) * Vec3::new(1.0, 1.0, side)
            }).collect();
            let peak = Vec3::new(x, hold, 0.0);
            for &foot in &feet {
                self.spar(foot, peak, (0.045, 0.035), ROPE);
            }
            let steps = ((hold - feet[0].y) / 0.8) as usize;
            for k in 1..steps.saturating_sub(2) {
                let t = k as f32 / steps as f32;
                self.spar(feet[0].lerp(peak, t), feet[3].lerp(peak, t), (0.022, 0.022), ROPE);
            }
        }
    }

    fn sheet(&mut self, steps: usize, point: impl Fn(f32, f32) -> Vec3, uv: impl Fn(f32, f32) -> Vec2) {
        let step = 1.0 / steps as f32;
        let normal = |a: f32, b: f32| {
            let (da, db) = (point(a + 0.01, b) - point(a - 0.01, b), point(a, b + 0.01) - point(a, b - 0.01));
            da.cross(db)
        };
        for i in 0..steps {
            for j in 0..steps {
                let (a, b) = (i as f32 * step, j as f32 * step);
                let ends = [(a, b), (a + step, b), (a + step, b + step), (a, b + step)];
                self.cloth.quad(ends.map(|(a, b)| point(a, b)), ends.map(|(a, b)| normal(a, b)), ends.map(|(a, b)| uv(a, b)), Vec3::ONE);
            }
        }
    }

    /// A sail rolled up along its yard, and tied to it here and there.
    fn rolled(&mut self, from: Vec3, to: Vec3, thick: f32, picture: usize) {
        let along = (to - from).normalize_or(Vec3::Z);
        let side = along.cross(Vec3::Y).normalize_or(Vec3::X);
        let down = side.cross(along).normalize_or(Vec3::Y);
        let down = if down.y > 0.0 { -down } else { down };
        let ties = (from.distance(to) / 1.6).round().max(2.0);
        let point = move |a: f32, b: f32| {
            // (thinner to its ends, and drawn in where the ties are)
            let r = thick * (0.45 + 0.55 * (a * PI).sin().max(0.0).powf(0.4)) * (0.72 + 0.28 * (a * ties * PI).sin().abs());
            let turn = b * TAU;
            from.lerp(to, a) + down * (thick * 0.75 + turn.cos() * r) + side * (turn.sin() * r * 0.85)
        };
        let step = if self.fine { 10 } else { 4 };
        self.sheet(step, point, |a, b| cell(picture, Vec2::new(a, 0.04 + b * 0.1)));
        if self.fine {
            // (`sheet` has as many steps both ways: a long yard wants more along it)
            for k in 0..=ties as usize {
                let at = from.lerp(to, (k as f32 / ties).clamp(0.02, 0.98)) + down * thick * 0.7;
                self.spar(at - along * 0.06, at + along * 0.06, (thick * 0.86, thick * 0.86), ROPE);
            }
        }
    }

    /// A square sail that the wind fills from behind, on its yard.
    fn square(&mut self, yard: Vec3, (top, foot): (f32, f32), drop: f32, picture: usize) {
        if self.furled {
            let half = Vec3::Z * (top * 0.5 + 0.5);
            self.spar(yard - half, yard, (0.07, 0.17), SPAR);
            self.spar(yard, yard + half, (0.17, 0.07), SPAR);
            self.rolled(yard - half * 0.94, yard + half * 0.94, 0.16 + drop * 0.014, picture);
            for side in [-1.0f32, 1.0] {
                self.rope(yard + half * side, Vec3::new(yard.x - 0.1, yard.y + drop * 0.12 + 0.6, 0.0));
            }
            return;
        }
        let belly = drop * 0.2;
        let front = yard + Vec3::X * 0.35;
        let point = move |a: f32, b: f32| {
            let across = a * 2.0 - 1.0;
            let full = (b * PI * 0.86 + 0.12).sin().max(0.0) * (1.0 - across * across * 0.72);
            let lift = b * b * (1.0 - across * across) * drop * 0.07;
            front + Vec3::new(belly * full, -drop * b + lift, across * 0.5 * top.lerp(foot, b))
        };
        self.sheet(if self.fine { 14 } else { 5 }, point, |a, b| cell(picture, Vec2::new(a, b)));
        let half = Vec3::Z * (top * 0.5 + 0.5);
        self.spar(yard - half, yard, (0.07, 0.17), SPAR);
        self.spar(yard, yard + half, (0.17, 0.07), SPAR);
        if self.fine {
            for side in [0.0, 1.0] {
                self.rope(point(side, 1.0), Vec3::new(yard.x - drop * 0.42, yard.y - drop * 1.04, (side - 0.5) * top * 0.62));
                self.rope(yard + half * (side * 2.0 - 1.0), Vec3::new(yard.x - 0.1, yard.y + drop * 0.12 + 0.6, 0.0));
            }
        }
    }

    /// A lateen sail: three-cornered, on a long yard that leans from low before the mast (`from`) to high behind it (`to`).
    fn lateen(&mut self, from: Vec3, to: Vec3, clew: Vec3, picture: usize) {
        if self.furled {
            let middle = from.lerp(to, 0.45);
            self.spar(from, middle, (0.08, 0.17), SPAR);
            self.spar(middle, to, (0.17, 0.05), SPAR);
            self.rolled(from.lerp(to, 0.04), from.lerp(to, 0.94), 0.14 + from.distance(to) * 0.007, picture);
            return;
        }
        let belly = from.distance(to) * 0.1;
        let point = move |a: f32, b: f32| {
            let full = (a.clamp(0.0, 1.0) * PI).sin() * (b.clamp(0.0, 1.0) * PI * 0.8 + 0.3).sin();
            from.lerp(to, a).lerp(clew, b) + Vec3::Z * (belly * full + 0.2)
        };
        let (low, high) = (from.min(to).min(clew), from.max(to).max(clew));
        let uv = move |a: f32, b: f32| {
            let p = (point(a, b) - low) / (high - low).max(Vec3::splat(0.01));
            cell(picture, Vec2::new(p.x, 1.0 - p.y))
        };
        // (not quite to the corner, where all its points would be one)
        self.sheet(if self.fine { 14 } else { 5 }, move |a, b| point(a, b * 0.985), move |a, b| uv(a, b * 0.985));
        let middle = from.lerp(to, 0.45);
        self.spar(from, middle, (0.08, 0.17), SPAR);
        self.spar(middle, to, (0.17, 0.05), SPAR);
        self.rope(clew, Vec3::new(clew.x - 1.6, clew.y - 1.4, 0.0));
    }

    /// A long streamer from the head of a mast.
    fn streamer(&mut self, at: Vec3, long: f32, picture: usize) {
        self.spar(at - Vec3::Y * 0.4, at + Vec3::Y * 0.9, (0.05, 0.03), SPAR);
        // (the wind comes from behind: it blows ahead)
        let point = move |a: f32, b: f32| {
            at + Vec3::new(a * long, 0.75 - b * 0.8 * (1.0 - a * 0.72) - a * a * long * 0.1 - a * 0.25, (a * 8.0).sin() * 0.28 * a)
        };
        self.sheet(if self.fine { 10 } else { 3 }, point, |a, b| cell(picture, Vec2::new(a, b)));
    }
}

const COG: Hull = Hull { long: 23.3, keel: 0.67, beam: 7.6, deep: 2.25, waist: 2.3, rise: [1.4, 1.7], full: [5.0, 3.6], strakes: 12, lap: 0.07, deck: 1.3 };
const BUSS: Hull = Hull { long: 20.0, keel: 0.76, beam: 5.4, deep: 1.9, waist: 1.7, rise: [1.9, 1.3], full: [4.4, 3.4], strakes: 10, lap: 0.055, deck: 0.85 };
const CARAVEL: Hull = Hull { long: 21.0, keel: 0.7, beam: 6.4, deep: 1.9, waist: 1.9, rise: [1.1, 1.5], full: [8.0, 2.8], strakes: 11, lap: 0.0, deck: 1.05 };
const GALLEY: Hull = Hull { long: 37.0, keel: 0.88, beam: 6.0, deep: 1.4, waist: 1.75, rise: [1.9, 0.9], full: [3.6, 2.5], strakes: 8, lap: 0.0, deck: 1.15 };
/// What men row from ship to shore.
const BOAT: Hull = Hull { long: 6.6, keel: 0.7, beam: 2.1, deep: 0.5, waist: 0.6, rise: [0.4, 0.5], full: [3.4, 2.6], strakes: 4, lap: 0.03, deck: 0.1 };
const CARRACK: Hull = Hull { long: 51.0, keel: 0.62, beam: 12.0, deep: 4.6, waist: 3.5, rise: [2.3, 2.9], full: [9.0, 4.0], strakes: 18, lap: 0.0, deck: 2.3 };

impl Kind {
    fn hull(self) -> &'static Hull {
        match self {
            Kind::Cog => &COG,
            Kind::Buss => &BUSS,
            Kind::Caravel => &CARAVEL,
            Kind::Galley => &GALLEY,
            Kind::Carrack => &CARRACK,
        }
    }

    /// How much of the swell it feels: the larger, the less.
    pub(super) fn sway(self) -> f32 {
        9.0 / self.hull().long.max(9.0)
    }

    /// Who stands where on its deck.
    pub(super) fn crew(self) -> Vec<(Vec3, Look)> {
        let man = |x: f32, z: f32, y: f32, body: u32, hat: u8, tool: u8| (Vec3::new(x, y, z), Look { body, legs: 0x4a3c2c, skin: 0xd9a877, hat: Some(hat), tool, who: crate::wardrobe::someone(x * 0.37 + z), wear: if tool == crate::figure::tool::SPEAR { Wear::Gambeson } else if (x * 7.0) as i32 % 2 == 0 { Wear::Jerkin } else { Wear::Plain }, ..default() });
        let hull = self.hull();
        let deck = |x: f32| hull.deck_at(x / (hull.long * 0.5)) + 0.02;
        let on = |x: f32, z: f32, body: u32, hat: u8, tool: u8| man(x, z, deck(x), body, hat, tool);
        match self {
            Kind::Cog => vec![
                on(5.6, 0.8, 0xb8342a, hat::CAP, 0),
                on(3.2, -1.6, 0x3b5f8c, hat::STRAW, 0),
                on(-2.4, 1.7, 0x8a7a4a, hat::CAP, 0),
                man(-8.6, 0.0, 4.1, 0x4c5a3a, hat::HOOD, 0),
                man(-7.0, 1.9, 4.1, 0x7d8288, hat::KETTLE, tool::SPEAR),
            ],
            Kind::Buss => vec![
                on(3.4, 1.0, 0x6f5a3a, hat::CAP, tool::BASKET),
                on(-1.6, -1.1, 0x35507e, hat::STRAW, 0),
                on(-3.2, 1.0, 0x8a7a4a, hat::CAP, 0),
                on(-5.0, -1.0, 0x7a3b2c, hat::HOOD, 0),
            ],
            Kind::Caravel => vec![on(5.4, -0.8, 0x35507e, hat::CAP, 0), on(0.0, 1.5, 0x8a7a4a, hat::STRAW, 0), man(-7.6, 0.6, 3.3, 0x9c2f26, hat::CAP, 0), man(-9.0, -0.6, 3.3, 0x4c5a3a, hat::CAP, 0)],
            Kind::Galley => {
                let rowers = (0..18).flat_map(|k| [-1.0f32, 1.0].map(|side| on(11.0 - k as f32 * 1.2, side * 1.75, [0x9a8058, 0x7a5b3a, 0x86452f][k % 3], hat::CAP, 0)));
                rowers.chain([man(14.6, 0.8, 2.7, 0x9c2f26, hat::CAP, 0), man(-14.8, 0.9, 2.7, 0x9c2f26, hat::KETTLE, tool::SPEAR)]).collect()
            }
            Kind::Carrack => vec![
                on(9.0, 2.2, 0x35507e, hat::CAP, 0),
                on(6.0, -2.8, 0x8a7a4a, hat::STRAW, 0),
                on(-1.8, 3.0, 0xb8342a, hat::CAP, 0),
                on(-4.6, -2.4, 0x6f5a3a, hat::HOOD, 0),
                man(-12.0, 3.0, 6.25, 0x7d8288, hat::KETTLE, tool::SPEAR),
                man(-12.4, -2.8, 6.25, 0x7d8288, hat::KETTLE, tool::CROSSBOW),
                man(-20.4, 0.0, 8.95, 0x9c2f26, hat::CAP, 0),
                man(20.5, 1.2, 8.85, 0x7d8288, hat::KETTLE, tool::CROSSBOW),
            ],
        }
    }
}

/// What the galley's oars turn on: their height, and how far from the middle.
const THOLES: Vec2 = Vec2::new(1.85, 3.5);

/// Where each oar of a galley turns, and to which side it goes.
pub(super) fn oars() -> impl Iterator<Item = (Vec3, f32)> {
    (0..18).flat_map(|k| [-1.0f32, 1.0].map(|side| (Vec3::new(10.2 - k as f32 * 1.2, THOLES.x + 0.1, side * THOLES.y), side)))
}

/// One oar, from where it turns, to starboard.
pub(super) fn oar() -> Option<Mesh> {
    let mut b = Build::new(false, false);
    b.oar(Vec3::ZERO, 1.0);
    b.wood.mesh()
}

/// The parts of a ship: its wood and its cloth. (From near by, the oars are apart.)
pub(super) struct Ship {
    pub wood: Mesh,
    pub cloth: Mesh,
}

/// `fine`: with ropes and battlements and every plank, for near by. `furled`: as it lies in a harbour.
pub(super) fn build(kind: Kind, fine: bool, furled: bool) -> Option<Ship> {
    let b = put_together(kind, Build::new(fine, furled));
    Some(Ship { wood: b.wood.mesh()?, cloth: b.cloth.mesh()? })
}

/// The corners and the faces of its wood without the ropes: what one can walk on, and against.
pub(super) fn bare(kind: Kind) -> (Vec<Vec3>, Vec<u32>) {
    let b = put_together(kind, Build { bare: true, ..Build::new(true, true) });
    (b.wood.positions.into_iter().map(Vec3::from).collect(), b.wood.indices)
}

fn put_together(kind: Kind, mut b: Build) -> Build {
    let (fine, furled) = (b.fine, b.furled);
    let hull = kind.hull();
    match kind {
        Kind::Cog => {
            b.hull(hull, |u| if u < 0.52 { TAR } else { OAK });
            b.wales(hull, &[0.72], DARK);
            // the castle stands on posts over the stern
            b.stair(Vec3::new(-3.9, 1.36, 2.2), Vec3::new(-5.72, 4.1, 2.2), -6.0);
            b.house(&[(-11.9, 2.7), (-6.0, 3.5)], (4.0, 4.0), 1.1, true, (OAK, RED));
            for (x, z) in [(-10.6, 1.9), (-8.4, 2.9), (-6.3, 3.2)] {
                for side in [-1.0, 1.0] {
                    b.block(Vec3::new(x - 0.12, 1.4, z * side - 0.12), Vec3::new(x + 0.12, 3.9, z * side + 0.12), hex(DARK));
                }
            }
            b.block(Vec3::new(-4.4, 1.2, -1.3), Vec3::new(-1.6, 1.62, 1.3), hex(DARK));
            for (x, z) in [(3.9, 1.9), (4.8, 2.0), (4.3, -2.1)] {
                b.tub(Vec3::new(x, 1.3, z), (0.36, 0.36), 0.95, OAK);
            }
            b.mast(hull, 0.9, (0.0, 19.0), 0.34, true);
            b.square(Vec3::new(1.35, 16.2, 0.0), (13.2, 14.4), 12.4, HANSA);
            b.rope(Vec3::new(0.9, 17.4, 0.0), Vec3::new(11.6, 4.2, 0.0));
            b.rope(Vec3::new(0.9, 17.4, 0.0), Vec3::new(-11.6, 5.0, 0.0));
            b.streamer(Vec3::new(0.9, 19.2, 0.0), 5.0, FLANDERS);
        }
        Kind::Buss => {
            b.hull(hull, |u| if u < 0.5 { TAR } else if u < 0.9 { OAK } else { BLUE });
            b.wales(hull, &[0.7, 0.88], DARK);
            // the nets lie over the rail to dry, and the herring is in barrels
            for k in 0..if fine { 7 } else { 3 } {
                let x = 4.4 - k as f32 * 0.95 * if fine { 1.0 } else { 2.2 };
                let z = hull.at(x / 10.0, 1.0).z;
                let heap = move |a: f32, b: f32| {
                    let (turn, thick) = (b * PI * 1.3 - 0.45, 0.36 + 0.07 * (a * 9.0 + k as f32).sin() * (b * 11.0).cos());
                    Vec3::new(x + (a - 0.5) * 1.1, 1.72 - (b - 0.5).abs() * 0.5 + turn.sin() * thick, z + 0.02 - turn.cos() * thick)
                };
                b.sheet(if fine { 7 } else { 3 }, heap, |a, b| cell(NETS, Vec2::new(a, b * 0.4)));
            }
            for k in 0..8 {
                b.tub(Vec3::new(2.4 - (k / 2) as f32 * 0.82, 0.86, -1.5 + (k % 2) as f32 * 0.78), (0.34, 0.34), 0.86, OAK);
            }
            b.house(&[(-9.2, 1.0), (-6.6, 1.75)], (1.3, 2.7), 0.0, false, (OAK, BLUE));
            b.mast(hull, 0.4, (0.0, 13.0), 0.24, false);
            b.square(Vec3::new(0.75, 11.6, 0.0), (6.6, 7.4), 8.0, TANNED);
            b.mast(hull, 6.0, (0.6, 10.0), 0.17, false);
            b.square(Vec3::new(6.3, 8.9, 0.0), (4.4, 5.0), 5.6, TANNED);
            b.mast(hull, -5.8, (0.6, 9.4), 0.16, false);
            b.square(Vec3::new(-5.5, 8.4, 0.0), (3.6, 4.0), 4.6, TANNED);
            b.rope(Vec3::new(6.0, 9.6, 0.0), Vec3::new(10.0, 3.1, 0.0));
            b.rope(Vec3::new(0.4, 12.4, 0.0), Vec3::new(6.0, 9.4, 0.0));
            b.rope(Vec3::new(-5.8, 9.0, 0.0), Vec3::new(-9.8, 3.6, 0.0));
            b.streamer(Vec3::new(0.4, 13.1, 0.0), 2.6, FLANDERS);
        }
        Kind::Caravel => {
            b.hull(hull, |u| if u < 0.5 { TAR } else if u < 0.86 { OAK } else { DARK });
            b.wales(hull, &[0.66, 0.82], DARK);
            b.stair(Vec3::new(-2.7, 1.08, 1.7), Vec3::new(-4.32, 3.3, 1.7), -4.6);
            b.castle(hull, (-10.45, -4.6), 0.04, 3.2, 0.85, false, (OAK, RED));
            b.block(Vec3::new(-2.4, 1.0, -1.0), Vec3::new(-0.4, 1.36, 1.0), hex(DARK));
            b.mast(hull, 1.8, (0.0, 14.6), 0.27, true);
            b.lateen(Vec3::new(9.4, 3.6, 0.0), Vec3::new(-5.8, 19.0, 0.0), Vec3::new(-5.2, 3.9, 0.9), ORDER);
            b.mast(hull, -6.8, (3.2, 12.0), 0.18, false);
            b.lateen(Vec3::new(-3.4, 5.6, 0.0), Vec3::new(-11.6, 14.4, 0.0), Vec3::new(-12.2, 5.8, 0.6), CROSS);
            b.rope(Vec3::new(1.8, 13.6, 0.0), Vec3::new(10.6, 3.5, 0.0));
            b.streamer(Vec3::new(1.8, 14.8, 0.0), 3.6, VENICE);
        }
        Kind::Galley => {
            b.hull(hull, |u| if u < 0.46 { TAR } else if u < 0.8 { RED } else { OAK });
            b.wales(hull, &[0.8], GOLD);
            // the frame that carries the oars, outside the hull
            for side in [-1.0f32, 1.0] {
                b.block(Vec3::new(-11.4, 1.7, side * THOLES.y - 0.14), Vec3::new(12.6, 1.94, side * THOLES.y + 0.14), hex(DARK));
                for k in 0..if fine { 13 } else { 4 } {
                    let x = -11.2 + k as f32 * if fine { 1.97 } else { 7.8 };
                    b.sweep(&[Vec3::new(x, 1.55, side * 2.5), Vec3::new(x, 1.8, side * THOLES.y)], 0.14, 0.16, Some(Vec3::X), hex(DARK));
                }
                for k in 0..if fine { 18 } else { 0 } {
                    let x = 11.0 - k as f32 * 1.2;
                    b.block(Vec3::new(x - 0.62, 1.3, side * 1.75 - 0.75), Vec3::new(x - 0.3, 1.62, side * 1.75 + 0.6), hex(OAK)); // (the benches)
                }
            }
            // the gangway between the benches
            b.block(Vec3::new(-12.5, 1.2, -0.45), Vec3::new(13.1, 1.72, 0.45), hex(DECK));
            // (broader round the masts, and with a few steps up at both ends)
            for x in [3.4, -9.6] {
                b.block(Vec3::new(x - 1.2, 1.2, -0.97), Vec3::new(x + 1.2, 1.71, 0.97), hex(DECK));
            }
            b.stair(Vec3::new(12.2, 1.72, 0.0), Vec3::new(13.0, 2.7, 0.0), 13.2);
            b.stair(Vec3::new(-11.6, 1.72, 0.0), Vec3::new(-12.4, 2.7, 0.0), -12.6);
            // the beak, and the platform behind it
            b.sweep(&[Vec3::new(17.6, 2.7, 0.0), Vec3::new(20.4, 3.0, 0.0), Vec3::new(23.6, 3.5, 0.0)], 0.3, 0.34, Some(Vec3::Z), hex(RED));
            b.house(&[(13.2, 2.5), (17.4, 0.9)], (1.5, 2.6), 0.7, true, (OAK, GOLD));
            // under the tent at the stern sits the captain
            b.house(&[(-18.2, 1.2), (-12.6, 2.7)], (1.6, 2.6), 0.6, false, (RED, GOLD));
            let tent = |a: f32, b: f32| {
                let turn = b * PI;
                Vec3::new(-18.6 + a * 6.0, 3.1 + turn.sin() * 2.2, -turn.cos() * (1.5 + a * 1.2))
            };
            b.sheet(if fine { 10 } else { 4 }, tent, |a, b| cell(VENICE, Vec2::new(b, a * 0.9)));
            b.mast(hull, 3.4, (0.0, 17.0), 0.3, true);
            b.lateen(Vec3::new(14.6, 4.6, 0.0), Vec3::new(-7.6, 23.0, 0.0), Vec3::new(-7.4, 4.8, 1.2), VENICE);
            b.mast(hull, -9.6, (0.6, 11.6), 0.2, false);
            b.lateen(Vec3::new(-4.6, 4.6, 0.0), Vec3::new(-14.8, 14.6, 0.0), Vec3::new(-14.4, 6.0, 0.8), VENICE);
            b.rope(Vec3::new(3.4, 16.0, 0.0), Vec3::new(17.6, 3.2, 0.0));
            b.streamer(Vec3::new(3.4, 17.2, 0.0), 6.0, VENICE);
            if !fine && !furled {
                for (at, side) in oars() {
                    b.oar(at, side);
                }
            }
        }
        Kind::Carrack => {
            b.hull(hull, |u| if u < 0.6 { TAR } else { OAK });
            b.wales(hull, &[0.62, 0.72, 0.82, 0.91], DARK);
            if fine {
                // the timbers that guard her sides when goods are hoisted
                for side in [-1.0f32, 1.0] {
                    for k in 0..9 {
                        let t = -0.42 + k as f32 * 0.1;
                        let line: Vec<Vec3> = [0.6, 0.72, 0.86, 0.99].map(|u| (hull.at(t, u) + hull.outward(t, u) * 0.14) * Vec3::new(1.0, 1.0, side)).to_vec();
                        b.sweep(&line, 0.2, 0.16, Some(Vec3::X), hex(DARK));
                    }
                }
            }
            // stairs from the deck and from floor to floor
            b.stair(Vec3::new(-6.1, 2.36, 3.3), Vec3::new(-8.7, 6.2, 3.3), -9.0);
            b.stair(Vec3::new(-15.3, 6.2, 2.4), Vec3::new(-17.12, 8.9, 2.4), -17.4);
            b.stair(Vec3::new(10.7, 2.5, -3.2), Vec3::new(13.32, 6.7, -3.2), 13.6);
            b.stair(Vec3::new(13.95, 6.7, 1.4), Vec3::new(14.92, 8.8, 1.4), 15.2);
            // the way under the forecastle is shut
            b.block(Vec3::new(13.66, 2.3, -5.3), Vec3::new(13.8, 4.55, 5.3), hex(OAK));
            b.block(Vec3::new(13.58, 2.7, -0.55), Vec3::new(13.68, 4.4, 0.55), hex(IRON));
            // aft: the half deck, and the poop on top of it
            b.castle(hull, (-25.3, -9.0), 0.05, 6.1, 1.15, true, (OAK, RED));
            b.house(&[(-25.4, 2.6), (-24.6, 3.4), (-17.4, 4.6)], (6.2, 8.8), 1.1, true, (OAK, GOLD));
            // fore: the castle hangs over the bow, with a second floor
            b.house(&[(13.6, 5.3), (20.0, 4.5), (28.6, 0.5)], (4.5, 6.6), 0.9, true, (OAK, RED));
            b.house(&[(15.2, 3.9), (20.4, 3.4), (25.4, 1.0)], (6.7, 8.7), 1.1, true, (OAK, GOLD));
            b.block(Vec3::new(-6.6, 2.2, -2.0), Vec3::new(-2.6, 2.75, 2.0), hex(DARK));
            // (her boat stands on deck)
            let mut small = Build::new(fine, false);
            small.hull(&BOAT, |_| OAK);
            let first = b.wood.positions.len() as u32;
            b.wood.positions.extend(small.wood.positions.into_iter().map(|[x, y, z]| [x + 7.0, y + 3.0, z]));
            b.wood.normals.extend(small.wood.normals);
            b.wood.uvs.extend(small.wood.uvs);
            b.wood.colours.extend(small.wood.colours);
            b.wood.indices.extend(small.wood.indices.into_iter().map(|k| k + first));
            b.mast(hull, 1.6, (0.0, 34.0), 0.62, true);
            b.square(Vec3::new(2.4, 29.0, 0.0), (20.0, 21.5), 21.0, BURGUNDY);
            b.mast(hull, 16.6, (8.7, 24.0), 0.34, true);
            b.square(Vec3::new(17.1, 21.4, 0.0), (9.6, 10.6), 10.2, CROSS);
            b.mast(hull, -14.6, (6.1, 24.5), 0.32, true);
            b.lateen(Vec3::new(-8.4, 11.6, 0.0), Vec3::new(-23.4, 27.6, 0.0), Vec3::new(-24.6, 12.4, 1.0), CROSS);
            // the bowsprit
            b.spar(Vec3::new(19.0, 7.6, 0.0), Vec3::new(37.0, 14.6, 0.0), (0.36, 0.16), SPAR);
            b.rope(Vec3::new(16.6, 22.4, 0.0), Vec3::new(36.4, 14.4, 0.0));
            b.rope(Vec3::new(1.6, 32.0, 0.0), Vec3::new(16.6, 22.0, 0.0));
            b.rope(Vec3::new(1.6, 32.0, 0.0), Vec3::new(-14.6, 22.8, 0.0));
            b.streamer(Vec3::new(1.6, 34.2, 0.0), 11.0, BURGUNDY);
            b.streamer(Vec3::new(16.6, 24.2, 0.0), 5.0, FLANDERS);
            b.streamer(Vec3::new(-14.6, 24.7, 0.0), 5.0, FLANDERS);
        }
    }
    b
}

/// A small open boat with its benches, and its oars laid in.
pub(super) fn boat() -> Option<Mesh> {
    let mut b = Build::new(true, false);
    b.hull(&BOAT, |u| if u < 0.7 { TAR } else { OAK });
    for x in [-1.5, 0.0, 1.5] {
        b.block(Vec3::new(x - 0.14, 0.34, -0.84), Vec3::new(x + 0.14, 0.4, 0.84), hex(OAK));
    }
    for side in [-1.0f32, 1.0] {
        b.spar(Vec3::new(-2.2, 0.44, side * 0.3), Vec3::new(1.5, 0.46, side * 0.42), (0.04, 0.035), SPAR);
        b.sweep(&[Vec3::new(1.5, 0.46, side * 0.42), Vec3::new(2.5, 0.5, side * 0.44)], 0.18, 0.04, Some(Vec3::Z), hex(SPAR));
    }
    b.wood.mesh()
}

/// A carrack on the stocks: the keel with its posts, the ribs, and the planks as far as the shipwrights have come.
pub(super) fn stocks() -> Option<Mesh> {
    let hull = &CARRACK;
    let mut b = Build::new(true, false);
    let (from, to) = (hull.at(-1.0, 0.0), hull.at(1.0, 0.0));
    b.sweep(&[from - Vec3::Y * 0.2, to - Vec3::Y * 0.2], 0.5, 0.6, Some(Vec3::Z), hex(DARK));
    for (t, thick) in [(-1.0f32, 0.42), (1.0, 0.42)] {
        let post: Vec<Vec3> = (0..=8).map(|k| {
            let u = k as f32 / 8.0;
            hull.at(t, u) * Vec3::new(1.0, 1.0, 0.0) + Vec3::X * t * 0.12
        }).collect();
        b.sweep(&post, thick, 0.5, Some(Vec3::Z), hex(OAK));
    }
    const RIBS: usize = 30;
    for k in 0..=RIBS {
        let t = -0.94 + 1.88 * k as f32 / RIBS as f32;
        // (at the bow the last ones are not up yet)
        let high = if k + 5 > RIBS { 0.55 } else { 1.0 };
        for side in [-1.0f32, 1.0] {
            let line: Vec<Vec3> = (0..=9).map(|j| (hull.at(t, high * j as f32 / 9.0) - hull.outward(t, high * j as f32 / 9.0) * 0.16) * Vec3::new(1.0, 1.0, side)).collect();
            b.sweep(&line, 0.3, 0.3, Some(Vec3::X), hex(if k % 3 == 0 { DECK } else { OAK }));
        }
        if k % 2 == 0 && high == 1.0 {
            let y = hull.deck_at(t);
            let half = hull.at(t, hull.level(t, y)).z - 0.1;
            let x = hull.at(t, hull.level(t, y)).x;
            b.sweep(&[Vec3::new(x, y, -half), Vec3::new(x, y, half)], 0.28, 0.3, Some(Vec3::X), hex(OAK));
        }
    }
    for side in [-1.0f32, 1.0] {
        for j in 0..hull.strakes {
            let (low, high) = (j as f32 / hull.strakes as f32, (j + 1) as f32 / hull.strakes as f32);
            // (from the keel up, and further at the stern)
            let end = 0.93 - (high - 0.32).max(0.0) * 3.4 - ((j * 5 + usize::from(side > 0.0) * 3) % 4) as f32 * 0.07;
            const STEPS: usize = 18;
            let at = |i: usize| -0.985 + (end + 0.985) * i as f32 / STEPS as f32;
            let tint = hex(OAK) * (0.94 + 0.18 * ((j * 7 + 3) % 5) as f32 / 5.0);
            for i in 0..if end > -0.6 { STEPS } else { 0 } {
                let ends = [(at(i), low), (at(i + 1), low), (at(i + 1), high), (at(i), high)];
                let turned = |v: Vec3| Vec3::new(v.x, v.y, v.z * side);
                let corners = ends.map(|(t, u)| turned(hull.at(t, u)));
                let v = (j % 4) as f32 / PLANKS;
                let uvs = [(0, 0.25), (1, 0.25), (2, 0.0), (3, 0.0)].map(|(k, up): (usize, f32)| Vec2::new(corners[k].x / PLANK_LONG + j as f32 * 0.37, v + up));
                b.wood.quad(corners, ends.map(|(t, u)| turned(hull.outward(t, u))), uvs, tint);
            }
        }
        // (a few long ribbands hold the ribs where there are no planks yet)
        for u in [0.66, 0.84, 0.98] {
            let line: Vec<Vec3> = (0..=14).map(|i| {
                let t = -0.92 + 1.5 * i as f32 / 14.0;
                (hull.at(t, u) + hull.outward(t, u) * 0.06) * Vec3::new(1.0, 1.0, side)
            }).collect();
            b.sweep(&line, 0.12, 0.26, None, hex(DECK));
        }
    }
    b.wood.mesh()
}

impl Kind {
    /// The kind of ship with this number in the rules (voyages.rs).
    pub(super) fn of(hull: u8) -> Option<Self> {
        [Self::Buss, Self::Cog, Self::Caravel, Self::Galley, Self::Carrack].get(usize::from(hull)).copied()
    }
}

/// Where a plank is laid on its rail, to starboard: clear of the shrouds, the stairs and the crew.
pub(super) fn rail(kind: Kind) -> Vec3 {
    let x = match kind {
        // (the frame that carries the oars lies outside the hull)
        Kind::Galley => return Vec3::new(11.9, 1.94, THOLES.y),
        Kind::Cog => 2.3,
        Kind::Buss => -2.6,
        Kind::Caravel | Kind::Carrack => 3.4,
    };
    let hull = kind.hull();
    hull.at(x / (hull.long * 0.5), 1.0).with_x(x)
}

/// How wide a plank is on which one goes aboard.
const PLANK: f32 = 0.86;

/// That plank, a metre long and along x: boards side by side, with laths over them to stand on.
pub(super) fn plank() -> Option<Mesh> {
    let mut b = Build::new(true, false);
    for k in 0..3 {
        let z = -PLANK * 0.5 + k as f32 * PLANK / 3.0;
        b.block(Vec3::new(-0.5, -0.07, z + 0.01), Vec3::new(0.5, 0.0, z + PLANK / 3.0 - 0.01), hex(if k == 1 { DECK } else { OAK }));
    }
    for k in 0..10 {
        let x = -0.45 + k as f32 * 0.1;
        b.block(Vec3::new(x - 0.006, 0.0, -PLANK * 0.46), Vec3::new(x + 0.006, 0.035, PLANK * 0.46), hex(DARK));
    }
    b.wood.mesh()
}

/// Whether this is within the rail, or on a castle above it.
pub(super) fn on_board(kind: Kind, at: Vec3) -> bool {
    let hull = kind.hull();
    let t = (at.x / (hull.long * 0.5)).clamp(-1.0, 1.0);
    at.z.abs() < hull.at(t, 1.0).z - 0.1 || at.y > hull.sheer(t) + 0.4
}

/// How far its bow and stern are from its middle.
pub(super) fn half_long(kind: Kind) -> f32 {
    kind.hull().long * 0.5
}

/// How far the side of a ship is from its middle.
pub(super) fn half_beam(kind: Kind) -> f32 {
    if kind == Kind::Galley { THOLES.y + 0.14 } else { kind.hull().beam * 0.5 }
}

/// A number from 0 to 1 that is always the same for the same two.
fn chance(x: u32, y: u32) -> f32 {
    let n = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77)).wrapping_mul(0xc2b2_ae3d);
    ((n ^ (n >> 15)) & 0xffff) as f32 / 65535.0
}

fn picture(size: u32, repeat: bool, colour: impl Fn(u32, u32) -> Vec3) -> Image {
    let data = (0..size * size).flat_map(|i| {
        let c = colour(i % size, i / size).clamp(Vec3::ZERO, Vec3::splat(255.0));
        [c.x as u8, c.y as u8, c.z as u8, 255]
    }).collect();
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: 1 };
    let mut image = Image::new(extent, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    let mode = if repeat { ImageAddressMode::Repeat } else { ImageAddressMode::ClampToEdge };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: mode, address_mode_v: mode, anisotropy_clamp: 8, ..ImageSamplerDescriptor::linear() });
    mipmapped_at(&mut image, Picture::Colour, size);
    image
}

/// Four planks of weathered wood, light: the ships give them their colour.
pub(super) fn planks() -> Image {
    picture(256, true, |x, y| {
        let (plank, across) = (y / 64, y % 64);
        // (the grain runs along the plank and wanders a little)
        let wander = ((x as f32 * TAU / 256.0 + plank as f32 * 1.7).sin() * 3.0 + across as f32) as u32;
        let grain = 0.82 + 0.13 * chance(wander, plank * 31) + 0.07 * chance(x / 9, wander * 7 + plank);
        let seam = if across < 2 || across > 61 { 0.42 } else if across < 4 { 0.8 } else { 1.0 };
        let butt = (x + plank * 97) % 256;
        let joint = if butt < 2 { 0.5 } else { 1.0 };
        // (wooden nails near the ends and halfway)
        let nail = [10, 138].into_iter().any(|at| [14, 50].into_iter().any(|down| (butt as i32 - at).pow(2) + (across as i32 - down).pow(2) < 6));
        Vec3::new(236.0, 228.0, 214.0) * grain * seam * joint * if nail { 0.62 } else { 1.0 }
    })
}

/// All sails in one picture, each with what is painted on it.
pub(super) fn sails() -> Image {
    // (square, so that it can have its smaller versions: the cells are twice as tall as they are wide)
    picture(1024, false, |x, y| {
        let which = (y / 512 * 4 + x / 256) as usize;
        // (four points in each: the edges of what is painted are smooth)
        let at = |dx: f32, dy: f32| painted(which, Vec2::new(((x % 256) as f32 + dx) / 256.0, ((y % 512) as f32 + dy) / 512.0));
        let colour = (at(0.25, 0.25) + at(0.75, 0.25) + at(0.25, 0.75) + at(0.75, 0.75)) / 4.0;
        colour * (0.9 + 0.1 * chance(x, y / 2))
    })
}

/// A sail at `p`, from its top left corner (0, 0) to its bottom right (1, 1).
fn painted(which: usize, p: Vec2) -> Vec3 {
    let from = p - Vec2::new(0.5, 0.48);
    let canvas = Vec3::new(228.0, 217.0, 190.0);
    let red = Vec3::new(158.0, 40.0, 32.0);
    let gold = Vec3::new(214.0, 164.0, 58.0);
    let mut colour = match which {
        CROSS if from.x.abs() < 0.075 || from.y.abs() < 0.07 => red,
        HANSA if p.y > 0.5 => red,
        BURGUNDY => {
            // two ragged staves across each other
            let staves = [from.x + from.y, from.x - from.y].into_iter().zip([from.x - from.y, from.x + from.y]);
            let ragged = |(aside, along): (f32, f32)| {
                let knot = ((along * 7.0).rem_euclid(1.0) - 0.5).abs() < 0.17;
                let way = if (along * 7.0).floor() as i32 % 2 == 0 { 1.0 } else { -1.0 };
                along.abs() < 0.84 && (aside.abs() < 0.06 || knot && (0.0..0.125).contains(&(aside * way)))
            };
            if staves.into_iter().any(ragged) { red } else { canvas }
        }
        TANNED => Vec3::new(139.0, 78.0, 46.0),
        VENICE => if (p.x * 7.0) as u32 % 2 == 0 { red } else { gold },
        // the cross of the Order of Christ: wide at the ends
        ORDER => {
            let q = p - Vec2::new(0.42, 0.6);
            let arm = |along: f32, aside: f32| along.abs() < 0.17 && aside.abs() < 0.026 + (along.abs() - 0.09).max(0.0) * 0.55;
            if arm(q.x, q.y) || arm(q.y, q.x) { red } else { canvas }
        }
        NETS => {
            let mesh = ((p.x + p.y * 2.0) * 22.0).fract().min(((p.x - p.y * 2.0) * 22.0).rem_euclid(1.0));
            Vec3::new(112.0, 94.0, 68.0) * if mesh < 0.3 { 1.0 } else { 0.45 }
        }
        FLANDERS => if (p.y * 3.0) as u32 == 1 { Vec3::new(38.0, 34.0, 30.0) } else { gold },
        _ => canvas,
    };
    // the cloths it is sewn of, the weave, a row of reefs, and the weather
    let cloths = (p.x * 9.0).fract();
    if cloths < 0.05 {
        colour *= 0.8;
    }
    if (p.y - 0.2).abs() < 0.004 || (p.y - 0.34).abs() < 0.004 {
        colour *= 0.82;
    }
    let stain = (p.x * 9.0).sin() * (p.y * 13.0 + p.x * 4.0).sin() * 0.05;
    colour * (1.0 + stain) * (1.0 - 0.12 * p.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn points(mesh: &Mesh) -> Vec<Vec3> {
        let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no positions") };
        points.iter().map(|&p| Vec3::from(p)).collect()
    }

    #[test]
    fn every_ship_is_whole_and_of_its_size() {
        for kind in KINDS {
            let hull = kind.hull();
            let sizes = [true, false].map(|fine| {
                let ship = build(kind, fine, false).unwrap();
                let wood = points(&ship.wood);
                for mesh in [&ship.wood, &ship.cloth] {
                    let all = points(mesh);
                    assert!(all.iter().all(|p| p.is_finite() && p.length() < 60.0), "{kind:?}");
                    let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!() };
                    assert!(normals.iter().all(|&n| (Vec3::from(n).length() - 1.0).abs() < 1e-3), "{kind:?}");
                }
                let wide = wood.iter().filter(|p| p.y < 1.4).map(|p| p.z.abs()).fold(0.0, f32::max) * 2.0;
                assert!(!fine || (hull.beam * 0.95..hull.beam + 1.6).contains(&wide), "{kind:?} is {wide} wide");
                wood.len()
            });
            assert!(sizes[0] < 60_000 && sizes[1] * 2 < sizes[0], "{kind:?}: {sizes:?} points");
        }
    }

    #[test]
    fn an_oar_reaches_the_water_and_the_hands_of_its_rower() {
        let oar = points(&oar().unwrap());
        let (at, side) = oars().next().unwrap();
        assert_eq!(oars().count(), 36);
        let lowest = oar.iter().map(|p| p.y + at.y).fold(f32::MAX, f32::min);
        assert!((-0.5..0.0).contains(&lowest), "{lowest}");
        let hand = oar.iter().map(|p| p.z).fold(f32::MAX, f32::min) + at.z.abs();
        let rower = Kind::Galley.crew().iter().map(|(at, _)| at.z.abs()).fold(0.0, f32::max);
        assert!((hand - rower).abs() < 0.4 && side.abs() == 1.0, "{hand}");
    }

    #[test]
    fn the_crew_stands_on_board_and_the_deck_is_above_the_swell() {
        for kind in KINDS {
            let hull = kind.hull();
            assert!((0..=20).all(|i| hull.deck_at(i as f32 / 10.0 - 1.0) > 0.8), "{kind:?}");
            for (at, _) in kind.crew() {
                let t = at.x / (hull.long * 0.5);
                assert!(t.abs() < 0.95 && at.y >= hull.deck_at(t), "{kind:?}: {at}");
                assert!(at.z.abs() < hull.at(t, 1.0).z, "{kind:?}: {at} is overboard");
            }
        }
    }
}
