//! What stands along the roads and between the buildings, as in the browser (web/src/render/props.ts
//! and roadplan.ts): the trees, hedges, flowers, benches and lanterns of a road's design, benches
//! and lanterns along the village's paths, barrels, bales, carts and goods by the buildings that
//! use them, and the market square before a grown hall. Lanterns glow at night.

use std::{collections::BTreeMap, f32::consts::PI};

use bevy::{
    camera::visibility::VisibilityRange,
    math::DVec2,
    platform::collections::HashMap,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, poll_once},
};
use game_core::World;

use crate::{
    atmosphere::SceneMotion,
    building_surfaces::{self, BuildingMaterial},
    figure::Geo,
    roads::Line,
    scene::WorldScene,
    session::Session,
    terrain::Ground,
};

const TREES: u8 = 1;
const HEDGES: u8 = 2;
const BENCHES: u8 = 4;
const LANTERNS: u8 = 8;
/// The verge starts here, at the soft edge of the road.
const VERGE: f32 = 1.69;
/// Nothing stands this close to where a road starts or ends.
const CLEAR_ENDS: f64 = 3.6;
/// Nor nearer than this to another road.
const OTHER_ROAD: f32 = VERGE + 0.7;
/// Village benches and lanterns keep this far from each other.
const FURNITURE_GAP: f32 = 15.0;
/// The side of one piece of merged scenery, and how far off it is still drawn.
const TILE: f32 = 48.0;
const SEEN: f32 = 260.0;
const LOOK_AGAIN: f32 = 0.6;

pub(crate) struct RoadsidePlugin;

impl Plugin for RoadsidePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Roadside>()
            .init_resource::<RoadsideArt>()
            .add_systems(Update, (furnish, light).chain());
    }
}

/// What others have to know of it: where the road trees stand (map coordinates; the forest draws
/// them) and where the lanterns hang (scene coordinates).
#[derive(Resource, Default)]
pub(crate) struct Roadside {
    pub trees: Vec<Vec2>,
    pub lanterns: Vec<Vec3>,
    /// The lanterns of the neighbours and of the royal city (lands.rs), and the trees along
    /// their roads.
    pub elsewhere: [(Vec<Vec3>, Vec<Vec2>); 2],
    /// Goes up whenever the trees change.
    pub planted: u32,
}

impl Roadside {
    pub(crate) fn all_lanterns(&self) -> impl Iterator<Item = &Vec3> {
        self.lanterns.iter().chain(self.elsewhere.iter().flat_map(|(lanterns, _)| lanterns))
    }

    pub(crate) fn all_trees(&self) -> impl Iterator<Item = &Vec2> {
        self.trees.iter().chain(self.elsewhere.iter().flat_map(|(_, trees)| trees))
    }

    /// The villages of a group have been furnished anew.
    pub(crate) fn furnished(&mut self, group: usize, lanterns: Vec<Vec3>, trees: Vec<Vec2>) {
        if self.elsewhere[group].1 != trees {
            self.planted += 1;
        }
        self.elsewhere[group] = (lanterns, trees);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Tree,
    Hedge,
    Flowers,
    Bench,
    Lantern,
}

/// One thing beside a road. A bench and a lantern face the road, a hedge and flowers lie along it.
#[derive(Clone, Copy, Debug)]
struct Thing {
    kind: Kind,
    at: Vec2,
    yaw: f32,
    /// A steady 0..1 to vary it by.
    v: f32,
}

fn hash(a: f32, b: f32) -> f32 {
    fine_hash(a.into(), b.into()) as f32
}

fn fine_hash(a: f64, b: f64) -> f64 {
    let x = (a * 127.1 + b * 311.7).sin() * 43758.5453;
    x - x.floor()
}

/// Points kept in a grid, to find those near a place.
struct Near {
    cell: f32,
    grid: HashMap<IVec2, Vec<(Vec2, f32, usize)>>,
}

impl Near {
    fn new(cell: f32) -> Self {
        Self { cell, grid: HashMap::default() }
    }

    fn add(&mut self, at: Vec2, radius: f32, of: usize) {
        let key = (at / self.cell).floor().as_ivec2();
        self.grid.entry(key).or_default().push((at, radius, of));
    }

    /// Whether something within `reach` plus its own radius of `at` satisfies `which`.
    fn any(&self, at: Vec2, reach: f32, which: impl Fn(usize) -> bool) -> bool {
        let key = (at / self.cell).floor().as_ivec2();
        (-1..=1).any(|x| {
            (-1..=1).any(|y| {
                self.grid.get(&(key + IVec2::new(x, y))).is_some_and(|row| {
                    row.iter()
                        .any(|&(p, r, of)| which(of) && p.distance(at) < reach + r)
                })
            })
        })
    }

