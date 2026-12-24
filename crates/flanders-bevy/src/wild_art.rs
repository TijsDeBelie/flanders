//! The wild places of the map as models (web/src/render/camps.ts): an abbey (kind 0), a ruined
//! castle (1), a bandit camp (2), a lair (3), the Plague Doctor's camp (4), an abandoned
//! mineshaft (5) and a manor site (6). Every piece stands on the ground right under it. The
//! pieces are gathered in layers, one mesh each, shown by what has become of the place.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use bevy::{asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology};

use crate::figure::Geo;

const WOOD: u32 = 0x5a4128;
const DARK_WOOD: u32 = 0x33261a;
const STAKE: u32 = 0x4a3523;
const STONE: u32 = 0x6f6a63;
const PALE_STONE: u32 = 0xb3aa96;
const ROOF: u32 = 0x4d5460;
const BONE: u32 = 0xd8d0b8;
const ASH: u32 = 0x2a2623;
const IRON: u32 = 0x3c3d42;
const GOLD: u32 = 0xe0b030;
const SACKING: u32 = 0xa89268;
const HIDE: u32 = 0x7b5a3c;
const MEAT: u32 = 0x8a3b2a;
const DARK: u32 = 0x0c0a08;
const LEAF: u32 = 0x46602f;
const IVY: u32 = 0x3f5a2c;
const CLOTH: [u32; 4] = [0x7a2f26, 0x6b5a3a, 0x4c5a3a, 0x5a4a40];
const BANNER: u32 = 0x9c2a22;
const OURS: u32 = 0x2f5fa8;
const SOOT: u32 = 0x1c1a18;
const RAIL: u32 = 0x2e2a26;
const SICK: u32 = 0x4a6b34;
const ABBEY_BANNER: u32 = 0xe8e0c8;
const EARTH: u32 = 0x5b4a35;
const SICK_EARTH: u32 = 0x4a4a30;
const PATH: u32 = 0x8a7a5c;

/// How far from its centre each kind of place reaches (for clicking and the ring round it).
pub(crate) const PLACE_RADIUS: [f32; 7] = [11.0, 12.0, 12.0, 9.0, 9.0, 9.0, 12.0];

/// When the pieces of a layer stand there.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub(crate) enum Layer {
    Always,
    /// Tents up and plunder about, while the place is still held.
    Held,
    /// The same tents fallen in, once it is cleared.
    Fallen,
    /// Your garrison's things at a mineshaft.
    Ours,
    /// The planks across the mouth of an abandoned mineshaft.
    Boarded,
    /// Soot and holes while an abbey lies sacked.
    Sacked,
}

const LAYERS: [Layer; 6] = [
    Layer::Always,
    Layer::Held,
    Layer::Fallen,
    Layer::Ours,
    Layer::Boarded,
    Layer::Sacked,
];

/// What has become of a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Fate {
    pub kind: u8,
    pub done: bool,
    pub sacked: bool,
}

impl Layer {
    pub(crate) fn shown(self, fate: Fate) -> bool {
        match self {
            Layer::Always => true,
            Layer::Held => !fate.done,
            Layer::Fallen => fate.done,
            Layer::Ours => fate.done,
            Layer::Boarded => !fate.done,
            Layer::Sacked => fate.sacked,
        }
    }
}

/// A cloth on a pole, turning about it in the wind.
pub(crate) struct Flag {
    pub at: Vec3,
    pub yaw: f32,
    pub hex: u32,
}

impl Flag {
    pub(crate) fn shown(fate: Fate) -> bool {
        match fate.kind {
            0 => !fate.sacked,
            5 => fate.done,
            _ => !fate.done,
        }
    }
}

pub(crate) struct Flame {
    pub at: Vec3,
    pub size: f32,
    /// On the roof of a sacked abbey, not in a hearth.
    pub roof: bool,
}

impl Flame {
    pub(crate) fn shown(&self, fate: Fate) -> bool {
        match (self.roof, fate.kind) {
            (true, _) => fate.sacked,
            (false, 5) => fate.done,
            _ => !fate.done,
        }
    }
}

/// A place's pieces, round its centre on the ground.
pub(crate) struct Model {
    pub layers: Vec<(Layer, Geo)>,
    pub ground: Mesh,
    pub flags: Vec<Flag>,
    pub flames: Vec<Flame>,
    /// Fires burn green at the Plague Doctor's.
    pub sick: bool,
    /// Where people sit round the first fire, and stand on the lookout.
    pub fire: Option<Vec2>,
    pub lookout: Option<Vec2>,
    pub seed: f64,
}

/// The browser's `rand`: a fraction from a seed (in double precision, as there).
pub(crate) fn rand(seed: f64) -> f32 {
    let x = (seed * 127.1 + 311.7).sin() * 43_758.545_3;
    (x - x.floor()) as f32
}

/// The flat faces of the solid whose corners these are.
fn hull(corners: &[Vec3], hex: u32) -> Geo {
    let mut seen: Vec<Vec3> = Vec::new();
    let mut triangles = Vec::new();
    for i in 0..corners.len() {
        for j in i + 1..corners.len() {
            for k in j + 1..corners.len() {
                let (a, b, c) = (corners[i], corners[j], corners[k]);
                let normal = (b - a).cross(c - a).normalize_or_zero();
                if normal == Vec3::ZERO {
                    continue;
                }
                let normal = if normal.dot(a) < 0.0 { -normal } else { normal };
                let far = normal.dot(a);
                if corners.iter().any(|p| normal.dot(*p) > far + 1e-3)
                    || seen.iter().any(|n| n.dot(normal) > 0.9999)
                {
                    continue;
                }
                seen.push(normal);
                let mut face: Vec<Vec3> = corners
                    .iter()
                    .copied()
                    .filter(|p| normal.dot(*p) > far - 1e-3)
                    .collect();
                let u = (face[0] - normal * far).normalize_or(Vec3::X);
                let v = normal.cross(u);
                face.sort_by(|p, q| {
                    let angle = |p: &Vec3| p.dot(v).atan2(p.dot(u));
                    angle(p).total_cmp(&angle(q))
                });
                triangles.extend((1..face.len() - 1).map(|n| [face[0], face[n], face[n + 1]]));
            }
        }
    }
    Geo::triangles(&triangles, hex)
}

/// A boulder: twelve five-sided faces.
fn rock(hex: u32) -> Geo {
    let long = (1.0 + 5.0_f32.sqrt()) / 2.0;
    let short = 1.0 / long;
    let mut corners = Vec::new();
    for a in [-1.0, 1.0] {
        for b in [-1.0, 1.0] {
            corners.extend([
                Vec3::new(a, b, -1.0),
                Vec3::new(a, b, 1.0),
                Vec3::new(0.0, a * short, b * long),
                Vec3::new(a * short, b * long, 0.0),
                Vec3::new(a * long, 0.0, b * short),
            ]);
        }
    }
    let corners: Vec<Vec3> = corners.into_iter().map(Vec3::normalize).collect();
    hull(&corners, hex)
}

/// A shrub: twenty three-sided faces.
fn bush(hex: u32) -> Geo {
    let long = (1.0 + 5.0_f32.sqrt()) / 2.0;
    let mut corners = Vec::new();
    for a in [-1.0, 1.0] {
        for b in [-long, long] {
            corners.extend([
                Vec3::new(a, b, 0.0),
                Vec3::new(0.0, a, b),
                Vec3::new(b, 0.0, a),
            ]);
        }
    }
    let corners: Vec<Vec3> = corners.into_iter().map(Vec3::normalize).collect();
    hull(&corners, hex)
}

/// A unit box standing on the ground.
fn block(hex: u32) -> Geo {
    Geo::boxed(Vec3::ONE, hex, Vec3::Y * 0.5)
}

/// A post of this thickness and height standing on the ground.
fn post(top: f32, bottom: f32, height: f32, sides: u32, hex: u32) -> Geo {
    Geo::cylinder(top, bottom, height, sides, hex).moved(Vec3::Y * height * 0.5)
}

fn pole(hex: u32) -> Geo {
    post(0.12, 0.14, 1.0, 6, hex)
}

fn bar(hex: u32) -> Geo {
    post(0.05, 0.05, 1.0, 4, hex)
}

fn lying(radius: (f32, f32), length: f32, sides: u32, hex: u32) -> Geo {
    Geo::cylinder(radius.0, radius.1, length, sides, hex).turned(Quat::from_rotation_z(FRAC_PI_2))
}

fn skull() -> Geo {
    Geo::sphere(0.4, 6, 5, BONE)
}

fn sack(hex: u32) -> Geo {
    Geo::sphere(0.42, 6, 5, hex)
        .scaled(Vec3::new(1.0, 0.75, 0.85))
        .moved(Vec3::Y * 0.3)
}

fn barrel(hex: u32) -> Geo {
    post(0.38, 0.38, 0.95, 8, hex)
}

/// A roof of two slopes over a unit depth, its ridge along z.
fn gable(hex: u32) -> Geo {
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let (l, r, t) = (at(-1.0, 0.0, 0.5), at(1.0, 0.0, 0.5), at(0.0, 0.8, 0.5));
    let back = Vec3::Z;
    let (bl, br, bt) = (l - back, r - back, t - back);
    Geo::triangles(
        &[
            [l, r, t],
            [br, bl, bt],
            [r, br, bt],
            [r, bt, t],
            [bl, l, t],
            [bl, t, bt],
            [bl, br, r],
            [bl, r, l],
        ],
        hex,
    )
}

/// A ridge tent along x, open at the front (+x).
fn ridge_tent(hex: u32) -> Geo {
    let (back, front, w, h) = (-1.6, 1.6, 1.3, 1.9);
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let (ridge_back, ridge) = (at(back, h, 0.0), at(front, h, 0.0));
    Geo::triangles(
        &[
            [at(front, 0.0, -w), at(back, 0.0, -w), ridge_back],
            [at(front, 0.0, -w), ridge_back, ridge],
            [at(back, 0.0, w), at(front, 0.0, w), ridge],
            [at(back, 0.0, w), ridge, ridge_back],
            [at(back, 0.0, -w), at(back, 0.0, w), ridge_back],
            [at(front, 0.0, -w * 0.35), at(front, 0.0, -w), ridge],
            [at(front, 0.0, w), at(front, 0.0, w * 0.35), ridge],
        ],
        hex,
    )
}

fn doorway() -> Geo {
    Geo::triangles(
        &[[
            Vec3::new(0.0, 0.0, 0.5),
            Vec3::new(0.0, 0.0, -0.5),
            Vec3::new(0.0, 1.35, 0.0),
        ]],
        DARK,
    )
}

fn wheel(hex: u32) -> Geo {
    let on = |k: u32| {
        let (sin, cos) = (k as f32 / 12.0 * TAU).sin_cos();
        Vec3::new(cos, sin, 0.0) * 0.9
    };
    (0..12).fold(Geo::default(), |rim, k| {
        rim.with(Geo::taper(on(k), on(k + 1), 0.08, 0.08, hex))
    })
}

/// How a piece is set down: its height over the ground, size and turn.
#[derive(Clone, Copy)]
struct Set {
    y: f32,
    s: Vec3,
    ry: f32,
    rx: f32,
    rz: f32,
}

const SET: Set = Set {
    y: 0.0,
    s: Vec3::ONE,
    ry: 0.0,
    rx: 0.0,
    rz: 0.0,
};

fn even(size: f32) -> Vec3 {
    Vec3::splat(size)
}

fn size(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

struct Builder<'a> {
    /// The ground's height at a point beside the centre, above the ground at the centre.
    land: &'a dyn Fn(Vec2) -> f32,
    layers: [Geo; LAYERS.len()],
    model: Model,
}