    /// Takes the place if there is room for something this large.
    fn room(&mut self, at: Vec2, radius: f32) -> bool {
        let free = !self.any(at, radius, |_| true);
        if free {
            self.add(at, radius, 0);
        }
        free
    }
}

/// Everything the designs of the roads call for.
fn plan(lines: &[Line], dry: impl Fn(Vec2) -> bool) -> Vec<Thing> {
    let mut roads = Near::new(6.0);
    for (i, line) in lines.iter().enumerate() {
        for &point in &line.points {
            roads.add(point, 0.0, i);
        }
    }
    let mut taken = Near::new(6.0);
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if line.kind != 1 || line.design == 0 {
            continue;
        }
        // (in the browser's precision: a rounding in the seventh digit moves what stands here)
        let points: Vec<DVec2> = line.points.iter().map(|point| point.as_dvec2()).collect();
        let total: f64 = points.windows(2).map(|leg| leg[0].distance(leg[1])).sum();
        if total < CLEAR_ENDS * 2.0 + 2.0 {
            continue;
        }
        let mut lay = |kind: Kind, gap: f64, phase: f64, both: bool| {
            let (out_from_verge, radius) = match kind {
                Kind::Tree => (2.0, 0.9),
                Kind::Hedge => (0.55, 0.55),
                Kind::Flowers => (0.55, 0.9),
                Kind::Bench => (1.0, 1.0),
                Kind::Lantern => (0.6, 0.5),
            };
            let aside = 1.3 * 1.3 + out_from_verge;
            let (mut along, mut k) = (CLEAR_ENDS + phase, 0);
            while along < total - CLEAR_ENDS {
                let (p, way) = point_along(&points, along);
                let normal = way.perp();
                let sides: &[f64] = match (both, k % 2) {
                    (true, _) => &[1.0, -1.0],
                    (false, 0) => &[-1.0],
                    (false, _) => &[1.0],
                };
                for &side in sides {
                    // trees and lamps are not on a string
                    let loose = if kind == Kind::Hedge { 0.0 } else { gap * 0.18 };
                    let at = p
                        + normal * aside * side
                        + way * (fine_hash(p.x + side, p.y * 1.3) - 0.5) * loose;
                    let place = at.as_vec2();
                    if !dry(place)
                        || roads.any(place, OTHER_ROAD, |other| other != i)
                        || !taken.room(place, radius)
                    {
                        continue;
                    }
                    let yaw = match kind {
                        Kind::Bench | Kind::Lantern => {
                            let to = normal * -side;
                            to.x.atan2(to.y)
                        }
                        Kind::Tree => fine_hash(at.x, at.y) * std::f64::consts::TAU,
                        Kind::Hedge | Kind::Flowers => (-way.y).atan2(way.x),
                    };
                    let v = fine_hash(at.x * 3.1, at.y * 1.7) as f32;
                    out.push(Thing { kind, at: place, yaw: yaw as f32, v });
                }
                along += gap;
                k += 1;
            }
        };
        // the larger things first: the hedge runs on between them
        if line.design & TREES != 0 {
            lay(Kind::Tree, 8.5, 1.5, true);
        }
        if line.design & LANTERNS != 0 {
            lay(Kind::Lantern, 12.5, 5.0, false);
        }
        if line.design & BENCHES != 0 {
            lay(Kind::Bench, 21.0, 9.0, false);
        }
        if line.design & HEDGES != 0 {
            lay(Kind::Flowers, 6.2, 1.0, true);
            lay(Kind::Hedge, 2.1, 0.0, true);
        }
    }
    out
}

fn point_along(points: &[DVec2], mut along: f64) -> (DVec2, DVec2) {
    let mut last = (points[0], DVec2::X);
    for leg in points.windows(2) {
        let length = leg[0].distance(leg[1]);
        if length < 1e-4 {
            continue;
        }
        let way = (leg[1] - leg[0]) / length;
        if along <= length {
            return (leg[0] + way * along, way);
        }
        along -= length;
        last = (leg[1], way);
    }
    last
}

// ---- the models ----------------------------------------------------------------------------------

const WOOD: u32 = 0x8a6a46;
const DARK: u32 = 0x4a3420;
const IRON: u32 = 0x3a3a40;
const HAY: u32 = 0xd6b655;
const SACK: u32 = 0xb39a6c;
const MULE: u32 = 0x8a7868;
const FLOWERS: [u32; 5] = [0xe8546a, 0xf2c94c, 0xf4f0ff, 0xb070e0, 0xff9a3c];
/// Where a lantern's light hangs on its post.
const LIGHT: Vec3 = Vec3::new(0.62, 1.68, 0.0);

/// A model being put together, its foot at the origin.
#[derive(Default)]
struct Kit(Geo);

impl Kit {
    fn add(&mut self, geo: Geo) -> &mut Self {
        self.0 = std::mem::take(&mut self.0).with(geo);
        self
    }

    /// A box standing at this height.
    fn cube(&mut self, size: [f32; 3], hex: u32, at: [f32; 3]) -> &mut Self {
        self.tilted(size, hex, at, [0.0; 3])
    }

    /// The same, turned about its own middle.
    fn tilted(&mut self, size: [f32; 3], hex: u32, at: [f32; 3], turn: [f32; 3]) -> &mut Self {
        let turn = Quat::from_euler(EulerRot::XYZ, turn[0], turn[1], turn[2]);
        self.add(
            Geo::boxed(size.into(), hex, Vec3::ZERO)
                .turned(turn)
                .moved(Vec3::from(at) + Vec3::Y * size[1] * 0.5),
        )
    }

    /// An upright post or drum of this radius at the foot and `top` above.
    fn drum(&mut self, foot: f32, top: f32, high: f32, hex: u32, at: [f32; 3], n: u32) -> &mut Self {
        self.add(Geo::cylinder(top, foot, high, n, hex).moved(Vec3::from(at) + Vec3::Y * high * 0.5))
    }

    fn ball(&mut self, r: f32, hex: u32, at: [f32; 3]) -> &mut Self {
        self.add(Geo::sphere(r, 9, 6, hex).moved(at.into()))
    }

    /// A cart wheel standing upright, its axle along z.
    fn wheel(&mut self, r: f32, at: [f32; 3]) -> &mut Self {
        let turn = Quat::from_rotation_x(PI * 0.5);
        self.add(Geo::cylinder(r, r, 0.09, 14, DARK).turned(turn).moved(at.into()));
        self.add(Geo::cylinder(r * 0.3, r * 0.3, 0.16, 8, 0x2a2018).turned(turn).moved(at.into()))
    }

    fn barrel(&mut self, x: f32, z: f32) -> &mut Self {
        self.drum(0.3, 0.35, 0.4, 0x7a5a38, [x, 0.0, z], 12)
            .drum(0.35, 0.3, 0.4, 0x7a5a38, [x, 0.4, z], 12)
            .drum(0.345, 0.35, 0.06, IRON, [x, 0.2, z], 12)
            .drum(0.35, 0.345, 0.06, IRON, [x, 0.55, z], 12)
    }

    fn crate_(&mut self, x: f32, y: f32, z: f32, s: f32) -> &mut Self {
        self.cube([s, s, s], 0x9a7a4e, [x, y, z])
            .cube([s + 0.04, 0.07, s + 0.04], DARK, [x, y + s * 0.5 - 0.03, z])
    }

    fn mule(&mut self, x: f32) -> &mut Self {
        self.cube([1.15, 0.5, 0.46], MULE, [x, 0.72, 0.0]);
        for dx in [-0.42, 0.4] {
            for dz in [-0.15, 0.15] {
                self.cube([0.11, 0.74, 0.11], MULE, [x + dx, 0.0, dz])
                    .cube([0.13, 0.08, 0.13], 0x2a2018, [x + dx, 0.0, dz]);
            }
        }
        self.tilted([0.5, 0.26, 0.26], MULE, [x + 0.66, 1.07, 0.0], [0.0, 0.0, 0.9])
            .tilted([0.5, 0.22, 0.22], MULE, [x + 0.96, 1.22, 0.0], [0.0, 0.0, -0.5])
            .cube([0.14, 0.16, 0.2], 0xc8b8a0, [x + 1.18, 1.1, 0.0]);
        for dz in [-0.08, 0.08] {
            self.tilted([0.06, 0.34, 0.08], MULE, [x + 0.84, 1.45, dz], [dz * 3.0, 0.0, -0.35]);
        }
        self.cube([0.66, 0.03, 0.54], 0xd8b44a, [x - 0.02, 1.2, 0.0])
            .cube([0.62, 0.05, 0.52], 0x8a2f2a, [x - 0.02, 1.22, 0.0])
            .tilted([0.06, 0.45, 0.06], 0x3a2e24, [x - 0.6, 0.56, 0.0], [0.0, 0.0, -0.35])
    }
}

fn bench() -> Geo {
    let mut k = Kit::default();
    k.cube([1.7, 0.1, 0.5], WOOD, [0.0, 0.5, 0.0])
        .tilted([1.7, 0.45, 0.08], WOOD, [0.0, 0.6, -0.26], [-0.18, 0.0, 0.0]);
    for x in [-0.7, 0.7] {
        k.cube([0.1, 0.5, 0.45], DARK, [x, 0.0, 0.0]);
    }
    k.0
}

/// A post with an arm towards +x; its light is drawn apart.
fn lantern() -> Geo {
    let mut k = Kit::default();
    k.drum(0.07, 0.07, 2.5, DARK, [0.0; 3], 6)
        .cube([0.7, 0.07, 0.07], DARK, [0.3, 2.2, 0.0])
        .cube([0.05, 0.3, 0.05], IRON, [0.62, 1.9, 0.0])
        .cube([0.28, 0.05, 0.28], IRON, [0.62, 1.83, 0.0])
        .cube([0.28, 0.05, 0.28], IRON, [0.62, 1.48, 0.0]);
    for (x, z) in [(-0.12, -0.12), (-0.12, 0.12), (0.12, -0.12), (0.12, 0.12)] {
        k.cube([0.025, 0.32, 0.025], IRON, [0.62 + x, 1.52, z]);
    }
    k.0
}