impl Builder<'_> {
    fn rand(&self, step: impl Into<f64>) -> f32 {
        rand(self.model.seed + step.into())
    }

    fn add(&mut self, layer: Layer, piece: Geo) {
        let index = LAYERS.iter().position(|l| *l == layer).unwrap_or(0);
        self.layers[index] = std::mem::take(&mut self.layers[index]).with(piece);
    }

    fn put_in(&mut self, layer: Layer, piece: Geo, x: f32, z: f32, set: Set) {
        let y = set.y + (self.land)(Vec2::new(x, z));
        let turn = Quat::from_euler(EulerRot::YXZ, set.ry, set.rx, set.rz);
        let piece = piece
            .scaled(set.s)
            .turned(turn)
            .moved(Vec3::new(x, y, z))
            .faceted();
        self.add(layer, piece);
    }

    fn put(&mut self, piece: Geo, x: f32, z: f32, set: Set) {
        self.put_in(Layer::Always, piece, x, z, set);
    }

    /// The trampled ground: a disc draped over the land with a ragged, fading edge.
    fn trample(&mut self, radius: f32, hex: u32, stretch: f32) {
        const RINGS: u32 = 6;
        const AROUND: u32 = 36;
        let colour = crate::field_art::colour(hex).to_linear();
        let mut positions = vec![[0.0, (self.land)(Vec2::ZERO) + 0.05, 0.0]];
        let mut colours = vec![[colour.red, colour.green, colour.blue, 0.95]];
        let mut indices = Vec::new();
        for ring in 1..=RINGS {
            let share = ring as f32 / RINGS as f32;
            for k in 0..AROUND {
                let (sin, cos) = (k as f32 / AROUND as f32 * TAU).sin_cos();
                let ragged = 0.85 + 0.35 * self.rand(k);
                let r = radius * share * (1.0 + (ragged - 1.0) * share);
                let at = Vec2::new(cos * r * stretch, sin * r);
                positions.push([at.x, (self.land)(at) + 0.05, at.y]);
                let worn = 0.86 + 0.2 * self.rand(ring * 41 + k * 7);
                let alpha = if ring == RINGS { 0.0 } else { 0.95 - 0.25 * share };
                colours.push([colour.red * worn, colour.green * worn, colour.blue * worn, alpha]);
            }
        }
        for k in 0..AROUND {
            indices.extend([0, 1 + (k + 1) % AROUND, 1 + k]);
        }
        for ring in 0..RINGS - 1 {
            for k in 0..AROUND {
                let next = (k + 1) % AROUND;
                let (a, b) = (1 + ring * AROUND + k, 1 + ring * AROUND + next);
                let (c, d) = (a + AROUND, b + AROUND);
                indices.extend([a, b, c, b, d, c]);
            }
        }
        self.model.ground = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colours)
        .with_inserted_indices(Indices::U32(indices))
        .with_computed_normals();
    }

    /// A ring of stones round logs and ash; a flame while someone keeps it.
    fn fire(&mut self, x: f32, z: f32, spit: bool) {
        for i in 0..8 {
            let a = i as f32 / 8.0 * TAU;
            let set = Set { s: even(0.3), y: 0.1, ry: a, ..SET };
            self.put(rock(STONE), x + a.cos() * 0.95, z + a.sin() * 0.95, set);
        }
        for i in 0..3 {
            let set = Set { y: 0.15 + i as f32 * 0.05, ry: i as f32 * 1.05, s: even(0.8), ..SET };
            self.put(lying((0.14, 0.14), 1.3, 5, DARK_WOOD), x, z, set);
        }
        self.put(rock(ASH), x, z, Set { s: size(0.7, 0.12, 0.7), y: 0.02, ..SET });
        let y = (self.land)(Vec2::new(x, z)) + 0.2;
        self.model.flames.push(Flame { at: Vec3::new(x, y, z), size: 1.0, roof: false });
        self.model.fire.get_or_insert(Vec2::new(x, z));
        if spit {
            for s in [-1.0, 1.0] {
                self.put(pole(WOOD), x + s * 1.3, z, Set { s: size(1.0, 1.6, 1.0), ..SET });
                let fork = Set { y: 1.4, s: size(0.7, 0.4, 0.7), rz: s * 0.5, ..SET };
                self.put(pole(WOOD), x + s * 1.3, z, fork);
            }
            let rod = Set { y: 1.55, s: size(1.2, 3.0, 1.2), rz: -FRAC_PI_2, ..SET };
            self.put(bar(IRON), x - 1.5, z, rod);
            self.put(sack(MEAT), x, z, Set { y: 1.2, s: size(1.5, 0.9, 0.9), ..SET });
        }
    }

    /// Cloth that stands while the place is held and lies in a heap afterwards.
    fn pitched(&mut self, piece: Geo, x: f32, z: f32, set: Set) {
        self.put_in(Layer::Held, piece.clone(), x, z, set);
        let heap = Set { y: set.y - 0.5, s: set.s * size(1.0, 0.3, 1.0), ..set };
        self.put_in(Layer::Fallen, piece, x, z, heap);
    }

    /// The front of a tent of this size facing `ry`, `along` its ridge.
    fn front(x: f32, z: f32, ry: f32, along: f32) -> (f32, f32) {
        (x + ry.cos() * along, z - ry.sin() * along)
    }

    fn tent(&mut self, x: f32, z: f32, i: u32, hex: u32, ry: f32) {
        let s = 0.9 + self.rand(i * 3) * 0.3;
        let set = Set { ry, s: even(s), ..SET };
        self.pitched(ridge_tent(hex), x, z, set);
        let (dx, dz) = Self::front(x, z, ry, 1.58 * s);
        self.pitched(doorway(), dx, dz, set);
        self.ridge_pole(x, z, s, ry);
    }

    fn ridge_pole(&mut self, x: f32, z: f32, s: f32, ry: f32) {
        let (px, pz) = Self::front(x, z, ry, 1.75 * s);
        self.put(pole(WOOD), px, pz, Set { s: size(0.6, 2.1 * s, 0.6), ..SET });
    }

    fn yurt(&mut self, x: f32, z: f32, hex: u32) {
        let wall = Geo::cylinder(2.6, 2.7, 1.5, 9, HIDE);
        self.pitched(wall, x, z, Set { y: 0.75, ..SET });
        self.pitched(Geo::cone(3.0, 1.9, 9, hex), x, z, Set { y: 2.45, ..SET });
        self.put(block(DARK), x + 2.62, z, Set { s: size(0.15, 1.2, 0.9), ..SET });
    }

    fn flag(&mut self, x: f32, z: f32, hex: u32, h: f32) {
        self.put(post(0.1, 0.13, 6.0, 6, WOOD), x, z, Set { s: size(1.0, h, 1.0), ..SET });
        let y = (self.land)(Vec2::new(x, z)) + 6.0 * h - 1.0;
        let yaw = self.rand(0) * 6.28;
        self.model.flags.push(Flag { at: Vec3::new(x, y, z), yaw, hex });
    }

    /// A ring of sharpened stakes leaning out, open at `gap`: two tall posts, a lintel, skulls.
    fn palisade(&mut self, r: f32, gap: f32, gate: bool) {
        let count = (r * TAU / 0.48).round() as u32;
        for i in 0..count {
            let a = i as f32 / count as f32 * TAU;
            let off = (a - gap).abs();
            if off.min(TAU - off) < 0.2 {
                continue;
            }
            let lean = 0.12 + self.rand(i * 5) * 0.08;
            let tall = 0.8 + self.rand(i) * 0.35;
            let stake = post(0.2, 0.22, 2.6, 6, STAKE)
                .with(Geo::cone(0.2, 0.55, 6, WOOD).moved(Vec3::Y * 2.87));
            let set = Set { y: -0.3, s: size(1.0, tall, 1.0), ry: -a, rz: -lean, ..SET };
            self.put(stake, a.cos() * r, a.sin() * r, set);
        }
        if !gate {
            return;
        }
        let (sin, cos) = gap.sin_cos();
        let (gx, gz) = (cos * r, sin * r);
        for s in [-1.0, 1.0] {
            let (x, z) = (gx - sin * s * 1.9, gz + cos * s * 1.9);
            self.put(pole(DARK_WOOD), x, z, Set { y: -0.3, s: size(2.2, 4.4, 2.2), ..SET });
            self.put(skull(), x, z, Set { y: 4.35, s: even(0.55), ..SET });
        }
        let lintel = Set { y: 3.6, s: size(0.4, 0.4, 4.6), ry: -gap, ..SET };
        self.put(block(DARK_WOOD), gx, gz, lintel);
        self.put(skull(), gx, gz, Set { y: 4.25, s: even(0.75), ..SET });
    }

    /// A lookout on four legs with a railing, a ladder and a hide roof.
    fn lookout(&mut self, x: f32, z: f32) {
        self.model.lookout = Some(Vec2::new(x, z));
        for (dx, dz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            self.put(pole(WOOD), x + dx, z + dz, Set { s: size(1.0, 5.0, 1.0), ..SET });
            self.put(pole(WOOD), x + dx, z + dz, Set { y: 5.0, s: size(0.8, 1.6, 0.8), ..SET });
        }
        self.put(block(WOOD), x, z, Set { y: 4.8, s: size(2.6, 0.2, 2.6), ..SET });
        for (dx, dz, ry) in [
            (0.0, -1.25, 0.0),
            (0.0, 1.25, 0.0),
            (-1.25, 0.0, FRAC_PI_2),
            (1.25, 0.0, FRAC_PI_2),
        ] {
            let rail = Set { y: 5.0, s: size(2.6, 0.7, 0.12), ry, ..SET };
            self.put(block(DARK_WOOD), x + dx, z + dz, rail);
        }
        let roof = Set { y: 7.1, s: size(0.85, 0.45, 0.85), ..SET };
        self.put(Geo::cone(2.1, 2.6, 7, HIDE), x, z, roof);
        let ladder = Set { s: size(0.12, 4.9, 0.7), rz: 0.25, ..SET };
        self.put(block(DARK_WOOD), x + 1.5, z, ladder);
    }

    /// Plunder: crates, barrels, sacks and an open chest of gold. Gone once it is taken.
    fn loot(&mut self, x: f32, z: f32) {
        let held = Layer::Held;
        for i in 0..4u32 {
            let set = Set { s: even(0.8), ry: self.rand(i) * 0.6, ..SET };
            let (dx, dz) = ((i % 2) as f32 * 0.9 - 0.4, (i / 2) as f32 * 0.9 - 0.4);
            self.put_in(held, block(WOOD), x + dx, z + dz, set);
        }
        let top = Set { y: 0.8, s: even(0.75), ry: 0.4, ..SET };
        self.put_in(held, block(WOOD), x, z, top);
        for i in 0..3 {
            self.put_in(held, barrel(WOOD), x + 1.6, z - 0.9 + i as f32 * 0.85, SET);
        }
        for i in 0..4u32 {
            let dx = -1.5 + self.rand(i * 3) * 0.6;
            let set = Set { ry: i as f32, ..SET };
            self.put_in(held, sack(SACKING), x + dx, z - 0.8 + i as f32 * 0.6, set);
        }
        let chest = Set { s: size(1.1, 0.6, 0.7), ..SET };
        self.put_in(held, block(DARK_WOOD), x - 0.2, z + 1.5, chest);
        let coin = Set { y: 0.6, s: size(0.9, 0.12, 0.55), ..SET };
        self.put_in(held, block(GOLD), x - 0.2, z + 1.5, coin);
    }

    fn weapon_rack(&mut self, x: f32, z: f32, ry: f32) {
        let (s, c) = ry.sin_cos();
        for k in [-1.1, 1.1] {
            self.put(pole(WOOD), x + c * k, z - s * k, Set { s: size(1.0, 1.5, 1.0), ..SET });
        }
        let rail = Set { y: 1.3, s: size(1.6, 2.4, 1.6), rz: -FRAC_PI_2, ry, ..SET };
        self.put(bar(WOOD), x - c * 1.2, z + s * 1.2, rail);
        for i in 0..5 {
            let t = -0.9 + i as f32 * 0.45;
            let set = Set { s: size(1.0, 2.6, 1.0), rx: -0.3, ry, ..SET };
            let hex = if i % 2 == 1 { IRON } else { WOOD };
            self.put(bar(hex), x + c * t + s * 0.25, z - s * t + c * 0.25, set);
        }
    }

    fn cage(&mut self, x: f32, z: f32) {
        for y in [0.0, 1.9] {
            self.put(block(DARK_WOOD), x, z, Set { y, s: size(1.8, 0.15, 1.8), ..SET });
        }
        for i in 0..16 {
            let t = (i % 4) as f32 / 3.0 * 1.6 - 0.8;
            let (dx, dz) = match i / 4 {
                0 => (t, -0.85),
                1 => (0.85, t),
                2 => (-t, 0.85),
                _ => (-0.85, -t),
            };
            self.put(bar(IRON), x + dx, z + dz, Set { s: size(1.0, 1.95, 1.0), ..SET });
        }
    }

    fn bandits(&mut self, gap: f32) {
        self.trample(10.0, EARTH, 1.0);
        self.palisade(10.0, gap, true);
        self.fire(0.0, 0.0, true);
        for i in 0..4 {
            let a = gap + FRAC_PI_2 + i as f32 * 0.5 + 0.25;
            let set = Set { y: 0.2, ry: -a + FRAC_PI_2, ..SET };
            self.put(lying((0.22, 0.24), 2.2, 6, WOOD), a.cos() * 2.6, a.sin() * 2.6, set);
        }
        // The tents stand round the fire with their doors to it, the way from the gate clear.
        let tents = 4 + (self.rand(0) * 2.0) as u32;
        for i in 0..tents {
            let a = gap + 0.9 + i as f32 / (tents - 1) as f32 * (TAU - 1.8 - 1.4);
            self.tent(a.cos() * 6.3, a.sin() * 6.3, i, CLOTH[i as usize % 4], PI - a);
        }
        let spot = |a: f32, r: f32| (a.cos() * r, a.sin() * r);
        let back = gap + PI;
        let (x, z) = spot(back + 1.1, 5.6);
        self.yurt(x, z, CLOTH[0]);
        let (x, z) = spot(back + 0.55, 4.4);
        self.flag(x, z, BANNER, 1.1);
        let (x, z) = spot(back - 0.35, 5.4);
        self.loot(x, z);
        let (x, z) = spot(gap - 0.55, 7.6);
        self.lookout(x, z);
        let (x, z) = spot(gap + 0.6, 6.4);
        self.weapon_rack(x, z, -(gap + 0.6) + FRAC_PI_2);
        let (x, z) = spot(back - 1.3, 6.6);
        self.cage(x, z);
        // Skulls on poles warn travellers off.
        for i in 0..3u32 {
            let (x, z) = spot(gap + (i as f32 - 1.0) * 0.35, 12.0 + self.rand(i) * 1.5);
            self.put(pole(WOOD), x, z, Set { s: size(0.8, 2.2, 0.8), rz: 0.15, ..SET });
            self.put(skull(), x, z, Set { y: 2.3, s: even(0.55), ..SET });
        }
    }

    fn lair(&mut self) {
        self.trample(9.0, EARTH, 1.0);
        for i in 0..9u32 {
            let a = i as f32 / 9.0 * TAU;
            let r = 4.5 + self.rand(i) * 2.0;
            let n = f64::from(i);
            let s = size(
                2.2 + rand(n) * 1.6,
                1.8 + rand(n + 4.0) * 1.8,
                2.2 + rand(n + 8.0) * 1.6,
            );
            self.put(rock(STONE), a.cos() * r, a.sin() * r, Set { s, y: 0.8, ry: a, ..SET });
        }
        self.put(rock(ASH), 0.0, -1.0, Set { s: size(3.0, 2.2, 2.4), y: 1.0, ..SET });
        self.flag(3.0, 3.0, BANNER, 1.3);
        for i in 0..3 {
            let set = Set { y: 1.1 + i as f32 * 0.9, s: even(1.2 - i as f32 * 0.15), ..SET };
            self.put(skull(), 3.0, 3.0, set);
        }
        self.fire(-3.5, 4.0, false);
        self.fire(4.5, -3.0, false);
        for i in 0..12u32 {
            let a = self.rand(i * 5) * TAU;
            let r = 6.0 + rand(f64::from(i * 9)) * 4.0;
            let set = Set { y: 0.1, ry: a, s: even(0.7), ..SET };
            self.put(lying((0.14, 0.14), 1.3, 5, BONE), a.cos() * r, a.sin() * r, set);
        }
    }

    fn plague(&mut self, gap: f32) {
        self.model.sick = true;
        self.trample(8.5, SICK_EARTH, 1.0);
        for i in 0..4u32 {
            let a = i as f32 / 4.0 * TAU + 0.4;
            self.tent(a.cos() * 4.8, a.sin() * 4.8, i, SICK, PI - a);
        }
        self.fire(0.0, 0.0, false);
        self.palisade(8.0, gap, false);
        self.flag(0.0, 6.6, SICK, 1.1);
        self.cage(-2.5, -2.2);
    }

    /// A stone church with a bell tower, a walled garth, a herb garden and a few graves.
    fn abbey(&mut self, gap: f32) {
        self.trample(11.0, PATH, 1.1);
        let (s, c) = gap.sin_cos();
        let at = move |u: f32, v: f32| (c * u - s * v, s * u + c * v);
        let ry = -gap;
        // The church stands level, on a footing at the lowest corner.
        let base = [(-5.0, -3.0), (5.0, -3.0), (-5.0, 3.0), (5.0, 3.0)]
            .map(|(u, v)| {
                let (x, z) = at(u, v);
                (self.land)(Vec2::new(x, z))
            })
            .into_iter()
            .fold(f32::MAX, f32::min);
        let level = |this: &mut Self, layer, piece, u: f32, v: f32, set: Set| {
            let (x, z) = at(u, v);
            let y = base + set.y - (this.land)(Vec2::new(x, z));
            this.put_in(layer, piece, x, z, Set { y, ..set });
        };
        let on = Layer::Always;
        let nave = Set { y: -0.6, s: size(10.0, 4.6, 4.4), ry, ..SET };
        level(self, on, block(PALE_STONE), 0.0, 0.0, nave);
        let roof = Set { y: 4.0, s: size(2.5, 2.4, 10.2), ry: ry + FRAC_PI_2, ..SET };
        level(self, on, gable(ROOF), 0.0, 0.0, roof);
        let tower = Set { y: -0.6, s: size(3.0, 9.0, 3.0), ry, ..SET };
        level(self, on, block(PALE_STONE), -6.0, 0.0, tower);
        let spire = Geo::cone(1.4, 3.2, 4, ROOF)
            .turned(Quat::from_rotation_y(FRAC_PI_4))
            .moved(Vec3::Y * 1.6);
        let top = Set { y: 8.4, s: size(1.2, 1.3, 1.2), ry, ..SET };
        level(self, on, spire, -6.0, 0.0, top);
        let louvre = Set { y: 6.0, s: size(3.05, 1.1, 0.7), ry, ..SET };
        level(self, on, block(DARK), -6.0, 0.0, louvre);
        for i in -2..=2 {
            for side in [-2.22, 2.22] {
                let window = Set { y: 1.4, s: size(0.45, 1.4, 0.1), ry, ..SET };
                level(self, on, block(DARK), i as f32 * 1.8, side, window);
            }
        }
        let door = Set { y: -0.2, s: size(0.1, 2.4, 1.3), ry, ..SET };
        level(self, on, block(DARK_WOOD), 5.02, 0.0, door);
        // Sacked: burnt holes in the roof, soot on the walls, flames along the ridge.
        let sacked = Layer::Sacked;
        for (u, side) in [(-2.0, 1.0), (2.5, -1.0), (0.5, 1.0)] {
            let hole = Set { y: 4.95, s: size(2.4, 0.12, 1.8), ry, rx: side * 0.67, ..SET };
            level(self, sacked, block(SOOT), u, side * 1.2, hole);
        }
        for side in [-2.24, 2.24] {
            let streak = Set { y: 1.0, s: size(6.0, 3.0, 0.08), ry, ..SET };
            level(self, sacked, block(SOOT), 1.0, side, streak);
        }
        for u in [-3.0, 0.0, 3.0] {
            let (x, z) = at(u, 0.0);
            let at = Vec3::new(x, base + 5.7, z);
            self.model.flames.push(Flame { at, size: 1.8, roof: true });
        }
        // The cloister: a low wall round a garth with a well in the middle.
        for (u, v, long, side) in [(-4.0, 5.65, 6.7, -1.0), (4.0, 5.65, 6.7, 1.0), (0.0, 9.0, 8.0, 0.0)] {
            let (x, z) = at(u, v);
            let across = side == 0.0;
            let s = if across { size(long, 1.6, 0.5) } else { size(0.5, 1.6, long) };
            self.put(block(PALE_STONE), x, z, Set { y: -0.3, s, ry, ..SET });
            if !across {
                let walk = Set { y: 1.3, s: size(1.6, 0.15, long), ry, rz: side * 0.25, ..SET };
                self.put(block(ROOF), x, z, walk);
            }
        }
        let (x, z) = at(0.0, 6.0);
        self.put(barrel(STONE), x, z, Set { s: size(1.3, 0.9, 1.3), ..SET });
        self.put(block(DARK), x, z, Set { y: 0.86, s: size(0.8, 0.05, 0.8), ..SET });
        for i in 0..6 {
            let (x, z) = at(-2.6 + (i % 3) as f32 * 2.6, 4.2 + (i / 3) as f32 * 3.4);
            self.put(bush(LEAF), x, z, Set { s: size(0.7, 0.45, 0.7), y: 0.15, ..SET });
        }
        for i in 0..5u32 {
            let odd = (i % 2) as f32;
            let (x, z) = at(-7.5 + i as f32 * 1.2, -4.6 - odd * 0.6);
            let rz = (self.rand(i) - 0.5) * 0.2;
            let grave = Set { s: size(0.5, 0.8 + odd * 0.25, 0.14), ry, rz, ..SET };
            self.put(block(STONE), x, z, grave);
        }
        let (x, z) = at(7.5, 1.5);
        self.flag(x, z, ABBEY_BANNER, 0.8);
    }

    /// An adit in a rocky knoll with a headframe and a spoil heap: boarded up until an army
    /// claims it, then the garrison camps there.
    fn mineshaft(&mut self, gap: f32) {
        self.trample(8.5, PATH, 1.0);
        let (s, c) = gap.sin_cos();
        let at = move |u: f32, v: f32| (c * u - s * v, s * u + c * v);
        let ry = -gap;
        for i in 0..7u32 {
            let n = f64::from(i);
            let v = (i as f32 - 3.0) * 1.5;
            let u = -3.2 - v.abs() * 0.35 - self.rand(i) * 0.8;
            let (x, z) = at(u, v);
            let s = size(
                2.4 + rand(n) * 0.8,
                2.6 - (i as f32 - 3.0).abs() * 0.45 + rand(n + 2.0) * 0.5,
                2.2,
            );
            self.put(rock(STONE), x, z, Set { s, y: 0.6, ry: gap + rand(n * 3.0), ..SET });
        }
        for i in 0..4u32 {
            let (x, z) = at(-5.6 - rand(f64::from(i)) * 1.5, (i as f32 - 1.5) * 2.2);
            let set = Set { s: size(2.6, 2.4, 2.4), y: 1.2, ry: i as f32, ..SET };
            self.put(rock(STONE), x, z, set);
        }
        let (x, z) = at(-1.9, 0.0);
        self.put(block(DARK), x, z, Set { s: size(0.5, 2.1, 1.9), ry, ..SET });
        for v in [-1.15, 1.15] {
            let (x, z) = at(-1.6, v);
            self.put(block(DARK_WOOD), x, z, Set { s: size(0.4, 2.5, 0.4), ry, ..SET });
        }
        let (x, z) = at(-1.6, 0.0);
        self.put(block(DARK_WOOD), x, z, Set { y: 2.3, s: size(0.5, 0.45, 3.0), ry, ..SET });
        for i in 0..3 {
            let (x, z) = at(-1.35, 0.0);
            let rx = (i as f32 - 1.0) * 0.12;
            let plank = Set { y: 0.5 + i as f32 * 0.6, s: size(0.08, 0.25, 2.2), ry, rx, ..SET };
            self.put_in(Layer::Boarded, block(WOOD), x, z, plank);
        }
        // The headframe: two leaning pairs of legs and a winding wheel.
        for v in [-0.8, 0.8] {
            for lean in [-0.25, 0.25] {
                let (x, z) = at(1.2 + lean * 3.0, -3.4 + v);
                let leg = Set { s: size(0.9, 4.2, 0.9), ry, rz: lean, ..SET };
                self.put(pole(WOOD), x, z, leg);
            }
        }
        let (x, z) = at(1.2, -3.4);
        self.put(wheel(DARK_WOOD), x, z, Set { y: 4.0, ry: ry + FRAC_PI_2, ..SET });
        self.put(bar(WOOD), x, z, Set { y: 0.2, s: size(1.0, 3.8, 1.0), ..SET });
        for i in 0..10u32 {
            let a = self.rand(i * 7) * 1.6 - 0.8;
            let r = 4.0 + rand(f64::from(i)) * 2.0;
            let (x, z) = at(a.cos() * r - 1.0, a.sin() * r + 3.5);
            let s = even(0.35 + rand(f64::from(i + 1)) * 0.5);
            self.put(rock(STONE), x, z, Set { s, y: 0.1, ..SET });
        }
        for v in [-0.45, 0.45] {
            let (x, z) = at(1.2, v);
            self.put(block(RAIL), x, z, Set { s: size(5.5, 0.08, 0.08), ry, ..SET });
        }
        let (x, z) = at(2.4, 0.0);
        self.put(block(WOOD), x, z, Set { y: 0.3, s: size(1.3, 0.6, 1.0), ry, ..SET });
        for (du, dv) in [(-0.4, -0.5), (0.4, -0.5), (-0.4, 0.5), (0.4, 0.5)] {
            let (x, z) = at(2.4 + du, dv);
            let round = Geo::cylinder(0.25, 0.25, 0.1, 8, IRON).turned(Quat::from_rotation_x(FRAC_PI_2));
            self.put(round, x, z, Set { y: 0.25, ry, ..SET });
        }
        let (x, z) = at(2.5, 4.5);
        self.put(block(WOOD), x, z, Set { s: size(2.6, 1.4, 2.2), ry, ..SET });
        self.put(block(DARK_WOOD), x, z, Set { y: 1.4, s: size(2.9, 0.15, 2.5), ry, rz: 0.25, ..SET });
        // The garrison's tent, fire and banner.
        let (x, z) = at(4.6, -1.5);
        let (big, facing) = (0.9 + self.rand(0) * 0.3, gap + PI);
        let set = Set { ry: facing, s: even(big), ..SET };
        self.put_in(Layer::Ours, ridge_tent(CLOTH[1]), x, z, set);
        let (dx, dz) = Self::front(x, z, facing, 1.58 * big);
        self.put_in(Layer::Ours, doorway(), dx, dz, set);
        self.ridge_pole(x, z, big, facing);
        let (x, z) = at(4.2, 1.8);
        self.fire(x, z, false);
        let (x, z) = at(0.2, 2.2);
        self.flag(x, z, OURS, 0.8);
    }

    /// Broken curtain walls on a mound of rubble, two round towers, a fallen gate and a hoard.
    fn castle(&mut self, gap: f32) {
        self.trample(12.0, PATH, 1.0);
        let corners: Vec<Vec2> = (0..6)
            .map(|i| Vec2::from_angle(gap + i as f32 / 6.0 * TAU) * 8.5)
            .collect();
        let turn = |a: Vec2, b: Vec2| -(b.y - a.y).atan2(b.x - a.x);
        for i in 1..6u32 {
            let (a, b) = (corners[i as usize], corners[(i as usize + 1) % 6]);
            // Whole in some places, broken down to the footing in others.
            for k in 0..4u32 {
                if self.rand(i * 3 + k * 11) < 0.18 {
                    continue;
                }
                let at = a.lerp(b, (k as f32 + 0.5) / 4.0);
                let h = 0.6 + self.rand(i * 7 + k).powf(1.6) * 5.2;
                let long = a.distance(b) / 4.0 + 0.05;
                let ry = turn(a, b);
                self.put(block(STONE), at.x, at.y, Set { y: -0.4, s: size(long, h, 1.2), ry, ..SET });
                if h > 3.0 && self.rand(k + i) > 0.4 {
                    let ivy = Set { y: h * 0.35, s: size(long * 0.6, h * 0.5, 1.3), ry, ..SET };
                    self.put(block(IVY), at.x, at.y, ivy);
                }
            }
        }
        for i in [2u32, 4] {
            let at = corners[i as usize];
            let h = if i == 2 { 8.0 } else { 4.2 };
            let tower = post(2.2, 2.5, 1.0, 10, STONE);
            self.put(tower, at.x, at.y, Set { y: -0.4, s: size(1.0, h, 1.0), ..SET });
            for k in 0..5u32 {
                if i == 4 && k < 2 {
                    continue;
                }
                let a = k as f32 / 5.0 * TAU;
                let s = size(0.8, 0.5 + rand(f64::from(k + i)) * 0.9, 0.8);
                let tooth = Set { y: h - 0.4, s, ry: a, ..SET };
                self.put(block(STONE), at.x + a.cos() * 1.9, at.y + a.sin() * 1.9, tooth);
            }
            let slit = Set { y: h * 0.55, s: size(0.35, 0.9, 4.6), ry: -gap + FRAC_PI_2, ..SET };
            self.put(block(DARK), at.x + gap.cos() * 0.2, at.y + gap.sin() * 0.2, slit);
        }
        for t in [0.3, 0.7] {
            let at = corners[0].lerp(corners[1], t);
            let pier = Set { y: -0.3, s: size(1.1, 3.6, 1.4), ry: turn(corners[0], corners[1]), ..SET };
            self.put(block(STONE), at.x, at.y, pier);
        }
        for i in 0..26u32 {
            let a = self.rand(i * 17) * TAU;
            let r = 2.0 + self.rand(i * 5) * 9.0;
            let n = f64::from(i);
            let s = size(
                0.4 + rand(n) * 0.6,
                0.3 + rand(n + 3.0) * 0.4,
                0.4 + rand(n + 7.0) * 0.5,
            );
            self.put(rock(STONE), a.cos() * r, a.sin() * r, Set { s, y: 0.05, ry: a, ..SET });
        }
        for i in 0..5u32 {
            let a = self.rand(i * 29) * TAU;
            let r = 3.0 + rand(f64::from(i * 3)) * 6.0;
            let set = Set { s: size(0.9, 0.6, 0.9), y: 0.2, ..SET };
            self.put(bush(LEAF), a.cos() * r, a.sin() * r, set);
        }
        self.loot(0.0, 0.0);
    }

    /// A manor house on its plots, or a tower house.
    fn manor(&mut self, tower: bool) {
        self.trample(8.0, SICK_EARTH, 1.0);
        let height = if tower { 8.0 } else { 3.8 };
        self.put(block(PALE_STONE), 0.0, 0.0, Set { s: size(6.0, height, 5.0), ..SET });
        if tower {
            self.put(block(STONE), 0.0, 0.0, Set { y: height, s: size(6.5, 0.8, 5.5), ..SET });
            for x in [-2.7, 0.0, 2.7] {
                for z in [-2.2, 2.2] {
                    let tooth = Set { y: height + 0.8, s: size(1.1, 1.2, 1.1), ..SET };
                    self.put(block(PALE_STONE), x, z, tooth);
                }
            }
        } else {
            self.put(gable(ROOF), 0.0, 0.0, Set { y: height, s: size(3.4, 2.0, 5.6), ..SET });
            for x in [-5.0, -4.0, 4.0, 5.0] {
                self.put(block(EARTH), x, 0.0, Set { s: size(0.8, 0.08, 7.0), ..SET });
            }
        }
        self.put(block(DARK_WOOD), 0.0, 2.52, Set { s: size(1.2, 1.9, 0.16), ..SET });
    }
}