/// A clipped hedge along x: a dark core in a coat of small leaves, so that it is no plain box.
fn hedge(seed: f32) -> Geo {
    let green = if seed > 0.5 { 0x3c662a } else { 0x45702f };
    let mut core = Kit::default();
    core.cube([2.1, 0.62, 0.5], 0x2c4a20, [0.0, 0.0, 0.0]);
    let half = Vec3::new(1.075, 0.36, 0.3);
    let mut leaves = [Vec::new(), Vec::new(), Vec::new()];
    for i in 0..150 {
        let r = |k: f32| hash(seed * 90.0 + i as f32, k);
        // on the two long sides and the top, a little rounded at the edge
        let (face, across) = match i % 5 {
            0 | 1 => (Vec3::Z, r(1.0)),
            2 | 3 => (Vec3::NEG_Z, r(1.0)),
            _ => (Vec3::Y, r(1.0)),
        };
        let along = (r(2.0) * 2.0 - 1.0) * half.x;
        let at = if face == Vec3::Y {
            Vec3::new(along, 0.7 + r(3.0) * 0.06, (across * 2.0 - 1.0) * half.z * 0.85)
        } else {
            let high = across * 0.7;
            Vec3::new(along, high, face.z * (half.z - 0.09 * (high / 0.7).powi(4)))
        };
        let turn = r(4.0) * PI * 2.0;
        let side = if face == Vec3::Y { Vec3::X } else { Vec3::Y };
        let u = (side * turn.cos() + face.cross(side) * turn.sin() + face * 0.5).normalize();
        let w = face.cross(u).normalize() * 0.055;
        let u = u * 0.1;
        leaves[i % 3].extend([[at + u, at + w, at - u], [at + u, at - u, at - w]]);
    }
    for (some, hex) in leaves.iter().zip([green, 0x55853a, 0x4a7a35]) {
        core.add(Geo::triangles(some, hex));
    }
    core.0
}

/// A bed of flowers with their leaves, along x.
fn flowers(seed: f32, wide: usize) -> Geo {
    let mut k = Kit::default();
    k.cube([1.75, 0.14, 0.7], 0x4a3a28, [0.0; 3]);
    let count = wide * 2 - 1;
    for i in 0..count {
        let r = |j: f32| hash(seed, i as f32 + j);
        let x = -0.72 + (i % wide) as f32 * 1.45 / (wide - 1) as f32;
        let z = -0.18 + (i / wide) as f32 * 0.34 + r(3.0) * 0.08;
        let y = 0.28 + r(9.0) * 0.1;
        let hex = FLOWERS[(hash(seed + 1.0, i as f32) * 5.0) as usize % 5];
        k.cube([0.025, y - 0.1, 0.025], 0x3f7a2e, [x, 0.1, z])
            .add(Geo::sphere(0.09 + r(0.0) * 0.03, 7, 4, hex).scaled(Vec3::new(1.0, 0.6, 1.0)).moved(Vec3::new(x, y, z)));
        k.tilted([0.2, 0.02, 0.07], 0x4c8636, [x + 0.03, 0.17, z], [0.0, r(5.0) * 6.0, 0.5]);
    }
    k.0
}

fn signpost() -> Geo {
    let mut k = Kit::default();
    k.drum(0.09, 0.09, 2.2, DARK, [0.0; 3], 6)
        .tilted([1.0, 0.28, 0.06], WOOD, [0.4, 1.6, 0.1], [0.0, 0.0, 0.05])
        .tilted([0.9, 0.26, 0.06], WOOD, [-0.35, 1.2, -0.1], [0.0, 0.0, -0.06]);
    k.0
}

fn hay_cart() -> Geo {
    let mut k = Kit::default();
    k.cube([1.6, 0.14, 0.9], WOOD, [0.0, 0.5, 0.0])
        .cube([1.6, 0.35, 0.08], WOOD, [0.0, 0.62, 0.42])
        .cube([1.6, 0.35, 0.08], WOOD, [0.0, 0.62, -0.42])
        .cube([0.08, 0.35, 0.9], WOOD, [-0.8, 0.62, 0.0])
        .wheel(0.42, [0.0, 0.42, 0.5])
        .wheel(0.42, [0.0, 0.42, -0.5]);
    for z in [0.25, -0.25] {
        k.tilted([1.6, 0.06, 0.06], DARK, [1.2, 0.5, z], [0.0, 0.0, 0.08]);
    }
    for i in 0..3 {
        k.drum(0.34, 0.32, 0.5, HAY, [-0.45 + i as f32 * 0.45, 0.64, 0.0], 9);
    }
    k.0
}

/// A two-wheeled cart under a hooped cover, loaded with goods, its mule in the shafts at +x.
fn peddler(seed: f32) -> Geo {
    let cover = [0xe8dcc0, 0xd8c9a2, 0xc9b892][(hash(seed, 1.0) * 3.0) as usize % 3];
    let mut k = Kit::default();
    k.cube([1.6, 0.12, 1.0], WOOD, [-0.3, 0.6, 0.0])
        .cube([1.6, 0.3, 0.06], WOOD, [-0.3, 0.72, 0.48])
        .cube([1.6, 0.3, 0.06], WOOD, [-0.3, 0.72, -0.48])
        .cube([0.06, 0.3, 1.0], WOOD, [-1.1, 0.72, 0.0])
        .wheel(0.5, [-0.3, 0.5, 0.58])
        .wheel(0.5, [-0.3, 0.5, -0.58]);
    let arch = |x: f32, r: f32, i: usize| {
        let a = PI * i as f32 / 10.0;
        Vec3::new(x, 1.0 + a.sin() * r, a.cos() * r)
    };
    let cloth: Vec<_> = (0..10)
        .flat_map(|i| {
            let (a, b) = (arch(-1.12, 0.52, i), arch(-0.12, 0.52, i));
            let (c, d) = (arch(-0.12, 0.52, i + 1), arch(-1.12, 0.52, i + 1));
            [[a, c, b], [a, d, c]]
        })
        .collect();
    k.add(Geo::triangles(&cloth, cover));
    for x in [-1.1, -0.15] {
        for i in 0..10 {
            let (a, b) = (arch(x, 0.53, i), arch(x, 0.53, i + 1));
            let turn = Quat::from_rotation_arc(Vec3::Y, (b - a).normalize());
            let hoop = Vec3::new(0.05, a.distance(b) + 0.02, 0.03);
            k.add(Geo::boxed(hoop, DARK, Vec3::ZERO).turned(turn).moved((a + b) * 0.5));
        }
    }
    k.cube([0.4, 0.36, 0.4], 0x9a7a4e, [0.15, 0.72, 0.2])
        .ball(0.2, SACK, [0.18, 0.88, -0.22])
        .ball(0.16, 0x8a5a3a, [0.3, 1.12, 0.18]);
    for z in [-0.36, 0.36] {
        k.tilted([1.7, 0.06, 0.06], DARK, [1.15, 0.71, z], [0.0, 0.0, -0.08]);
    }
    k.mule(2.05);
    k.0
}

/// Goods waiting for the market: crates, sacks, a barrel and a basket of apples.
fn goods(seed: f32) -> Geo {
    let mut k = Kit::default();
    k.crate_(0.0, 0.0, 0.0, 0.6).crate_(0.04, 0.6, 0.02, 0.42);
    for at in [[0.65, 0.1], [0.62, -0.45], [0.95, -0.15]] {
        let sack = Geo::sphere(0.28, 10, 7, SACK).scaled(Vec3::new(1.0, 0.85, 1.0));
        k.add(sack.moved(Vec3::new(at[0], 0.22, at[1])));
    }
    k.barrel(-0.7, 0.35)
        .drum(0.22, 0.29, 0.22, 0x9a7240, [-0.55, 0.0, -0.5], 10);
    for i in 0..7 {
        let r = |j: usize| hash(seed, (i + j) as f32) - 0.5;
        let hex = if r(0) > -0.1 { 0xc8382e } else { 0x9ab83a };
        k.ball(0.08, hex, [-0.55 + r(5) * 0.3, 0.25, -0.5 + r(9) * 0.3]);
    }
    k.0
}

/// A market stall under a striped awning, its counter towards +z.
fn stall(colour: u32) -> Geo {
    let mut k = Kit::default();
    for (x, z) in [(-1.05, -0.6), (1.05, -0.6), (-1.05, 0.6), (1.05, 0.6)] {
        k.cube([0.1, if z < 0.0 { 2.16 } else { 1.86 }, 0.1], DARK, [x, 0.0, z]);
    }
    for i in 0..6 {
        let hex = if i % 2 == 1 { 0xf2ead8 } else { colour };
        k.tilted([0.4, 0.06, 1.75], hex, [i as f32 * 0.4 - 1.0, 2.02, 0.05], [0.2, 0.0, 0.0]);
        k.tilted([0.4, 0.2, 0.03], hex, [i as f32 * 0.4 - 1.0, 1.7, 0.92], [0.0; 3]);
    }
    k.cube([2.1, 0.1, 0.85], WOOD, [0.0, 0.85, 0.05])
        .cube([2.0, 0.85, 0.7], DARK, [0.0, 0.0, 0.05]);
    for i in 0..12 {
        let fruit = [0xd8423a, 0xe8b030, 0x6aa84a][i / 2 % 3];
        k.ball(0.12, fruit, [-0.85 + (i / 2) as f32 * 0.34, 1.05, if i % 2 == 0 { -0.1 } else { 0.18 }]);
    }
    k.0
}

fn yard(two: bool) -> Geo {
    let mut k = Kit::default();
    k.barrel(0.0, 0.0);
    if two {
        k.barrel(0.72, 0.25).crate_(-0.5, 0.0, 0.7, 0.55);
    }
    k.0
}

fn bales() -> Geo {
    let mut k = Kit::default();
    for (x, z) in [(0.0, 0.0), (0.9, 0.3)] {
        k.drum(0.42, 0.42, 0.7, HAY, [x, 0.0, z], 12)
            .drum(0.43, 0.43, 0.04, 0xa88a3c, [x, 0.33, z], 12);
    }
    k.0
}

fn one_crate(size: f32) -> Geo {
    let mut k = Kit::default();
    k.crate_(0.0, 0.0, 0.0, size);
    k.0
}

// ---- where the village's own things stand --------------------------------------------------------

/// A model with its place on the map; a lantern is marked, for its light.
type Placed = (Geo, Vec2, f32, bool);

struct Village<'a> {
    world: &'a World,
    rows: Vec<&'a [f32]>,
    paths: &'a [f32],
    /// The stretches of the roads the player laid: furniture there is the road's own design.
    laid: Vec<[Vec2; 2]>,
}