/// The model of a place at `at` (map coordinates). `land` gives the height of the ground beside
/// its centre, above the ground at the centre; `status` tells a manor from a tower house.
pub(crate) fn build(kind: u8, at: Vec2, status: u8, land: &dyn Fn(Vec2) -> f32) -> Model {
    let seed = (f64::from(at.x) * 7.0 + f64::from(at.y) * 13.0).floor();
    let mut builder = Builder {
        land,
        layers: Default::default(),
        model: Model {
            layers: Vec::new(),
            ground: Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD),
            flags: Vec::new(),
            flames: Vec::new(),
            sick: false,
            fire: None,
            lookout: None,
            seed,
        },
    };
    let gap = builder.rand(9) * 6.283;
    match kind {
        0 => builder.abbey(gap),
        1 => builder.castle(gap),
        2 => builder.bandits(gap),
        3 => builder.lair(),
        4 => builder.plague(gap),
        5 => builder.mineshaft(gap),
        _ => builder.manor(status == 2),
    }
    let Builder { layers, mut model, .. } = builder;
    model.layers = LAYERS
        .into_iter()
        .zip(layers)
        .filter(|(_, piece)| !piece.raw().3.is_empty())
        .collect();
    model
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers(kind: u8) -> Vec<Layer> {
        let model = build(kind, Vec2::new(120.0, -40.0), 1, &|_| 0.0);
        model.layers.iter().map(|(layer, _)| *layer).collect()
    }

    #[test]
    fn solids_have_their_faces() {
        let faces = |piece: Geo| piece.raw().3.len() / 3;
        assert_eq!(faces(rock(STONE)), 36);
        assert_eq!(faces(bush(LEAF)), 20);
    }

    #[test]
    fn every_kind_stays_on_its_ground_and_changes_with_its_fate() {
        for kind in 0..=6u8 {
            let model = build(kind, Vec2::new(311.0, 87.0), 2, &|_| 0.0);
            for (layer, piece) in &model.layers {
                let (low, high) = piece.bounds();
                let reach = low.xz().abs().max(high.xz().abs()).max_element();
                assert!(reach < PLACE_RADIUS[usize::from(kind)] + 4.0, "{kind} {layer:?}: {reach}");
                // The lair's boulders are sunk 2.5 deep, as in the browser.
                assert!(low.y > -3.0 && high.y < 13.0, "{kind} {layer:?}: {low} {high}");
            }
        }
        assert_eq!(layers(2), [Layer::Always, Layer::Held, Layer::Fallen]);
        assert_eq!(layers(5), [Layer::Always, Layer::Ours, Layer::Boarded]);
        assert_eq!(layers(0), [Layer::Always, Layer::Sacked]);
        let held = Fate { kind: 2, ..default() };
        let cleared = Fate { done: true, ..held };
        assert!(Layer::Held.shown(held) && !Layer::Fallen.shown(held) && Flag::shown(held));
        assert!(!Layer::Held.shown(cleared) && Layer::Fallen.shown(cleared) && !Flag::shown(cleared));
        let shaft = Fate { kind: 5, done: true, sacked: false };
        assert!(Layer::Ours.shown(shaft) && !Layer::Boarded.shown(shaft) && Flag::shown(shaft));
    }

    #[test]
    fn pieces_follow_the_land() {
        let slope = |at: Vec2| at.x * 0.1;
        let flat = build(3, Vec2::ZERO, 0, &|_| 0.0);
        let steep = build(3, Vec2::ZERO, 0, &slope);
        assert!((flat.flames[0].at.y - 0.2).abs() < 1e-5);
        assert!((steep.flames[0].at.y - (0.2 - 0.35)).abs() < 1e-5);
    }
}