fn off_segment(at: Vec2, a: Vec2, b: Vec2) -> f32 {
    let way = b - a;
    let t = ((at - a).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
    at.distance(a + way * t)
}

impl Village<'_> {
    fn dry(&self, at: Vec2) -> bool {
        self.world.height_at(at.x, at.y) >= 0.5
    }

    /// Clear of the water, of every building by `margin` and of every path's middle by `path`.
    fn free(&self, at: Vec2, margin: f32, path: f32) -> bool {
        self.dry(at)
            && self.paths.chunks_exact(6).all(|p| {
                off_segment(at, Vec2::new(p[0], p[1]), Vec2::new(p[2], p[3])) >= path
            })
            && self.rows.iter().all(|row| {
                let own = game_core::footprint_of(row[0] as u8, row[1] as u8);
                at.distance(Vec2::new(row[2], row[3])) >= own + margin
            })
    }

    fn furnish(&self) -> Vec<Placed> {
        let mut out = Vec::new();
        let Some(hall) = self.rows.first() else {
            return out;
        };
        let (middle, grown) = (Vec2::new(hall[2], hall[3]), hall[1] as u8);
        let mut taken = Near::new(FURNITURE_GAP);
        // a bench or a lantern now and then along the paths, on either side
        for (s, path) in self.paths.chunks_exact(6).enumerate() {
            let (a, b) = (Vec2::new(path[0], path[1]), Vec2::new(path[2], path[3]));
            let length = a.distance(b);
            if length < 9.0 {
                continue;
            }
            let way = (b - a) / length;
            let normal = way.perp();
            let (mut along, mut k) = (6.5, 0);
            while along < length - 5.0 {
                let side = if hash(s as f32 * 6.0, k as f32) >= 0.5 { 1.0 } else { -1.0 };
                let at = a + way * along + normal * 2.3 * side;
                if self.free(at, 1.2, 1.6)
                    && self.laid.iter().all(|[a, b]| off_segment(at, *a, *b) >= 4.2)
                    && taken.room(at, FURNITURE_GAP * 0.5)
                {
                    let yaw = normal.x.atan2(normal.y);
                    if k % 2 == 0 || at.distance(middle) >= 24.0 {
                        // the seat faces the path
                        out.push((bench(), at, yaw + if side > 0.0 { PI } else { 0.0 }, false));
                    } else {
                        out.push((lantern(), at, yaw + PI * 0.5 * side, true));
                    }
                }
                along += 9.0;
                k += 1;
            }
        }
        for (i, row) in self.rows.iter().enumerate().skip(1) {
            let (kind, tier, at) = (row[0] as u8, row[1] as u8, Vec2::new(row[2], row[3]));
            let reach = game_core::footprint_of(kind, tier);
            let first = hash(at.x, at.y) * std::f32::consts::TAU;
            let mut around = |k: u8, off: f32, make: &dyn Fn() -> Geo| {
                let spot = at + Vec2::from_angle(first + f32::from(k) * 2.1) * (reach + off);
                if self.free(spot, 0.8, 3.0) {
                    out.push((make(), spot, hash(spot.x, spot.y) * std::f32::consts::TAU, false));
                }
            };
            let seed = i as f32;
            match kind {
                4..=14 | 18 => {
                    around(0, 1.2, &|| yard(true));
                    if tier >= 1 {
                        around(1, 1.4, &|| one_crate(0.8));
                    }
                }
                1 => {
                    around(0, 2.2, &bales);
                    if tier >= 1 {
                        around(1, 3.0, &hay_cart);
                    }
                }
                0 if tier >= 1 => around(0, 0.9, &|| flowers(seed, 5)),
                0 | 19 => around(0, 1.0, &|| yard(false)),
                16 => around(0, 1.0, &|| one_crate(0.5)),
                28 => {
                    around(0, 1.4, &|| goods(seed));
                    if tier >= 1 {
                        around(1, 3.4, &|| peddler(seed));
                    }
                }
                _ => {}
            }
        }
        if grown == 0 {
            return out;
        }
        // the market square before a grown hall, with lamp posts at the corners
        let spot = |spots: &[[f32; 2]], margin: f32, path: f32| {
            spots
                .iter()
                .map(|&off| middle + Vec2::from(off))
                .find(|&at| self.free(at, margin, path))
        };
        for (dx, colour) in [(-9.5, 0xb8403a), (9.5, 0x3a6ab8)] {
            let spots = [
                [dx, -5.5],
                [dx * 1.25, -7.0],
                [dx * 0.8, -9.0],
                [dx * 1.3, -3.5],
                [dx, -11.5],
                [dx * 1.5, -9.5],
            ];
            if let Some(at) = spot(&spots, 1.2, 4.2) {
                out.push((stall(colour), at, PI, false));
            }
        }
        for corner in [[-8.0, 8.0], [8.0, 8.0], [-8.0, -8.0], [8.0, -8.0]] {
            let corner = Vec2::from(corner);
            if self.dry(middle + corner) {
                out.push((lantern(), middle + corner, corner.x.atan2(corner.y), true));
            }
        }
        out.push((signpost(), middle + Vec2::new(7.5, 8.8), 0.6, false));
        if grown >= 2 {
            let cart = [[-4.0, -10.0], [4.0, -10.5], [-12.0, 1.0], [12.0, 1.0]];
            if let Some(at) = spot(&cart, 2.2, 3.4) {
                let yaw = hash(middle.x, middle.y) * std::f32::consts::TAU;
                out.push((peddler(7.0), at, yaw, false));
            }
            let pile = [[-6.5, 8.5], [6.5, -8.8], [-9.5, -2.0]];
            if let Some(at) = spot(&pile, 1.2, 3.0) {
                out.push((goods(3.0), at, 0.4, false));
            }
        }
        out
    }
}

/// All that stands along the roads and between the buildings of one village, ready to be shown.
#[derive(Default)]
pub(crate) struct Furniture {
    /// Merged by tile; those marked are the lanterns' flames.
    pub meshes: Vec<(Mesh, bool)>,
    /// Where the lanterns hang (scene coordinates).
    pub lanterns: Vec<Vec3>,
    /// Where the road trees stand (map coordinates).
    pub trees: Vec<Vec2>,
}

impl Furniture {
    pub(crate) fn of(world: &World, ground: &Ground) -> Self {
        let origin = ground.origin();
        let (flat, paths) = (world.buildings_flat(), world.roads_flat());
        let mut lines = crate::roads::whole_roads(&world.road_lines_flat(), origin);
        for point in lines.iter_mut().flat_map(|line| &mut line.points) {
            *point += origin;
        }
        let village = Village {
            world,
            rows: flat.chunks_exact(10).collect(),
            paths: &paths,
            laid: lines
                .iter()
                .filter(|line| line.kind == 1)
                .flat_map(|line| line.points.windows(2).map(|leg| [leg[0], leg[1]]))
                .collect(),
        };
        let mut placed = village.furnish();
        let mut made = Self::default();
        for thing in plan(&lines, |at| village.dry(at)) {
            let (geo, yaw) = match thing.kind {
                Kind::Tree => {
                    made.trees.push(thing.at);
                    continue;
                }
                Kind::Hedge => (hedge(thing.v), thing.yaw),
                Kind::Flowers => (flowers((thing.v * 1000.0).floor(), 6), thing.yaw),
                Kind::Bench => (bench(), thing.yaw),
                // its arm, +x, reaches over the road
                Kind::Lantern => (lantern(), thing.yaw - PI * 0.5),
            };
            placed.push((geo, thing.at, yaw, thing.kind == Kind::Lantern));
        }
        let mut tiles: BTreeMap<(i32, i32), [Geo; 2]> = BTreeMap::new();
        for (geo, at, yaw, lamp) in placed {
            let local = at - origin;
            let Some(y) = ground.height_afar(local) else {
                continue;
            };
            let key = (local / TILE).floor().as_ivec2();
            let foot = Vec3::new(local.x, y, local.y);
            let turn = Quat::from_rotation_y(yaw);
            let tile = tiles.entry((key.x, key.y)).or_default();
            let mut put = |k: usize, geo: Geo| {
                tile[k] = std::mem::take(&mut tile[k]).with(geo.turned(turn).moved(foot));
            };
            put(0, geo);
            if lamp {
                put(1, Geo::boxed(Vec3::new(0.2, 0.28, 0.2), 0xffffff, LIGHT));
                made.lanterns.push(foot + turn * LIGHT);
            }
        }
        for [things, lights] in tiles.into_values() {
            for (geo, lights) in [(things, false), (lights, true)] {
                if !geo.raw().0.is_empty() {
                    made.meshes.push((geo.mesh(), lights));
                }
            }
        }
        made
    }
}

/// What the scenery is made of, and the lanterns' flames.
#[derive(Resource, Default)]
pub(crate) struct RoadsideArt(Option<(Handle<BuildingMaterial>, Handle<StandardMaterial>)>);

impl RoadsideArt {
    pub(crate) fn ready(&self) -> bool {
        self.0.is_some()
    }

    /// Shows one mesh of a village's furniture.
    pub(crate) fn show(
        &self,
        (mesh, lights): (Mesh, bool),
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) -> Option<Entity> {
        let (things, flames) = self.0.as_ref()?;
        let range = VisibilityRange {
            start_margin: 0.0..0.0,
            end_margin: SEEN..SEEN,
            use_aabb: true,
        };
        let mut shown = commands.spawn((Mesh3d(meshes.add(mesh)), range));
        if lights {
            shown.insert((MeshMaterial3d(flames.clone()), bevy::light::NotShadowCaster));
        } else {
            shown.insert(MeshMaterial3d(things.clone()));
        }
        Some(shown.id())
    }
}

#[derive(Default)]
struct Shown {
    checked: f32,
    seen: Vec<u32>,
    entities: Vec<Entity>,
    /// It is worked out on another thread: with a big village that takes longer than a frame.
    making: Option<Task<Furniture>>,
}

fn furnish(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    motion: Res<SceneMotion>,
    time: Res<Time>,
    mut roadside: ResMut<Roadside>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<BuildingMaterial>>,
    mut glows: ResMut<Assets<StandardMaterial>>,
    mut shown: Local<Shown>,
    mut art: ResMut<RoadsideArt>,
) {
    if let Some(made) = shown.making.as_mut().and_then(|making| block_on(poll_once(making))) {
        shown.making = None;
        if roadside.trees != made.trees {
            roadside.trees = made.trees;
            roadside.planted += 1;
        }
        roadside.lanterns = made.lanterns;
        for entity in shown.entities.drain(..) {
            commands.entity(entity).despawn();
        }
        for mesh in made.meshes {
            shown.entities.extend(art.show(mesh, &mut commands, &mut meshes));
        }
    }
    if shown.making.is_some() {
        return;
    }
    shown.checked -= time.delta_secs();
    let Some(session) = session.filter(|_| shown.checked <= 0.0) else {
        return;
    };
    shown.checked = LOOK_AGAIN;
    let world = session.world();
    let mut seen = vec![world.terrain_version()];
    for row in world.buildings_flat().chunks_exact(10) {
        seen.extend(row[..4].iter().map(|v| v.to_bits()));
    }
    let (lines, paths) = (world.road_lines_flat(), world.roads_flat());
    seen.extend(lines.iter().chain(&paths).map(|v| v.to_bits()));
    if seen == shown.seen {
        return;
    }
    shown.seen = seen;
    let ground = scene.ground();
    if !art.ready() {
        let base = StandardMaterial {
            perceptual_roughness: 0.9,
            double_sided: true,
            cull_mode: None,
            ..default()
        };
        let things = materials.add(building_surfaces::material(base, ground.origin(), &motion));
        let flames = glows.add(StandardMaterial {
            base_color: Color::srgb_u8(0xff, 0xd0, 0x70),
            emissive: lantern_glow(0.0),
            ..default()
        });
        art.0 = Some((things, flames));
    }
    let (world, ground) = (world.clone(), ground.sketch());
    shown.making = Some(AsyncComputeTaskPool::get().spawn(async move { Furniture::of(&world, &ground) }));
}

fn lantern_glow(night: f32) -> LinearRgba {
    LinearRgba::new(1.0, 0.352, 0.03, 1.0) * (0.5 + 2.9 * night)
}

/// Lanterns burn brighter as it gets dark.
fn light(
    motion: Res<SceneMotion>,
    art: Res<RoadsideArt>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut last: Local<Option<f32>>,
) {
    let night = motion.night();
    if last.is_some_and(|last| (last - night).abs() < 0.02) && !art.is_changed() {
        return;
    }
    if let Some(mut material) = art.0.as_ref().and_then(|(_, flames)| materials.get_mut(flames)) {
        material.emissive = lantern_glow(night);
        *last = Some(night);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn road(design: u8, points: &[[f32; 2]]) -> Line {
        Line {
            kind: 1,
            birth: 0.0,
            tier: 1.0,
            design,
            points: points.iter().map(|&p| p.into()).collect(),
        }
    }

    #[test]
    fn a_road_gets_what_its_design_pays_for() {
        let count = |things: &[Thing], kind| things.iter().filter(|t| t.kind == kind).count();
        let all = plan(&[road(15, &[[0.0, 0.0], [60.0, 0.0]])], |_| true);
        // what the browser's planRoadProps gives for the same road
        assert_eq!(count(&all, Kind::Tree), 14);
        assert_eq!(count(&all, Kind::Lantern), 4);
        assert_eq!(count(&all, Kind::Bench), 1);
        assert_eq!(count(&all, Kind::Flowers), 13);
        assert_eq!(count(&all, Kind::Hedge), 27);
        let bed = all.iter().rfind(|t| t.kind == Kind::Flowers && t.at.y > 0.0).unwrap();
        assert!((bed.at.x - 54.60).abs() < 0.01, "{bed:?}");
        for thing in &all {
            assert!(thing.at.y.abs() > VERGE, "{thing:?} stands on the road");
            assert!((CLEAR_ENDS - 1.0..=61.0 - CLEAR_ENDS).contains(&f64::from(thing.at.x)));
        }
        let bench = all.iter().find(|t| t.kind == Kind::Bench).unwrap();
        let looks = Vec2::new(bench.yaw.sin(), bench.yaw.cos());
        assert!(looks.y * bench.at.y < 0.0, "a bench looks at the road");
        assert!(plan(&[road(0, &[[0.0, 0.0], [60.0, 0.0]])], |_| true).is_empty());
        assert!(plan(&[road(15, &[[0.0, 0.0], [60.0, 0.0]])], |_| false).is_empty());
    }

    #[test]
    fn nothing_stands_on_a_crossing_road() {
        let lines = [
            road(3, &[[0.0, 0.0], [60.0, 0.0]]),
            road(0, &[[30.0, -20.0], [30.0, -10.0], [30.0, -4.0], [30.0, -2.0], [30.0, 0.0]]),
        ];
        let near = |t: &Thing| t.at.distance(Vec2::new(30.0, -2.0)) < OTHER_ROAD;
        assert!(!plan(&lines, |_| true).iter().any(near));
        assert!(plan(&lines[..1], |_| true).iter().any(near));
    }

    #[test]
    fn every_model_stands_on_the_ground() {
        for (name, geo) in [
            ("bench", bench()),
            ("lantern", lantern()),
            ("hedge", hedge(0.3)),
            ("flowers", flowers(4.0, 6)),
            ("signpost", signpost()),
            ("hay cart", hay_cart()),
            ("peddler", peddler(2.0)),
            ("goods", goods(2.0)),
            ("stall", stall(0xb8403a)),
            ("yard", yard(true)),
            ("bales", bales()),
        ] {
            let (low, high) = geo.bounds();
            assert!(low.y.abs() < 0.08, "{name} starts at {}", low.y);
            assert!(high.y > 0.3 && high.y < 3.0, "{name} is {} high", high.y);
        }
    }
}
