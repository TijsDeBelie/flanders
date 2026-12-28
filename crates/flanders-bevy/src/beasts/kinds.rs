//! What every kind of animal looks like: its bones and what lies over them, in metres, the head towards +z.

use bevy::prelude::*;

use super::shape::{Eye, Lump, Shape, Skin, Uneven, ball, bar, eye, hair, leaf, lips, on, pile, skin, smooth};

// the joints
pub(crate) const TRUNK: usize = 0;
pub(crate) const CHEST: usize = 1;
pub(crate) const RUMP: usize = 2;
pub(crate) const NECK: usize = 3;
pub(crate) const NAPE: usize = 4;
pub(crate) const HEAD: usize = 5;
pub(crate) const TAIL: usize = 6;
pub(crate) const TIP: usize = 7;
pub(crate) const EARS: usize = 8;
/// Four for each leg: front left, front right, hind left, hind right. A bird's wings are its front legs.
pub(crate) const LEGS: usize = 10;
pub(crate) const JOINTS: usize = LEGS + 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub(crate) enum Kind {
    Deer,
    Boar,
    Rabbit,
    Wolf,
    Sheep,
    Cow,
    Chicken,
    Pig,
    Dog,
    Cat,
    Horse,
}

pub(crate) const KINDS: [Kind; 11] = [
    Kind::Deer,
    Kind::Boar,
    Kind::Rabbit,
    Kind::Wolf,
    Kind::Sheep,
    Kind::Cow,
    Kind::Chicken,
    Kind::Pig,
    Kind::Dog,
    Kind::Cat,
    Kind::Horse,
];

/// The bones of a leg on the left: where it turns at the top, the elbow or the stifle, the wrist or the hock, the
/// ankle, and where it stands.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Leg {
    pub at: [Vec3; 5],
    /// How much the second, the third and the fourth bone fold when the leg is drawn up.
    pub folds: [f32; 2],
    /// How much it folds when it is straight and when it is drawn up, and how far the ankle is from its top then.
    pub straight: [f32; 2],
    pub drawn: [f32; 2],
}

impl Leg {
    pub(crate) fn new(at: [Vec3; 5], folds: [f32; 2]) -> Self {
        let mut leg = Self { at, folds, straight: [0.0; 2], drawn: [0.0; 2] };
        let far = |much: f32| leg.folded(much).0.length();
        let best = |from: f32, to: f32, longer: f32| {
            (0..=60)
                .map(|i| from + (to - from) * i as f32 / 60.0)
                .map(|much| [much, far(much)])
                .max_by(|a, b| (a[1] * longer).total_cmp(&(b[1] * longer)))
                .unwrap_or_default()
        };
        let (straight, drawn) = (best(-0.6, 0.3, 1.0), best(0.3, 2.2, -1.0));
        (leg.straight, leg.drawn) = (straight, drawn);
        leg
    }

    /// Where the ankle is, seen from the top, when it folds this much, and how the second and third bone turn then.
    pub(crate) fn folded(&self, much: f32) -> (Vec3, f32, f32) {
        let [a, b, c] = [0, 1, 2].map(|k| self.at[k + 1] - self.at[k]);
        let (first, second) = (self.folds[0] * much, (self.folds[0] + self.folds[1]) * much);
        (a + Quat::from_rotation_x(first) * b + Quat::from_rotation_x(second) * c, first, second)
    }
}

/// How an animal is made and how it can move.
#[derive(Clone, Debug)]
pub(crate) struct Bones {
    pub joints: [Vec3; JOINTS],
    pub fore: Leg,
    pub hind: Leg,
    /// Its lips.
    pub mouth: Vec3,
    /// How long its legs are, which sets its steps.
    pub height: f32,
}

impl Bones {
    /// Where the neck starts.
    pub(crate) fn neck(&self) -> Vec3 {
        self.joints[NECK]
    }

    /// The leg with this number, on its own side.
    pub(crate) fn leg(&self, k: usize) -> Leg {
        let mut leg = if k < 2 { self.fore } else { self.hind };
        if k % 2 == 1 {
            for at in &mut leg.at {
                at.x = -at.x;
            }
        }
        leg
    }
}

/// What an animal is sculpted from.
struct Clay {
    lumps: Vec<Lump>,
    flows: f32,
    uneven: Option<Uneven>,
}

type Side = [f32; 2];

fn mid([y, z]: Side) -> Vec3 {
    Vec3::new(0.0, y, z)
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub(crate) fn hex(rgb: u32) -> Vec3 {
    let part = |shift: u32| {
        let c = (rgb >> shift & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    Vec3::new(part(16), part(8), part(0))
}

/// The joint of the same limb on the other side.
fn opposite(joint: usize) -> usize {
    match joint {
        EARS => EARS + 1,
        joint if joint >= LEGS => joint + 4,
        joint => joint,
    }
}

impl Clay {
    fn new(flows: f32) -> Self {
        Self { lumps: Vec::new(), flows, uneven: None }
    }

    /// On the middle line.
    fn mid(&mut self, joint: usize, a: Side, ra: f32, b: Side, rb: f32, wide: f32) {
        self.lumps.push(Lump { joint: joint as u8, a: mid(a), b: mid(b), ra, rb, wide, flows: self.flows });
    }

    /// The same on both sides.
    fn pair(&mut self, joint: usize, a: Vec3, ra: f32, b: Vec3, rb: f32, wide: f32, flows: f32) {
        for (joint, side) in [(joint, 1.0), (opposite(joint), -1.0)] {
            let on = |p: Vec3| Vec3::new(p.x * side, p.y, p.z);
            let flows = self.flows * flows;
            self.lumps.push(Lump { joint: joint as u8, a: on(a), b: on(b), ra, rb, wide, flows });
        }
    }

    /// The four bones of a leg with these thicknesses at their ends, thinner halfway the shin.
    fn leg(&mut self, first: usize, leg: &Leg, r: [f32; 5], shin: f32) {
        let at = leg.at;
        self.pair(first, at[0], r[0], at[1], r[1], 0.72, 1.0);
        self.pair(first + 1, at[1], r[1], at[2], r[2], 0.86, 0.5);
        let half = at[2].lerp(at[3], 0.45);
        self.pair(first + 2, at[2], r[2], half, shin, 0.86, 0.22);
        self.pair(first + 2, half, shin, at[3], r[3], 0.9, 0.12);
        self.pair(first + 3, at[3], r[3], at[4] + Vec3::Y * r[4], r[4], 0.95, 0.15);
    }
}

/// A soft step from nothing to all.
fn rise(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn chance(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ h >> 13).wrapping_mul(0x5bd1_e995);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

/// Clouds between nothing and one, about as large as one.
fn clouds(p: Vec3) -> f32 {
    let base = p.floor();
    let f = p - base;
    let f = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let b = base.as_ivec3();
    let mut all = 0.0;
    for k in 0..8 {
        let (x, y, z) = (k & 1, k >> 1 & 1, k >> 2 & 1);
        let w = |bit: i32, f: f32| if bit == 1 { f } else { 1.0 - f };
        all += chance(b.x + x, b.y + y, b.z + z) * w(x, f.x) * w(y, f.y) * w(z, f.z);
    }
    all
}

/// One animal: its bones, and how it looks close by, less close and far away, for each of its coats.
pub(crate) struct Made {
    pub bones: Bones,
    /// By coat, then by level.
    pub skins: Vec<Vec<Skin>>,
    /// Where its left eye is, about, and how large.
    pub eye: (Vec3, f32),
}

/// How many triangles the skin has at each level, without horns and the like.
pub(crate) const LEVELS: usize = 3;

type Paint = Box<dyn Fn(Vec3, Vec3, usize) -> Vec3 + Send + Sync>;

/// An animal before its skin is made.
struct Model {
    bones: Bones,
    clay: Clay,
    /// The size of what is seen first of it.
    cell: f32,
    most: [usize; LEVELS],
    /// The colour of a place, by its coat.
    paint: Paint,
    eyes: Eyes,
    /// What is hard, by level and coat, upon this shape.
    hard: Box<dyn Fn(usize, usize, &Shape) -> Vec<Skin> + Send + Sync>,
    coats: usize,
}

fn joints(
    trunk: Side,
    chest: Side,
    rump: Side,
    [neck, nape, head]: [Side; 3],
    [tail, tip]: [Side; 2],
    ear: Vec3,
    fore: &Leg,
    hind: &Leg,
) -> [Vec3; JOINTS] {
    let mut all = [Vec3::ZERO; JOINTS];
    for (joint, at) in [
        (TRUNK, trunk),
        (CHEST, chest),
        (RUMP, rump),
        (NECK, neck),
        (NAPE, nape),
        (HEAD, head),
        (TAIL, tail),
        (TIP, tip),
    ] {
        all[joint] = mid(at);
    }
    for (side, sign) in [(0, 1.0), (1, -1.0)] {
        let on = |p: Vec3| Vec3::new(p.x * sign, p.y, p.z);
        all[EARS + side] = on(ear);
        for (pair, leg) in [(0, fore), (2, hind)] {
            for k in 0..4 {
                all[LEGS + (pair + side) * 4 + k] = on(leg.at[k]);
            }
        }
    }
    all
}

const BLACK: u32 = 0x17120e;

/// Where the left eye is, about, which way it looks, how large it is, and the colour of the iris by coat.
struct Eyes {
    near: Vec3,
    looks: Vec3,
    r: f32,
    iris: &'static [u32],
    pupil: [f32; 2],
    open: [f32; 2],
    slant: f32,
}

/// The pupil lies down in who has to watch the whole field round them, is round in who hunts, and a slit in a cat.
const LIES: [f32; 2] = [0.72, 0.34];
const ROUND: [f32; 2] = [0.42, 0.42];
const SLIT: [f32; 2] = [0.13, 0.80];

impl Eyes {
    fn skins(&self, shape: &Shape, coat: usize, fine: bool, paint: &Paint) -> Vec<Skin> {
        let kind = Eye {
            iris: hex(self.iris[coat.min(self.iris.len() - 1)]),
            rim: hex(0x1a1310),
            pupil: self.pupil,
            open: self.open,
            slant: self.slant,
        };
        mirrored(|s, _| {
            let (at, out) = on(shape, at_side(self.near, s), self.r * 0.3);
            let round = paint(at, out, coat);
            vec![eye(HEAD as u8, at, at_side(self.looks, s).normalize() + out * 0.35, self.r, &kind, round, fine)]
        })
    }
}

fn mirrored(f: impl Fn(f32, usize) -> Vec<Skin>) -> Vec<Skin> {
    let mut all = f(1.0, 0);
    all.extend(f(-1.0, 1));
    all
}

fn at_side(p: Vec3, side: f32) -> Vec3 {
    Vec3::new(p.x * side, p.y, p.z)
}

/// Hooves, cloven or whole, under all four feet.
fn hooves(bones: &Bones, r: f32, cloven: bool, colour: u32, level: usize) -> Vec<Skin> {
    let mut all = Vec::new();
    for k in 0..4 {
        let leg = bones.leg(k);
        let (joint, foot) = ((LEGS + k * 4 + 3) as u8, leg.at[4]);
        let lean = (leg.at[3] - foot) * v(1.0, 0.0, 1.0);
        let sides = [10, 6, 5][level];
        let high = r * 1.25;
        let toes: &[f32] = if cloven && level < 2 { &[-0.5, 0.5] } else { &[0.0] };
        for toe in toes {
            let wide = if toes.len() == 2 { 0.53 } else { 0.95 };
            let at = foot + Vec3::X * *toe * r;
            let size = Vec2::new(wide, 1.12) * r;
            let rings = [
                (at + v(0.0, 0.0, r * 0.12), size * 1.06),
                (at + Vec3::Y * high * 0.55 + lean * 0.12, size * 0.98),
                (at + Vec3::Y * high + lean * 0.30, size * 0.86),
            ];
            all.push(pile(joint, &rings, sides, [hex(colour) * 0.8, hex(colour)]));
        }
    }
    all
}

/// Toes in a row under all four feet.
fn paws(bones: &Bones, r: f32, colour: Vec3, level: usize) -> Vec<Skin> {
    let mut all = Vec::new();
    if level == 2 {
        return all;
    }
    for k in 0..4 {
        let (joint, foot) = ((LEGS + k * 4 + 3) as u8, bones.leg(k).at[4]);
        let toes: &[(f32, f32)] =
            if level == 0 { &[(-0.75, 0.55), (-0.26, 0.85), (0.26, 0.85), (0.75, 0.55)] } else { &[(-0.4, 0.7), (0.4, 0.7)] };
        for &(x, z) in toes {
            let size = if level == 0 { v(0.34, 0.42, 0.56) } else { v(0.5, 0.42, 0.56) };
            all.push(ball(joint, foot + v(x, 0.42, z) * r, size * r, if level == 0 { (7, 5) } else { (5, 3) }, colour));
        }
    }
    all
}

fn deer() -> Model {
    let fore = Leg::new([v(0.10, 1.02, 0.37), v(0.10, 0.76, 0.30), v(0.10, 0.43, 0.335), v(0.10, 0.125, 0.325), v(0.10, 0.0, 0.375)], [-0.75, 1.75]);
    let hind = Leg::new([v(0.10, 1.02, -0.42), v(0.115, 0.77, -0.27), v(0.105, 0.50, -0.535), v(0.10, 0.125, -0.485), v(0.10, 0.0, -0.43)], [0.95, -1.15]);
    let bones = Bones {
        joints: joints(
            [1.02, -0.05],
            [1.0, 0.12],
            [1.02, -0.22],
            [[1.05, 0.42], [1.27, 0.565], [1.525, 0.72]],
            [[1.13, -0.60], [1.07, -0.655]],
            v(0.06, 1.60, 0.735),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 1.385, 1.05),
        height: 0.92,
    };
    let mut c = Clay::new(0.075);
    c.mid(CHEST, [0.965, 0.29], 0.225, [0.955, 0.02], 0.225, 0.76);
    c.mid(CHEST, [1.12, 0.27], 0.105, [1.13, 0.10], 0.09, 0.62);
    c.mid(CHEST, [0.92, 0.40], 0.14, [0.88, 0.36], 0.12, 0.72);
    c.mid(TRUNK, [0.965, 0.0], 0.215, [1.0, -0.24], 0.185, 0.80);
    c.mid(RUMP, [1.02, -0.30], 0.185, [1.035, -0.45], 0.165, 0.84);
    c.mid(RUMP, [1.06, -0.50], 0.12, [1.04, -0.55], 0.09, 0.9);
    c.pair(LEGS, v(0.095, 1.05, 0.30), 0.12, v(0.105, 0.83, 0.33), 0.085, 0.55, 1.0);
    c.pair(LEGS + 8, v(0.095, 1.0, -0.40), 0.165, v(0.115, 0.80, -0.32), 0.115, 0.55, 1.0);
    c.leg(LEGS, &fore, [0.08, 0.062, 0.036, 0.029, 0.022], 0.023);
    c.leg(LEGS + 8, &hind, [0.12, 0.075, 0.042, 0.030, 0.022], 0.025);
    c.pair(LEGS + 9, v(0.113, 0.74, -0.32), 0.07, v(0.107, 0.60, -0.45), 0.038, 0.7, 0.6);
    c.mid(NECK, [1.0, 0.36], 0.165, [1.26, 0.55], 0.112, 0.70);
    c.mid(NAPE, [1.26, 0.55], 0.112, [1.51, 0.705], 0.082, 0.74);
    c.flows = 0.04;
    c.mid(HEAD, [1.535, 0.745], 0.078, [1.505, 0.82], 0.078, 0.80);
    c.mid(HEAD, [1.50, 0.82], 0.070, [1.425, 0.985], 0.043, 0.76);
    c.mid(HEAD, [1.425, 0.985], 0.041, [1.405, 1.035], 0.037, 0.92);
    c.mid(TAIL, [1.11, -0.60], 0.035, [1.03, -0.655], 0.028, 1.2);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.017,
        most: [3600, 1100, 300],
        paint: Box::new(|p, out, coat| {
            let (red, pale) = if coat == 0 { (hex(0x775033), hex(0xc7a67c)) } else { (hex(0x8f6642), hex(0xd8bb90)) };
            let dark = hex(0x4b3020);
            let mut c = red;
            // a dark line along the back, a pale belly and pale insides of the legs
            c = c.lerp(dark, 0.55 * rise(0.75, 1.0, out.y) * rise(1.05, 1.16, p.y) * rise(0.5, 0.3, p.z));
            c = c.lerp(pale, 0.8 * rise(-0.15, -0.75, out.y) * rise(0.45, 0.6, p.y));
            c = c.lerp(pale, 0.55 * rise(0.2, 0.9, -out.x * p.x.signum()) * rise(0.9, 0.6, p.y));
            // the patch round the tail
            let rear = rise(-0.53, -0.58, p.z) * rise(0.84, 0.92, p.y) * rise(0.10, 0.07, p.x.abs()) * rise(0.6, 0.3, out.y);
            c = c.lerp(hex(0xe4cfa6), rear);
            // the legs are darker down
            c = c.lerp(dark, 0.55 * rise(0.62, 0.35, p.y));
            // the neck of a stag has a mane
            if coat == 0 {
                let mane = rise(0.34, 0.5, p.z) * rise(0.72, 0.62, p.z) * rise(0.9, 1.05, p.y);
                c = c.lerp(hex(0x5d3a22), 0.7 * mane);
            }
            // the face: dark along the nose, pale round the mouth and the eyes
            if p.y > 1.30 && p.z > 0.76 {
                c = c.lerp(dark, 0.45 * rise(0.3, 0.9, out.y) * rise(0.8, 0.95, p.z));
                c = c.lerp(hex(0xd9c8a8), 0.75 * rise(0.97, 1.02, p.z) * rise(0.4, -0.2, out.y));
                c = c.lerp(hex(BLACK), rise(1.045, 1.06, p.z) * rise(1.385, 1.40, p.y));
            }
            c * (0.9 + 0.2 * clouds(p * 21.0))
        }),
        eyes: Eyes {
            near: v(0.062, 1.525, 0.845),
            looks: v(1.0, 0.12, 0.42),
            r: 0.0215,
            iris: &[0x2c1709],
            pupil: LIES,
            open: [0.92, 0.55],
            slant: 0.1,
        },
        hard: Box::new(move |level, coat, shape| {
            let mut all = hooves(&hard_bones, 0.031, true, 0x2a211b, level);
            if level < 2 {
                all.extend(nostrils(shape, v(0.024, 1.425, 1.055), v(0.007, 0.011, 0.008)));
            }
            all.extend(mirrored(|s, k| {
                let mut one = vec![leaf(
                    (EARS + k) as u8,
                    [at_side(v(0.052, 1.585, 0.735), s), at_side(v(0.185, 1.685, 0.665), s)],
                    v(s * 0.45, -0.05, 1.0),
                    if level == 0 { &[0.022, 0.045, 0.050, 0.040, 0.022, 0.003] } else { &[0.025, 0.05, 0.03, 0.003] },
                    0.5,
                    [hex(0x7d5432), hex(0xa88a6c)],
                )];
                if coat == 0 {
                    // the antlers of a stag: the beam, and its points forward
                    let sides = [7, 5, 3][level];
                    let (bone, end) = (hex(0x6d5138), hex(0xd9c8a4));
                    let beam = [
                        (v(0.036, 1.59, 0.755), 0.021),
                        (v(0.065, 1.67, 0.725), 0.017),
                        (v(0.155, 1.80, 0.64), 0.015),
                        (v(0.235, 1.97, 0.60), 0.0135),
                        (v(0.245, 2.13, 0.645), 0.010),
                        (v(0.215, 2.25, 0.715), 0.003),
                    ];
                    let points: &[[(Vec3, f32); 3]] = &[
                        [(v(0.062, 1.655, 0.73), 0.013), (v(0.10, 1.68, 0.86), 0.010), (v(0.11, 1.78, 0.945), 0.002)],
                        [(v(0.115, 1.745, 0.675), 0.012), (v(0.18, 1.79, 0.79), 0.009), (v(0.195, 1.89, 0.86), 0.002)],
                        [(v(0.225, 1.93, 0.61), 0.012), (v(0.29, 1.98, 0.71), 0.009), (v(0.30, 2.08, 0.78), 0.002)],
                        [(v(0.243, 2.10, 0.635), 0.010), (v(0.30, 2.19, 0.60), 0.007), (v(0.325, 2.29, 0.61), 0.002)],
                    ];
                    let joint = HEAD as u8;
                    let on = |points: &[(Vec3, f32)]| points.iter().map(|&(p, r)| (at_side(p, s), r)).collect::<Vec<_>>();
                    let rounder = if level == 0 { 3 } else { 1 };
                    one.push(bar(joint, &smooth(&on(&beam), rounder), sides, 1.0, [bone, end]));
                    one.extend(points.iter().map(|point| bar(joint, &smooth(&on(point), rounder), sides, 1.0, [bone, end])));
                }
                one
            }));
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 1.392, 1.075), v(0.034, 1.420, 0.930), 0.0030, hex(0x1a1210)));
            }
            all
        }),
        coats: 2,
    }
}

fn wolf() -> Model {
    let fore = Leg::new([v(0.075, 0.68, 0.30), v(0.078, 0.46, 0.235), v(0.078, 0.215, 0.255), v(0.080, 0.055, 0.265), v(0.082, 0.0, 0.295)], [-0.8, 1.5]);
    let hind = Leg::new([v(0.075, 0.67, -0.35), v(0.09, 0.46, -0.245), v(0.08, 0.25, -0.455), v(0.08, 0.055, -0.42), v(0.082, 0.0, -0.385)], [0.95, -1.1]);
    let bones = Bones {
        joints: joints(
            [0.65, -0.05],
            [0.64, 0.08],
            [0.66, -0.18],
            [[0.70, 0.32], [0.79, 0.45], [0.88, 0.545]],
            [[0.70, -0.45], [0.53, -0.57]],
            v(0.05, 0.965, 0.545),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.80, 0.80),
        height: 0.62,
    };
    let mut c = Clay::new(0.055);
    c.mid(CHEST, [0.615, 0.24], 0.165, [0.60, 0.05], 0.155, 0.74);
    c.mid(CHEST, [0.73, 0.22], 0.075, [0.72, 0.08], 0.07, 0.8);
    c.mid(CHEST, [0.59, 0.33], 0.095, [0.60, 0.28], 0.10, 0.85);
    c.mid(TRUNK, [0.62, 0.02], 0.15, [0.655, -0.18], 0.115, 0.78);
    c.mid(RUMP, [0.66, -0.22], 0.118, [0.665, -0.36], 0.11, 0.86);
    c.pair(LEGS, v(0.072, 0.69, 0.24), 0.075, v(0.078, 0.52, 0.27), 0.055, 0.6, 1.0);
    c.pair(LEGS + 8, v(0.07, 0.65, -0.345), 0.10, v(0.088, 0.50, -0.28), 0.072, 0.6, 1.0);
    c.leg(LEGS, &fore, [0.05, 0.042, 0.029, 0.024, 0.022], 0.022);
    c.leg(LEGS + 8, &hind, [0.075, 0.048, 0.026, 0.024, 0.022], 0.021);
    c.mid(NECK, [0.665, 0.29], 0.125, [0.785, 0.44], 0.105, 0.82);
    c.mid(NAPE, [0.785, 0.44], 0.105, [0.87, 0.54], 0.088, 0.88);
    c.mid(NECK, [0.60, 0.36], 0.085, [0.72, 0.47], 0.075, 0.9);
    c.flows = 0.028;
    c.mid(HEAD, [0.885, 0.565], 0.079, [0.875, 0.61], 0.070, 1.04);
    c.pair(HEAD, v(0.045, 0.84, 0.575), 0.045, v(0.03, 0.835, 0.64), 0.034, 1.0, 1.0);
    c.mid(HEAD, [0.858, 0.64], 0.050, [0.838, 0.775], 0.031, 0.86);
    c.mid(HEAD, [0.822, 0.65], 0.032, [0.812, 0.76], 0.022, 0.9);
    c.flows = 0.05;
    c.mid(TAIL, [0.69, -0.45], 0.042, [0.54, -0.565], 0.062, 1.0);
    c.mid(TIP, [0.54, -0.565], 0.062, [0.34, -0.635], 0.028, 1.0);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.013,
        most: [3600, 1000, 280],
        paint: Box::new(|p, out, _| {
            let (grey, back, pale) = (hex(0x877a68), hex(0x3f3a35), hex(0xd6c9b0));
            let mut c = grey;
            // the saddle: dark hairs over the back and the shoulders
            let saddle = rise(0.60, 0.74, p.y + 0.06 * clouds(p * 14.0)) * rise(0.44, 0.36, p.z);
            c = c.lerp(back, 0.8 * saddle * rise(-0.2, 0.6, out.y));
            c = c.lerp(hex(0x9b7a55), 0.45 * rise(0.55, 0.40, p.y));
            c = c.lerp(pale, 0.85 * rise(0.0, -0.7, out.y) * rise(0.30, 0.42, p.y));
            c = c.lerp(pale, 0.7 * rise(0.2, 0.9, -out.x * p.x.signum()) * rise(0.55, 0.4, p.y));
            // the tail ends black
            c = c.lerp(hex(0x2b2723), rise(-0.60, -0.64, p.z) * rise(0.42, 0.36, p.y));
            // pale cheeks and jaw, a dark forehead and nose
            if p.z > 0.5 && p.y > 0.7 {
                c = c.lerp(pale, 0.9 * rise(0.86, 0.82, p.y) * rise(0.52, 0.6, p.z));
                c = c.lerp(hex(0x5b4e40), 0.5 * rise(0.3, 0.9, out.y));
                c = c.lerp(hex(BLACK), rise(0.785, 0.80, p.z) * rise(0.825, 0.838, p.y));
            }
            c * (0.84 + 0.32 * clouds(p * v(34.0, 34.0, 16.0)))
        }),
        eyes: Eyes {
            near: v(0.036, 0.888, 0.665),
            looks: v(0.62, 0.22, 1.0),
            r: 0.0135,
            iris: &[0x8f6420],
            pupil: ROUND,
            open: [0.84, 0.42],
            slant: 0.38,
        },
        hard: Box::new(move |level, _, shape| {
            let mut all = paws(&hard_bones, 0.028, hex(0x8f7a5f), level);
            all.push(ball(HEAD as u8, v(0.0, 0.846, 0.796), v(0.0185, 0.0145, 0.0145), ([8, 6, 5][level], [6, 4, 3][level]), hex(BLACK)));
            all.extend(mirrored(|s, k| {
                vec![leaf(
                    (EARS + k) as u8,
                    [at_side(v(0.048, 0.935, 0.555), s), at_side(v(0.072, 1.045, 0.535), s)],
                    v(s * 0.35, 0.0, 1.0),
                    if level == 0 { &[0.034, 0.037, 0.034, 0.025, 0.013, 0.002] } else { &[0.036, 0.034, 0.018, 0.002] },
                    0.55,
                    [hex(0x5a4c3c), hex(0x94806a)],
                )]
            }));
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 0.818, 0.800), v(0.036, 0.822, 0.655), 0.0032, hex(0x1a1210)));
            }
            all
        }),
        coats: 1,
    }
}

/// Legs of these places, on the left.
fn leg(at: [[f32; 3]; 5], folds: [f32; 2]) -> Leg {
    Leg::new(at.map(Vec3::from), folds)
}

/// Ears that stand up or hang: from the foot to the tip, open towards `open`.
fn ears(foot: Vec3, tip: Vec3, open: Vec3, wide: &'static [f32], cup: f32, [back, inside]: [u32; 2]) -> Vec<Skin> {
    mirrored(|s, k| {
        let ends = [at_side(foot, s), at_side(tip, s)];
        vec![leaf((EARS + k) as u8, ends, at_side(open, s), wide, cup, [hex(back), hex(inside)])]
    })
}

/// Two dark holes in the nose.
fn nostrils(shape: &Shape, at: Vec3, size: Vec3) -> Vec<Skin> {
    mirrored(|s, _| {
        let (at, out) = on(shape, at_side(at, s), size.x * 0.5);
        vec![ball(HEAD as u8, at - out * size.min_element() * 0.35, size, (7, 5), hex(0x080605))]
    })
}

/// Long hairs beside the nose.
fn whiskers(shape: &Shape, at: Vec3, long: f32) -> Vec<Skin> {
    mirrored(|s, _| {
        (0..4)
            .map(|i| {
                let turn = (i as f32 - 1.5) * 0.24;
                let foot = on(shape, at_side(at + v(0.0, 0.06 * long * (i as f32 - 1.5), 0.0), s), long * 0.05).0;
                let tip = foot + v(s * long, long * turn, -long * 0.30);
                let bend = foot.lerp(tip, 0.55) + Vec3::Y * long * 0.06;
                bar(HEAD as u8, &[(foot, long * 0.008), (bend, long * 0.007), (tip, long * 0.002)], 3, 1.0, [hex(0xd8d0c4); 2])
            })
            .collect()
    })
}

fn boar() -> Model {
    let fore = leg(
        [[0.105, 0.58, 0.30], [0.112, 0.39, 0.25], [0.112, 0.205, 0.268], [0.112, 0.07, 0.262], [0.112, 0.0, 0.29]],
        [-0.75, 1.6],
    );
    let hind = leg(
        [[0.10, 0.56, -0.32], [0.118, 0.39, -0.225], [0.108, 0.24, -0.385], [0.108, 0.07, -0.355], [0.108, 0.0, -0.325]],
        [0.95, -1.1],
    );
    let bones = Bones {
        joints: joints(
            [0.58, -0.05],
            [0.60, 0.08],
            [0.57, -0.16],
            [[0.63, 0.34], [0.60, 0.44], [0.575, 0.52]],
            [[0.62, -0.45], [0.50, -0.50]],
            v(0.075, 0.685, 0.525),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.355, 0.90),
        height: 0.46,
    };
    let mut c = Clay::new(0.06);
    c.mid(CHEST, [0.575, 0.25], 0.225, [0.565, 0.04], 0.215, 0.70);
    c.mid(CHEST, [0.755, 0.24], 0.105, [0.735, 0.04], 0.10, 0.60);
    c.mid(TRUNK, [0.56, 0.02], 0.205, [0.565, -0.18], 0.175, 0.78);
    c.mid(RUMP, [0.575, -0.20], 0.170, [0.545, -0.35], 0.135, 0.86);
    c.pair(LEGS, v(0.095, 0.60, 0.25), 0.125, v(0.11, 0.45, 0.27), 0.08, 0.55, 1.0);
    c.pair(LEGS + 8, v(0.09, 0.55, -0.31), 0.13, v(0.115, 0.42, -0.24), 0.088, 0.6, 1.0);
    c.leg(LEGS, &fore, [0.08, 0.06, 0.037, 0.032, 0.028], 0.029);
    c.leg(LEGS + 8, &hind, [0.09, 0.062, 0.034, 0.032, 0.028], 0.027);
    c.mid(NECK, [0.61, 0.32], 0.185, [0.59, 0.45], 0.155, 0.72);
    c.mid(NAPE, [0.59, 0.45], 0.155, [0.57, 0.53], 0.135, 0.76);
    c.flows = 0.04;
    c.mid(HEAD, [0.565, 0.55], 0.128, [0.525, 0.66], 0.092, 0.78);
    c.mid(HEAD, [0.52, 0.66], 0.088, [0.435, 0.83], 0.052, 0.80);
    c.mid(HEAD, [0.435, 0.83], 0.050, [0.405, 0.895], 0.046, 0.92);
    c.mid(HEAD, [0.455, 0.64], 0.07, [0.395, 0.80], 0.034, 0.8);
    c.mid(TAIL, [0.62, -0.45], 0.022, [0.50, -0.50], 0.014, 1.0);
    c.mid(TIP, [0.50, -0.50], 0.016, [0.42, -0.505], 0.022, 0.8);
    c.uneven = Some(|p| {
        // bristles along the back
        let on_top = rise(0.70, 0.80, p.y) * rise(0.06, 0.02, p.x.abs()) * rise(-0.25, -0.1, p.z) * rise(0.5, 0.35, p.z);
        on_top * (0.021 + 0.0035 * (p.z * 170.0).sin())
    });
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0135,
        most: [3000, 900, 260],
        paint: Box::new(|p, out, _| {
            let (brown, dark) = (hex(0x5a4736), hex(0x241c16));
            let mut c = brown.lerp(hex(0x7b654d), 0.6 * clouds(p * v(40.0, 40.0, 14.0)));
            c = c.lerp(dark, 0.75 * rise(0.62, 0.80, p.y) * rise(0.5, 0.4, p.z));
            c = c.lerp(dark, 0.85 * rise(0.30, 0.16, p.y));
            c = c.lerp(hex(0x8a745a), 0.45 * rise(0.0, -0.8, out.y) * rise(0.3, 0.38, p.y));
            // a grizzled face, dark round the eyes and at the snout
            if p.z > 0.55 {
                c = c.lerp(hex(0x8d7c68), 0.4 * rise(0.62, 0.74, p.z) * rise(0.5, 0.44, p.y));
                c = c.lerp(dark, 0.7 * rise(0.83, 0.90, p.z));
            }
            c
        }),
        eyes: Eyes {
            near: v(0.070, 0.580, 0.665),
            looks: v(1.0, 0.15, 0.55),
            r: 0.0135,
            iris: &[0x3a1f0f],
            pupil: ROUND,
            open: [0.80, 0.50],
            slant: 0.12,
        },
        hard: Box::new(move |level, _, shape| {
            let mut all = hooves(&hard_bones, 0.036, true, 0x1d1713, level);
            all.push(bar(
                HEAD as u8,
                &[(v(0.0, 0.408, 0.885), 0.050), (v(0.0, 0.398, 0.918), 0.054)],
                [10, 7, 5][level],
                0.92,
                [hex(0x3b2b25), hex(0x5d4038)],
            ));
            if level == 0 {
                all.extend(nostrils(shape, v(0.018, 0.40, 0.917), v(0.009, 0.013, 0.006)));
            }
            const WIDE: &[f32] = &[0.036, 0.048, 0.044, 0.026, 0.003];
            all.extend(ears(v(0.070, 0.665, 0.535), v(0.115, 0.785, 0.515), v(0.35, 0.0, 1.0), WIDE, 0.45, [0x3a2d24, 0x70594a]));
            if level < 2 {
                all.extend(mirrored(|s, _| {
                    let tusk = [
                        (v(0.040, 0.40, 0.805), 0.012),
                        (v(0.064, 0.412, 0.825), 0.010),
                        (v(0.072, 0.445, 0.822), 0.007),
                        (v(0.066, 0.478, 0.805), 0.002),
                    ];
                    vec![bar(HEAD as u8, &tusk.map(|(p, r)| (at_side(p, s), r)), 6, 1.0, [hex(0xcdbd98), hex(0xeee2c4)])]
                }));
            }
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 0.368, 0.890), v(0.050, 0.420, 0.730), 0.0040, hex(0x1a1210)));
            }
            all
        }),
        coats: 1,
    }
}

fn rabbit() -> Model {
    let fore = leg(
        [[0.030, 0.130, 0.080], [0.036, 0.080, 0.048], [0.034, 0.045, 0.082], [0.034, 0.014, 0.092], [0.034, 0.0, 0.105]],
        [-0.7, 1.2],
    );
    let hind = leg(
        [[0.040, 0.130, -0.095], [0.062, 0.095, -0.015], [0.055, 0.024, -0.118], [0.056, 0.014, -0.030], [0.056, 0.0, -0.005]],
        [0.85, -1.0],
    );
    let bones = Bones {
        joints: joints(
            [0.135, -0.02],
            [0.135, 0.02],
            [0.14, -0.05],
            [[0.155, 0.085], [0.18, 0.105], [0.205, 0.12]],
            [[0.145, -0.165], [0.155, -0.185]],
            v(0.018, 0.243, 0.128),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.188, 0.200),
        height: 0.16,
    };
    let mut c = Clay::new(0.022);
    c.mid(CHEST, [0.125, 0.065], 0.054, [0.13, 0.01], 0.060, 0.86);
    c.mid(TRUNK, [0.138, 0.0], 0.066, [0.146, -0.05], 0.076, 0.86);
    c.mid(RUMP, [0.140, -0.07], 0.080, [0.125, -0.105], 0.078, 0.90);
    c.pair(LEGS + 8, v(0.045, 0.115, -0.085), 0.058, v(0.060, 0.085, -0.035), 0.040, 0.5, 1.0);
    c.leg(LEGS, &fore, [0.030, 0.020, 0.0145, 0.0135, 0.012], 0.0125);
    c.leg(LEGS + 8, &hind, [0.040, 0.030, 0.019, 0.016, 0.013], 0.016);
    c.mid(NECK, [0.15, 0.075], 0.045, [0.182, 0.107], 0.038, 0.9);
    c.mid(NAPE, [0.182, 0.107], 0.038, [0.205, 0.122], 0.036, 0.9);
    c.flows = 0.014;
    c.mid(HEAD, [0.217, 0.130], 0.037, [0.212, 0.150], 0.033, 0.88);
    c.mid(HEAD, [0.208, 0.158], 0.028, [0.200, 0.185], 0.018, 0.90);
    c.mid(TAIL, [0.15, -0.178], 0.024, [0.158, -0.186], 0.022, 1.0);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0058,
        most: [1900, 560, 150],
        paint: Box::new(|p, out, _| {
            let (brown, pale) = (hex(0x8c7256), hex(0xe5d8c2));
            let mut c = brown.lerp(hex(0x5b4836), 0.55 * clouds(p * v(150.0, 150.0, 70.0)));
            c = c.lerp(pale, 0.85 * rise(-0.1, -0.8, out.y));
            c = c.lerp(hex(0xa9805a), 0.6 * rise(0.16, 0.19, p.y) * rise(0.11, 0.095, p.z) * rise(0.05, 0.08, p.z));
            c = c.lerp(Vec3::splat(0.86), rise(-0.170, -0.180, p.z) * rise(0.17, 0.155, p.y));
            c = c.lerp(pale, 0.6 * rise(0.19, 0.20, p.z));
            c
        }),
        eyes: Eyes {
            near: v(0.031, 0.222, 0.155),
            looks: v(1.0, 0.18, 0.15),
            r: 0.0092,
            iris: &[0x2a160a],
            pupil: ROUND,
            open: [0.98, 0.78],
            slant: 0.0,
        },
        hard: Box::new(move |level, _, shape| {
            let mut all = Vec::new();
            const WIDE: &[f32] = &[0.012, 0.018, 0.021, 0.020, 0.013, 0.002];
            all.extend(ears(v(0.016, 0.243, 0.128), v(0.036, 0.352, 0.078), v(0.6, 0.2, 0.8), WIDE, 0.6, [0x7a624a, 0xa87a6a]));
            if level < 2 {
                all.push(ball(HEAD as u8, on(shape, v(0.0, 0.206, 0.206), 0.003).0, v(0.0050, 0.0036, 0.0026), (6, 4), hex(0x9a665c)));
                let toes = hard_bones.fore.at[4];
                all.extend(mirrored(|s, k| {
                    let at = at_side(toes, s) + v(0.0, 0.010, 0.002);
                    vec![ball((LEGS + k * 4 + 3) as u8, at, v(0.012, 0.010, 0.018), (6, 4), hex(0xb9a68c))]
                }));
            }
            if level == 0 {
                all.extend(whiskers(shape, v(0.012, 0.205, 0.196), 0.050));
                all.push(lips(shape, HEAD as u8, v(0.0, 0.194, 0.205), v(0.012, 0.194, 0.178), 0.0011, hex(0x1a1210)));
            }
            all
        }),
        coats: 1,
    }
}

fn sheep() -> Model {
    let fore = leg(
        [[0.095, 0.55, 0.24], [0.10, 0.39, 0.205], [0.098, 0.205, 0.222], [0.098, 0.062, 0.218], [0.098, 0.0, 0.245]],
        [-0.75, 1.7],
    );
    let hind = leg(
        [[0.095, 0.55, -0.27], [0.11, 0.39, -0.185], [0.10, 0.245, -0.345], [0.098, 0.062, -0.315], [0.098, 0.0, -0.288]],
        [0.95, -1.1],
    );
    let bones = Bones {
        joints: joints(
            [0.55, -0.04],
            [0.55, 0.08],
            [0.56, -0.16],
            [[0.60, 0.27], [0.70, 0.36], [0.79, 0.425]],
            [[0.60, -0.42], [0.50, -0.47]],
            v(0.048, 0.815, 0.42),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.672, 0.625),
        height: 0.43,
    };
    let mut c = Clay::new(0.06);
    c.mid(CHEST, [0.55, 0.20], 0.195, [0.545, 0.02], 0.215, 0.84);
    c.mid(TRUNK, [0.545, 0.02], 0.220, [0.555, -0.18], 0.220, 0.90);
    c.mid(RUMP, [0.565, -0.20], 0.212, [0.56, -0.30], 0.185, 0.94);
    c.pair(LEGS, v(0.095, 0.53, 0.20), 0.125, v(0.10, 0.44, 0.215), 0.085, 0.6, 1.0);
    c.pair(LEGS + 8, v(0.10, 0.52, -0.26), 0.135, v(0.11, 0.42, -0.22), 0.085, 0.6, 1.0);
    c.leg(LEGS, &fore, [0.05, 0.038, 0.027, 0.023, 0.020], 0.0195);
    c.leg(LEGS + 8, &hind, [0.06, 0.044, 0.027, 0.023, 0.020], 0.0195);
    c.mid(NECK, [0.60, 0.26], 0.150, [0.70, 0.36], 0.105, 0.82);
    c.mid(NAPE, [0.70, 0.36], 0.105, [0.785, 0.42], 0.078, 0.86);
    c.flows = 0.03;
    c.mid(HEAD, [0.80, 0.435], 0.071, [0.775, 0.50], 0.062, 0.84);
    c.mid(HEAD, [0.77, 0.50], 0.056, [0.705, 0.595], 0.036, 0.84);
    c.mid(TAIL, [0.61, -0.44], 0.045, [0.44, -0.475], 0.032, 0.9);
    c.uneven = Some(|p| {
        // thick curls all over, but not on the face and the legs
        let woolly = rise(0.36, 0.44, p.y) * rise(0.45, 0.40, p.z + 0.35 * (p.y - 0.78).min(0.0));
        let curls = clouds(p * 21.0) * 0.6 + clouds(p * 43.0 + Vec3::splat(9.0)) * 0.4;
        woolly * (0.052 * curls - 0.012)
    });
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0125,
        most: [4200, 1200, 280],
        paint: Box::new(|p, _, coat| {
            let wool = [hex(0xdcd2bb), hex(0x5c4a3c)][coat];
            let deep = clouds(p * 21.0) * 0.6 + clouds(p * 43.0 + Vec3::splat(9.0)) * 0.4;
            let wool = wool * (0.62 + 0.62 * deep);
            let bare = [hex(0x3a322b), hex(0x2b221c)][coat];
            let woolly = rise(0.36, 0.44, p.y) * rise(0.45, 0.40, p.z + 0.35 * (p.y - 0.78).min(0.0));
            // (grubby below)
            let wool = wool.lerp(hex(0x93836a), 0.35 * rise(0.55, 0.40, p.y));
            bare.lerp(wool, woolly) * (0.93 + 0.14 * clouds(p * 40.0))
        }),
        eyes: Eyes {
            near: v(0.050, 0.797, 0.505),
            looks: v(1.0, 0.12, 0.30),
            r: 0.0145,
            iris: &[0x9a7230, 0x7a5a28],
            pupil: LIES,
            open: [0.92, 0.52],
            slant: 0.08,
        },
        hard: Box::new(move |level, coat, shape| {
            let mut all = hooves(&hard_bones, 0.027, true, 0x1c1613, level);
            if level == 0 {
                all.extend(nostrils(shape, v(0.014, 0.708, 0.628), v(0.004, 0.004, 0.005)));
            }
            const WIDE: &[f32] = &[0.016, 0.031, 0.032, 0.022, 0.002];
            let dark = [[0x3a322b, 0x8a6a5c], [0x2b221c, 0x6d5247]][coat];
            all.extend(ears(v(0.050, 0.812, 0.425), v(0.158, 0.792, 0.405), v(0.0, -0.4, 1.0), WIDE, 0.5, dark));
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 0.688, 0.628), v(0.030, 0.715, 0.550), 0.0026, hex(0x1a1210)));
            }
            all
        }),
        coats: 2,
    }
}

fn cow() -> Model {
    let fore = leg(
        [[0.165, 1.00, 0.45], [0.170, 0.73, 0.385], [0.165, 0.40, 0.415], [0.165, 0.125, 0.405], [0.165, 0.0, 0.45]],
        [-0.7, 1.6],
    );
    let hind = leg(
        [[0.16, 1.02, -0.55], [0.205, 0.74, -0.41], [0.175, 0.47, -0.685], [0.165, 0.125, -0.635], [0.165, 0.0, -0.585]],
        [0.9, -1.05],
    );
    let bones = Bones {
        joints: joints(
            [0.95, -0.10],
            [0.95, 0.15],
            [0.98, -0.30],
            [[1.08, 0.46], [1.13, 0.68], [1.19, 0.86]],
            [[1.19, -0.77], [0.80, -0.815]],
            v(0.095, 1.205, 0.875),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.825, 1.215),
        height: 0.82,
    };
    let mut c = Clay::new(0.10);
    c.mid(CHEST, [0.93, 0.34], 0.290, [0.90, 0.04], 0.335, 0.80);
    c.mid(CHEST, [1.18, 0.38], 0.10, [1.20, 0.05], 0.075, 0.9);
    c.mid(TRUNK, [0.90, 0.02], 0.340, [0.93, -0.34], 0.315, 0.93);
    c.mid(TRUNK, [1.20, 0.05], 0.075, [1.215, -0.45], 0.075, 1.0);
    c.mid(RUMP, [1.02, -0.42], 0.235, [1.06, -0.62], 0.180, 1.08);
    c.pair(RUMP, v(0.17, 1.17, -0.42), 0.085, v(0.10, 1.16, -0.72), 0.07, 1.0, 1.0);
    c.mid(CHEST, [0.72, 0.45], 0.125, [0.68, 0.28], 0.10, 0.7);
    c.pair(LEGS, v(0.155, 1.02, 0.38), 0.18, v(0.165, 0.80, 0.41), 0.115, 0.5, 1.0);
    c.pair(LEGS + 8, v(0.15, 0.98, -0.54), 0.20, v(0.195, 0.78, -0.45), 0.135, 0.52, 1.0);
    c.leg(LEGS, &fore, [0.12, 0.088, 0.060, 0.047, 0.040], 0.041);
    c.leg(LEGS + 8, &hind, [0.14, 0.100, 0.058, 0.047, 0.040], 0.041);
    c.mid(NECK, [1.02, 0.42], 0.225, [1.08, 0.66], 0.170, 0.55);
    c.mid(NAPE, [1.08, 0.66], 0.170, [1.15, 0.84], 0.130, 0.66);
    c.mid(NECK, [0.80, 0.48], 0.09, [0.95, 0.72], 0.06, 0.45);
    c.flows = 0.055;
    c.mid(HEAD, [1.165, 0.885], 0.122, [1.075, 1.00], 0.108, 0.92);
    c.mid(HEAD, [1.065, 1.01], 0.098, [0.93, 1.145], 0.070, 0.90);
    c.mid(HEAD, [0.93, 1.145], 0.072, [0.895, 1.185], 0.068, 1.08);
    c.mid(TAIL, [1.20, -0.755], 0.040, [0.80, -0.815], 0.022, 1.0);
    c.mid(TIP, [0.80, -0.815], 0.022, [0.62, -0.815], 0.024, 1.0);
    c.mid(TIP, [0.60, -0.815], 0.038, [0.46, -0.815], 0.022, 1.0);
    // the udder
    c.mid(RUMP, [0.67, -0.44], 0.105, [0.65, -0.36], 0.085, 1.1);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0215,
        most: [4200, 1300, 320],
        paint: Box::new(|p, out, coat| {
            let red = [hex(0x663a24), hex(0x6f4229), hex(0xa57648)][coat];
            let cream = hex(0xe2d6bf);
            let mut c = red;
            match coat {
                // red all over, darker at the head and the legs
                0 => c = c.lerp(hex(0x35170f), 0.5 * rise(0.7, 0.3, p.y) + 0.45 * rise(0.55, 0.9, p.z)),
                // patches
                1 => {
                    let patch = clouds(p * 2.7 + v(3.0, 0.0, 5.0)) * 0.72 + clouds(p * 6.1) * 0.28;
                    c = c.lerp(cream, rise(0.53, 0.47, patch));
                    c = c.lerp(cream, rise(0.62, 0.52, p.y));
                    let blaze = rise(0.88, 0.98, p.z) * rise(0.06, 0.035, p.x.abs()) * rise(0.0, 0.4, out.y + out.z);
                    c = c.lerp(red, rise(0.80, 0.88, p.z)).lerp(cream, blaze);
                }
                // dun, pale below
                _ => c = c.lerp(cream, 0.65 * rise(0.75, 0.55, p.y)),
            }
            c = c.lerp(hex(0xc98f7e), rise(0.70, 0.62, p.y) * rise(-0.20, -0.30, p.z) * rise(0.16, 0.12, p.x.abs()) * rise(-0.62, -0.55, p.z));
            // the end of the tail, and the bare nose
            c = c.lerp([hex(0x2a140d), cream, hex(0x5d3f26)][coat], rise(0.66, 0.60, p.y) * rise(-0.74, -0.76, p.z));
            let nose = [hex(0x4b3530), hex(0xb98577), hex(0x5a453c)][coat];
            c = c.lerp(hex(0xd9c7ab), 0.5 * rise(1.13, 1.17, p.z));
            c = c.lerp(nose, rise(1.195, 1.215, p.z));
            c * (0.92 + 0.16 * clouds(p * v(24.0, 24.0, 12.0)))
        }),
        eyes: Eyes {
            near: v(0.098, 1.115, 1.010),
            looks: v(1.0, 0.10, 0.42),
            r: 0.0285,
            iris: &[0x26130a],
            pupil: LIES,
            open: [0.94, 0.56],
            slant: 0.05,
        },
        hard: Box::new(move |level, coat, shape| {
            let mut all = hooves(&hard_bones, 0.060, true, 0x2b221c, level);
            if level < 2 {
                all.extend(nostrils(shape, v(0.035, 0.925, 1.238), v(0.013, 0.012, 0.012)));
            }
            const WIDE: &[f32] = &[0.028, 0.055, 0.058, 0.042, 0.004];
            let back = [0x5a2717, 0x74391f, 0x8a603a][coat];
            all.extend(ears(v(0.105, 1.185, 0.880), v(0.285, 1.165, 0.845), v(0.0, -0.25, 1.0), WIDE, 0.55, [back, 0x9c7560]));
            all.extend(mirrored(|s, _| {
                let horn = [
                    (v(0.075, 1.255, 0.905), 0.028),
                    (v(0.155, 1.290, 0.905), 0.025),
                    (v(0.225, 1.325, 0.945), 0.020),
                    (v(0.250, 1.385, 0.990), 0.013),
                    (v(0.240, 1.440, 1.005), 0.003),
                ];
                let horn = smooth(&horn.map(|(p, r)| (at_side(p, s), r)), if level == 0 { 3 } else { 1 });
                vec![bar(HEAD as u8, &horn, [8, 6, 4][level], 1.0, [hex(0xcfc0a2), hex(0x3d342b)])]
            }));
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 0.862, 1.225), v(0.062, 0.915, 1.080), 0.0055, hex(0x1a1210)));
            }
            all
        }),
        coats: 3,
    }
}

fn pig() -> Model {
    let fore = leg(
        [[0.115, 0.48, 0.25], [0.122, 0.335, 0.21], [0.122, 0.175, 0.228], [0.122, 0.06, 0.222], [0.122, 0.0, 0.248]],
        [-0.7, 1.5],
    );
    let hind = leg(
        [[0.115, 0.49, -0.40], [0.140, 0.345, -0.315], [0.125, 0.205, -0.46], [0.122, 0.06, -0.435], [0.122, 0.0, -0.405]],
        [0.9, -1.0],
    );
    let bones = Bones {
        joints: joints(
            [0.49, -0.08],
            [0.49, 0.06],
            [0.50, -0.20],
            [[0.53, 0.29], [0.53, 0.38], [0.535, 0.455]],
            [[0.60, -0.545], [0.60, -0.60]],
            v(0.075, 0.635, 0.475),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.350, 0.735),
        height: 0.40,
    };
    let mut c = Clay::new(0.07);
    c.mid(CHEST, [0.485, 0.21], 0.205, [0.47, 0.0], 0.225, 0.84);
    c.mid(TRUNK, [0.465, 0.0], 0.228, [0.475, -0.22], 0.222, 0.90);
    c.mid(RUMP, [0.505, -0.26], 0.205, [0.50, -0.38], 0.175, 0.96);
    c.pair(LEGS, v(0.11, 0.48, 0.20), 0.125, v(0.12, 0.38, 0.22), 0.085, 0.6, 1.0);
    c.pair(LEGS + 8, v(0.105, 0.48, -0.36), 0.145, v(0.135, 0.36, -0.33), 0.095, 0.6, 1.0);
    c.leg(LEGS, &fore, [0.07, 0.055, 0.041, 0.036, 0.031], 0.034);
    c.leg(LEGS + 8, &hind, [0.08, 0.060, 0.040, 0.036, 0.031], 0.034);
    c.mid(NECK, [0.51, 0.27], 0.182, [0.515, 0.385], 0.152, 0.90);
    c.mid(NAPE, [0.515, 0.385], 0.152, [0.52, 0.455], 0.138, 0.90);
    c.flows = 0.04;
    c.mid(HEAD, [0.525, 0.48], 0.128, [0.49, 0.57], 0.098, 0.88);
    c.mid(HEAD, [0.485, 0.57], 0.090, [0.415, 0.70], 0.052, 0.90);
    c.mid(HEAD, [0.415, 0.54], 0.075, [0.375, 0.67], 0.036, 0.92);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0135,
        most: [3000, 900, 240],
        paint: Box::new(|p, out, coat| {
            let (pink, dark) = (hex(0xc59484), hex(0x2f2722));
            let mut c = match coat {
                0 => pink,
                // with spots
                1 => pink.lerp(dark, rise(0.60, 0.68, clouds(p * 6.5 + v(1.0, 2.0, 7.0)))),
                // a rust-brown bristly one
                _ => hex(0x7c4c33).lerp(dark, 0.35 * rise(0.55, 0.68, p.y)),
            };
            c = c.lerp(hex(0xdcb5a5), 0.35 * rise(0.0, -0.8, out.y));
            // mud up to the knees
            c = c.lerp(hex(0x5b4633), 0.75 * rise(0.24, 0.10, p.y + 0.12 * clouds(p * 18.0)));
            c * (0.9 + 0.2 * clouds(p * v(30.0, 30.0, 14.0)))
        }),
        eyes: Eyes {
            near: v(0.080, 0.548, 0.590),
            looks: v(1.0, 0.10, 0.60),
            r: 0.0125,
            iris: &[0x4a3a30],
            pupil: ROUND,
            open: [0.80, 0.46],
            slant: 0.1,
        },
        hard: Box::new(move |level, coat, shape| {
            let skin = [0xc59484, 0xc59484, 0x8a4a2a][coat];
            let mut all = hooves(&hard_bones, 0.040, true, 0x3d302a, level);
            all.push(bar(
                HEAD as u8,
                &[(v(0.0, 0.415, 0.705), 0.052), (v(0.0, 0.405, 0.742), 0.056)],
                [12, 8, 5][level],
                0.98,
                [hex(skin), hex([0xd3a092, 0xd3a092, 0x7a4a3a][coat])],
            ));
            if level < 2 {
                all.extend(nostrils(shape, v(0.020, 0.407, 0.741), v(0.009, 0.014, 0.006)));
                // the curl of the tail
                let curl: Vec<(Vec3, f32)> = (0..12)
                    .map(|i| {
                        let t = i as f32 / 11.0;
                        let turn = t * 8.2;
                        (v(0.032 * turn.sin() * t.min(0.4) * 2.5, 0.60 + 0.032 * turn.cos() * t.min(0.4) * 2.5 - 0.02 * t, -0.545 - 0.075 * t), 0.014 - 0.010 * t)
                    })
                    .collect();
                all.push(bar(TAIL as u8, &curl, if level == 0 { 6 } else { 4 }, 1.0, [hex(skin), hex(skin)]));
            }
            const WIDE: &[f32] = &[0.045, 0.062, 0.060, 0.040, 0.004];
            all.extend(ears(v(0.080, 0.625, 0.480), v(0.140, 0.605, 0.640), v(0.25, -1.0, 0.0), WIDE, 0.35, [skin, 0xb57a6a]));
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 0.365, 0.720), v(0.052, 0.408, 0.600), 0.0036, hex(0x4a2620)));
            }
            all
        }),
        coats: 3,
    }
}

fn chicken() -> Model {
    let wing = leg([[0.055, 0.29, 0.055], [0.07, 0.28, 0.02], [0.07, 0.27, -0.03], [0.065, 0.26, -0.08], [0.06, 0.26, -0.12]], [0.0, 0.0]);
    let hind = leg(
        [[0.038, 0.215, -0.010], [0.052, 0.165, 0.040], [0.048, 0.100, -0.012], [0.048, 0.016, 0.004], [0.048, 0.0, 0.010]],
        [0.95, -1.35],
    );
    let bones = Bones {
        joints: joints(
            [0.245, -0.01],
            [0.25, 0.02],
            [0.26, -0.05],
            [[0.285, 0.075], [0.325, 0.105], [0.37, 0.12]],
            [[0.29, -0.125], [0.36, -0.18]],
            v(0.02, 0.38, 0.12),
            &wing,
            &hind,
        ),
        fore: wing,
        hind,
        mouth: v(0.0, 0.372, 0.178),
        height: 0.18,
    };
    let mut c = Clay::new(0.03);
    c.mid(CHEST, [0.235, 0.050], 0.080, [0.245, 0.0], 0.090, 0.86);
    c.mid(TRUNK, [0.245, 0.0], 0.090, [0.260, -0.06], 0.075, 0.88);
    c.mid(RUMP, [0.265, -0.07], 0.070, [0.292, -0.135], 0.036, 0.9);
    c.pair(LEGS + 8, v(0.040, 0.215, -0.005), 0.050, v(0.050, 0.165, 0.028), 0.028, 0.75, 1.0);
    c.flows = 0.02;
    c.pair(LEGS + 9, v(0.052, 0.165, 0.035), 0.024, v(0.048, 0.105, -0.008), 0.010, 1.0, 0.5);
    c.pair(LEGS + 10, v(0.048, 0.100, -0.012), 0.0085, v(0.048, 0.016, 0.002), 0.0075, 1.0, 0.3);
    c.mid(NECK, [0.275, 0.070], 0.055, [0.325, 0.105], 0.036, 0.9);
    c.mid(NAPE, [0.325, 0.105], 0.036, [0.365, 0.120], 0.027, 0.92);
    c.mid(HEAD, [0.380, 0.125], 0.027, [0.382, 0.140], 0.024, 0.92);
    c.flows = 0.008;
    c.pair(LEGS, v(0.068, 0.268, 0.030), 0.050, v(0.062, 0.262, -0.095), 0.022, 0.36, 1.0);
    Model {
        bones,
        clay: c,
        cell: 0.0062,
        most: [1700, 520, 150],
        paint: Box::new(|p, _, coat| {
            let body = [hex(0x9c5c2c), hex(0xddd3bf), hex(0x2b2622), hex(0xa8481f)][coat];
            let wing = [hex(0x74401f), hex(0xc9bda6), hex(0x1d1a18), hex(0x4a1f14)][coat];
            let neck = [hex(0xb87a3a), hex(0xe6dcc8), hex(0x6d5a3c), hex(0xd98f35)][coat];
            let mut c = body;
            c = c.lerp(neck, rise(0.285, 0.33, p.y) * rise(0.03, 0.07, p.z));
            c = c.lerp(wing, 0.85 * rise(0.062, 0.072, p.x.abs()));
            if coat == 3 {
                c = c.lerp(hex(0x16211b), rise(0.22, 0.18, p.y) + rise(-0.05, -0.10, p.z));
            }
            // feathers lie over each other
            let row = (p.z * 210.0 + (p.y * 260.0).sin() * 1.2 + p.x.abs() * 60.0).sin();
            c *= 0.88 + 0.12 * row;
            // bare legs, and a red face
            c = c.lerp(hex(0xc48a2c), rise(0.125, 0.105, p.y));
            c = c.lerp(hex(0x9c2a1c), 0.85 * rise(0.142, 0.150, p.z) * rise(0.35, 0.36, p.y));
            c
        }),
        eyes: Eyes {
            near: v(0.022, 0.390, 0.143),
            looks: v(1.0, 0.10, 0.25),
            r: 0.0056,
            iris: &[0xb5601c],
            pupil: ROUND,
            open: [0.95, 0.86],
            slant: 0.0,
        },
        hard: Box::new(move |level, coat, _| {
            let (red, horn) = (hex(0xa82a1c), hex(0xd2a04a));
            let head = HEAD as u8;
            let cock = coat == 3;
            let big = if cock { 1.6 } else { 1.0 };
            let mut all = Vec::new();
            all.push(bar(head, &[(v(0.0, 0.381, 0.156), 0.0105), (v(0.0, 0.377, 0.172), 0.007), (v(0.0, 0.369, 0.184), 0.001)], [7, 5, 4][level], 0.8, [horn, horn * 0.8]));
            for i in 0..[4, 2, 1][level] {
                let at = v(0.0, 0.408 + 0.006 * (big - 1.0), 0.150 - 0.013 * i as f32 * if level == 0 { 1.0 } else { 1.6 });
                let high = (0.016 - 0.002 * (i as f32 - 1.0).abs()) * big;
                all.push(ball(head, at, v(0.0035, high, 0.008 * big), (6, 4), red));
            }
            all.extend(mirrored(|s, _| vec![ball(super::shape::LOOSE, at_side(v(0.008, 0.352, 0.152), s), v(0.004, 0.012 * big, 0.007), (5, 4), red)]));
            // the tail: feathers in a fan, long and bent for a cock
            let tone = [hex(0x4a2a18), hex(0xcfc4ad), hex(0x171412), hex(0x14241c)][coat];
            let fan: &[f32] = if level == 0 { &[-1.0, -0.6, -0.2, 0.2, 0.6, 1.0] } else { &[-0.7, 0.0, 0.7] };
            for &x in fan {
                let long = if cock { 0.20 } else { 0.125 } * (1.0 - 0.2 * x.abs());
                let foot = v(x * 0.016, 0.292, -0.128);
                let tip = foot + v(x * 0.045, long * 0.85, -long * if cock { 0.55 } else { 0.62 });
                const FEATHER: &[f32] = &[0.010, 0.018, 0.021, 0.019, 0.007];
                all.push(leaf(TAIL as u8, [foot, tip], v(1.0, 0.0, x * 0.3), FEATHER, 0.25, [tone, tone * 1.1]));
            }
            if cock && level < 2 {
                for x in [-1.0, 1.0] {
                    let sickle = [
                        (v(x * 0.010, 0.31, -0.13), 0.008),
                        (v(x * 0.022, 0.43, -0.20), 0.012),
                        (v(x * 0.034, 0.47, -0.28), 0.011),
                        (v(x * 0.042, 0.42, -0.345), 0.008),
                        (v(x * 0.046, 0.34, -0.365), 0.002),
                    ];
                    all.push(bar(TAIL as u8, &smooth(&sickle, if level == 0 { 4 } else { 1 }), 5, 0.35, [tone, hex(0x24443a)]));
                }
            }
            // three toes forward and one back
            all.extend(mirrored(|s, k| {
                let joint = (LEGS + (k + 2) * 4 + 3) as u8;
                let ways: &[(f32, f32)] = if level == 2 { &[(0.0, 0.036)] } else { &[(-0.018, 0.034), (0.0, 0.042), (0.018, 0.034), (0.0, -0.022)] };
                ways.iter()
                    .map(|&(x, z)| {
                        let foot = at_side(v(0.048, 0.0, 0.004), s);
                        let toe = [(foot + v(0.0, 0.010, 0.0), 0.0068), (foot + v(x * 0.6, 0.006, z * 0.6), 0.0055), (foot + v(x, 0.002, z), 0.0018)];
                        bar(joint, &toe, if level == 0 { 5 } else { 3 }, 1.0, [hex(0xc48a2c), hex(0x8f6420)])
                    })
                    .collect()
            }));
            all
        }),
        coats: 4,
    }
}

fn dog() -> Model {
    let fore = leg(
        [[0.056, 0.47, 0.205], [0.060, 0.325, 0.158], [0.060, 0.155, 0.172], [0.061, 0.042, 0.178], [0.062, 0.0, 0.200]],
        [-0.8, 1.5],
    );
    let hind = leg(
        [[0.056, 0.46, -0.235], [0.068, 0.32, -0.165], [0.061, 0.178, -0.308], [0.061, 0.042, -0.282], [0.062, 0.0, -0.258]],
        [0.95, -1.1],
    );
    let bones = Bones {
        joints: joints(
            [0.45, -0.03],
            [0.445, 0.05],
            [0.46, -0.12],
            [[0.485, 0.205], [0.565, 0.28], [0.635, 0.33]],
            [[0.50, -0.30], [0.60, -0.40]],
            v(0.045, 0.672, 0.352),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.583, 0.505),
        height: 0.42,
    };
    let mut c = Clay::new(0.036);
    c.mid(CHEST, [0.430, 0.165], 0.112, [0.420, 0.03], 0.105, 0.76);
    c.mid(CHEST, [0.415, 0.225], 0.065, [0.42, 0.19], 0.07, 0.85);
    c.mid(TRUNK, [0.430, 0.02], 0.102, [0.460, -0.12], 0.076, 0.80);
    c.mid(RUMP, [0.462, -0.14], 0.080, [0.462, -0.24], 0.074, 0.88);
    c.pair(LEGS, v(0.054, 0.475, 0.165), 0.055, v(0.060, 0.365, 0.18), 0.038, 0.6, 1.0);
    c.pair(LEGS + 8, v(0.053, 0.45, -0.232), 0.070, v(0.066, 0.345, -0.188), 0.050, 0.6, 1.0);
    c.leg(LEGS, &fore, [0.036, 0.030, 0.0205, 0.0175, 0.016], 0.0155);
    c.leg(LEGS + 8, &hind, [0.052, 0.034, 0.0185, 0.0175, 0.016], 0.015);
    c.mid(NECK, [0.475, 0.19], 0.080, [0.565, 0.28], 0.060, 0.82);
    c.mid(NAPE, [0.565, 0.28], 0.060, [0.625, 0.325], 0.054, 0.88);
    c.flows = 0.02;
    c.mid(HEAD, [0.647, 0.345], 0.054, [0.645, 0.385], 0.047, 0.98);
    c.mid(HEAD, [0.628, 0.405], 0.036, [0.615, 0.485], 0.026, 0.92);
    c.mid(HEAD, [0.600, 0.395], 0.024, [0.594, 0.475], 0.017, 0.95);
    c.flows = 0.03;
    c.mid(TAIL, [0.502, -0.295], 0.022, [0.60, -0.40], 0.015, 1.0);
    c.mid(TIP, [0.60, -0.40], 0.015, [0.715, -0.405], 0.007, 1.0);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0088,
        most: [3000, 850, 230],
        paint: Box::new(|p, out, coat| {
            let white = hex(0xe3d9c6);
            let mut c = [hex(0xa87440), hex(0x4a3222), hex(0x211c19), white][coat];
            match coat {
                0 => c = c.lerp(hex(0x5e3f26), 0.5 * rise(0.3, 0.9, out.y)),
                2 => {
                    // black, with tan legs and cheeks
                    let tan = hex(0x9c6230);
                    c = c.lerp(tan, rise(0.30, 0.24, p.y) + rise(0.625, 0.61, p.y) * rise(0.38, 0.42, p.z));
                }
                3 => c = c.lerp(hex(0x8f5327), rise(0.55, 0.60, clouds(p * 8.0 + v(4.0, 1.0, 2.0))) + rise(0.32, 0.36, p.z) * rise(0.012, 0.02, p.x.abs())),
                _ => {}
            }
            // a white chest and white feet
            if coat < 2 {
                c = c.lerp(white, rise(0.42, 0.36, p.y) * rise(0.17, 0.22, p.z) * rise(0.28, 0.34, p.y));
                c = c.lerp(white, 0.9 * rise(0.09, 0.05, p.y) + 0.8 * rise(-0.2, -0.8, out.y) * rise(0.28, 0.33, p.y));
                c = c.lerp(white, 0.7 * rise(0.44, 0.48, p.z) * rise(0.62, 0.60, p.y));
            }
            c * (0.9 + 0.2 * clouds(p * v(48.0, 48.0, 22.0)))
        }),
        eyes: Eyes {
            near: v(0.030, 0.660, 0.415),
            looks: v(0.60, 0.18, 1.0),
            r: 0.0108,
            iris: &[0x4a2712],
            pupil: ROUND,
            open: [0.86, 0.60],
            slant: 0.1,
        },
        hard: Box::new(move |level, coat, shape| {
            let foot = [hex(0xd9cdb8), hex(0xd9cdb8), hex(0x9c6230), hex(0xe3d9c6)][coat];
            let mut all = paws(&hard_bones, 0.0215, foot, level);
            all.push(ball(HEAD as u8, v(0.0, 0.6235, 0.501), v(0.0140, 0.0110, 0.0110), ([8, 6, 5][level], [6, 4, 3][level]), hex(BLACK)));
            const WIDE: &[f32] = &[0.020, 0.030, 0.033, 0.028, 0.014, 0.002];
            let ear = [0x7c5230, 0x38261a, 0x191513, 0x8f5327][coat];
            all.extend(ears(v(0.043, 0.682, 0.345), v(0.070, 0.585, 0.372), v(-1.0, 0.1, 0.1), WIDE, 0.3, [ear, ear]));
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 0.606, 0.506), v(0.026, 0.603, 0.418), 0.0022, hex(0x1a1210)));
            }
            all
        }),
        coats: 4,
    }
}

fn cat() -> Model {
    let fore = leg(
        [[0.026, 0.205, 0.108], [0.029, 0.145, 0.083], [0.029, 0.068, 0.093], [0.029, 0.019, 0.096], [0.030, 0.0, 0.107]],
        [-0.8, 1.4],
    );
    let hind = leg(
        [[0.027, 0.205, -0.122], [0.036, 0.145, -0.080], [0.031, 0.082, -0.158], [0.031, 0.019, -0.145], [0.031, 0.0, -0.133]],
        [0.95, -1.1],
    );
    let bones = Bones {
        joints: joints(
            [0.20, -0.02],
            [0.20, 0.02],
            [0.205, -0.06],
            [[0.215, 0.11], [0.243, 0.14], [0.268, 0.162]],
            [[0.215, -0.165], [0.25, -0.255]],
            v(0.022, 0.303, 0.17),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 0.248, 0.222),
        height: 0.20,
    };
    let mut c = Clay::new(0.02);
    c.mid(CHEST, [0.192, 0.085], 0.047, [0.190, 0.01], 0.047, 0.82);
    c.mid(TRUNK, [0.192, 0.0], 0.048, [0.200, -0.07], 0.045, 0.86);
    c.mid(RUMP, [0.203, -0.085], 0.046, [0.203, -0.128], 0.042, 0.88);
    c.pair(LEGS, v(0.026, 0.205, 0.088), 0.026, v(0.029, 0.16, 0.092), 0.019, 0.7, 1.0);
    c.pair(LEGS + 8, v(0.026, 0.20, -0.120), 0.037, v(0.034, 0.155, -0.092), 0.026, 0.65, 1.0);
    c.leg(LEGS, &fore, [0.019, 0.0155, 0.0115, 0.0105, 0.010], 0.0098);
    c.leg(LEGS + 8, &hind, [0.028, 0.018, 0.0108, 0.0105, 0.010], 0.0092);
    c.mid(NECK, [0.212, 0.10], 0.040, [0.243, 0.14], 0.031, 0.86);
    c.mid(NAPE, [0.243, 0.14], 0.031, [0.265, 0.160], 0.029, 0.92);
    c.flows = 0.011;
    c.mid(HEAD, [0.275, 0.172], 0.034, [0.273, 0.188], 0.031, 1.04);
    c.pair(HEAD, v(0.017, 0.262, 0.182), 0.018, v(0.008, 0.259, 0.207), 0.0095, 1.0, 1.0);
    c.pair(HEAD, v(0.0065, 0.2635, 0.206), 0.0125, v(0.0060, 0.2630, 0.2135), 0.0105, 1.0, 1.0);
    c.mid(HEAD, [0.274, 0.205], 0.012, [0.271, 0.2165], 0.0065, 1.0);
    c.mid(HEAD, [0.252, 0.198], 0.012, [0.251, 0.209], 0.007, 1.0);
    c.flows = 0.016;
    c.mid(TAIL, [0.215, -0.160], 0.0135, [0.25, -0.255], 0.0115, 1.0);
    c.mid(TIP, [0.25, -0.255], 0.0115, [0.355, -0.285], 0.0095, 1.0);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.0046,
        most: [2200, 650, 180],
        paint: Box::new(|p, out, coat| {
            let white = hex(0xe8dfd0);
            let mut c = [hex(0x857767), hex(0xb8702f), hex(0x1b1816), white][coat];
            // stripes round the body, the legs and the tail
            let stripe = |dark: Vec3, c: Vec3| {
                let along = if p.y < 0.13 || p.z < -0.17 { p.y * 260.0 } else { p.z * 150.0 + (p.y * 90.0).sin() };
                c.lerp(dark, 0.75 * rise(0.15, 0.75, along.sin()) * rise(-0.5, 0.2, out.y + 0.3))
            };
            match coat {
                0 => c = stripe(hex(0x3a322b), c),
                1 => c = stripe(hex(0x8a4a1b), c),
                3 => c = c.lerp(hex(0x35302c), rise(0.54, 0.58, clouds(p * 15.0 + v(2.0, 5.0, 3.0)))),
                _ => {}
            }
            if coat < 2 {
                c = c.lerp(white, 0.85 * rise(-0.1, -0.7, out.y) * rise(0.12, 0.15, p.y));
                c = c.lerp(white, 0.9 * rise(0.265, 0.255, p.y) * rise(0.185, 0.20, p.z) + 0.9 * rise(0.03, 0.02, p.y));
            }
            c * (0.92 + 0.16 * clouds(p * v(90.0, 90.0, 45.0)))
        }),
        eyes: Eyes {
            near: v(0.0170, 0.283, 0.213),
            looks: v(0.42, 0.10, 1.0),
            r: 0.0080,
            iris: &[0x7d8a3a, 0x94742c, 0xa08c38, 0x6f8a94],
            pupil: SLIT,
            open: [0.90, 0.62],
            slant: 0.22,
        },
        hard: Box::new(move |level, coat, shape| {
            let coats = [0x6d6053, 0xa5622a, 0x171412, 0xe8dfd0];
            let foot = [hex(0xe8dfd0), hex(0xe8dfd0), hex(0x1b1816), hex(0xe8dfd0)][coat];
            let mut all = paws(&hard_bones, 0.0125, foot, level);
            if level < 2 {
                all.push(ball(HEAD as u8, on(shape, v(0.0, 0.2715, 0.226), 0.002).0, v(0.0036, 0.0026, 0.0022), (6, 4), hex(0xa0605a)));
            }
            const WIDE: &[f32] = &[0.0155, 0.0140, 0.0105, 0.0060, 0.0008];
            all.extend(ears(v(0.0215, 0.297, 0.176), v(0.031, 0.338, 0.171), v(0.3, 0.0, 1.0), WIDE, 0.5, [coats[coat], 0xa67a6c]));
            if level == 0 {
                all.extend(whiskers(shape, v(0.012, 0.264, 0.213), 0.046));
                all.push(lips(shape, HEAD as u8, v(0.0, 0.2590, 0.2230), v(0.012, 0.2585, 0.207), 0.0007, hex(0x1a1210)));
            }
            all
        }),
        coats: 4,
    }
}

/// The horse's own colour comes from whoever keeps it: its skin only says how light or dark each part is.
fn horse() -> Model {
    let fore = leg(
        [[0.155, 1.09, 0.44], [0.162, 0.80, 0.365], [0.158, 0.455, 0.39], [0.158, 0.155, 0.380], [0.158, 0.0, 0.445]],
        [-0.75, 1.75],
    );
    let hind = leg(
        [[0.155, 1.10, -0.50], [0.195, 0.83, -0.345], [0.168, 0.545, -0.655], [0.160, 0.155, -0.600], [0.160, 0.0, -0.535]],
        [0.95, -1.1],
    );
    let bones = Bones {
        joints: joints(
            [1.10, -0.05],
            [1.10, 0.15],
            [1.12, -0.25],
            [[1.20, 0.46], [1.42, 0.68], [1.655, 0.885]],
            [[1.30, -0.745], [1.02, -0.86]],
            v(0.052, 1.775, 0.925),
            &fore,
            &hind,
        ),
        fore,
        hind,
        mouth: v(0.0, 1.275, 1.275),
        height: 0.90,
    };
    let mut c = Clay::new(0.10);
    c.mid(CHEST, [1.06, 0.31], 0.285, [1.055, 0.02], 0.315, 0.82);
    c.mid(CHEST, [1.33, 0.26], 0.085, [1.31, 0.05], 0.08, 0.8);
    c.mid(CHEST, [1.02, 0.46], 0.185, [1.0, 0.36], 0.18, 0.95);
    c.mid(TRUNK, [1.06, 0.02], 0.315, [1.095, -0.30], 0.285, 0.90);
    c.mid(RUMP, [1.14, -0.34], 0.255, [1.165, -0.50], 0.225, 0.98);
    c.mid(RUMP, [1.18, -0.54], 0.18, [1.15, -0.64], 0.13, 1.05);
    c.pair(LEGS, v(0.145, 1.12, 0.36), 0.175, v(0.16, 0.90, 0.40), 0.115, 0.55, 1.0);
    c.pair(LEGS + 8, v(0.14, 1.08, -0.50), 0.215, v(0.188, 0.87, -0.41), 0.145, 0.58, 1.0);
    c.leg(LEGS, &fore, [0.12, 0.088, 0.056, 0.043, 0.036], 0.035);
    c.leg(LEGS + 8, &hind, [0.15, 0.105, 0.060, 0.044, 0.036], 0.038);
    c.pair(LEGS + 9, v(0.192, 0.80, -0.40), 0.095, v(0.175, 0.66, -0.55), 0.055, 0.7, 0.6);
    c.mid(NECK, [1.15, 0.42], 0.225, [1.41, 0.67], 0.165, 0.56);
    c.mid(NAPE, [1.41, 0.67], 0.165, [1.635, 0.875], 0.118, 0.60);
    c.flows = 0.05;
    c.mid(HEAD, [1.675, 0.935], 0.103, [1.60, 1.015], 0.103, 0.78);
    c.mid(HEAD, [1.60, 1.015], 0.098, [1.425, 1.17], 0.060, 0.78);
    c.mid(HEAD, [1.42, 1.17], 0.059, [1.355, 1.235], 0.054, 0.95);
    c.pair(HEAD, v(0.040, 1.57, 0.985), 0.078, v(0.030, 1.49, 1.07), 0.045, 0.55, 1.0);
    c.mid(TAIL, [1.295, -0.735], 0.050, [1.02, -0.86], 0.068, 0.85);
    c.mid(TIP, [1.02, -0.86], 0.068, [0.55, -0.875], 0.036, 0.80);
    let hard_bones = bones.clone();
    Model {
        bones,
        clay: c,
        cell: 0.021,
        most: [4600, 1400, 360],
        paint: Box::new(|p, out, _| {
            let hair = 0.06;
            let mut light: f32 = 0.92;
            light *= 1.0 - 0.10 * rise(0.2, 0.9, out.y);
            light *= 1.0 + 0.12 * rise(-0.2, -0.9, out.y) * rise(0.7, 0.8, p.y);
            // dark below the knees, and round the nose
            light *= 1.0 - 0.62 * rise(0.58, 0.40, p.y);
            light *= 1.0 - 0.5 * rise(1.19, 1.25, p.z);
            light = light + (hair - light) * rise(-0.735, -0.765, p.z);
            light *= 0.93 + 0.14 * clouds(p * v(20.0, 20.0, 11.0));
            Vec3::splat(light)
        }),
        eyes: Eyes {
            near: v(0.085, 1.605, 1.045),
            looks: v(1.0, 0.10, 0.40),
            r: 0.0270,
            iris: &[0x1f0f07],
            pupil: LIES,
            open: [0.94, 0.55],
            slant: 0.08,
        },
        hard: Box::new(move |level, _, shape| {
            let mut all = hooves(&hard_bones, 0.062, false, 0x4a4038, level);
            if level < 2 {
                all.extend(nostrils(shape, v(0.032, 1.375, 1.278), v(0.011, 0.017, 0.012)));
            }
            const WIDE: &[f32] = &[0.024, 0.036, 0.036, 0.024, 0.003];
            all.extend(ears(v(0.050, 1.755, 0.920), v(0.068, 1.905, 0.945), v(0.35, 0.0, 1.0), WIDE, 0.6, [0xe0e0e0, 0x9a9a9a]));
            // the mane falls over to one side, in locks
            let dark = Vec3::splat(0.05);
            let locks = [25, 11, 5][level];
            let falls: &[(f32, f32)] = if level == 0 {
                &[(-0.030, 0.0), (0.004, 0.02), (0.055, -0.03), (0.095, -0.11), (0.110, -0.19), (0.112, -0.27)]
            } else {
                &[(-0.030, 0.0), (0.030, 0.0), (0.110, -0.15), (0.112, -0.26)]
            };
            let rows: Vec<Vec<Vec3>> = falls
                .iter()
                .map(|&(x, down)| {
                    (0..locks)
                        .map(|k| {
                            let t = k as f32 / (locks - 1) as f32;
                            let crest = v(0.0, 1.375, 0.355).lerp(v(0.0, 1.770, 0.870), t)
                                + Vec3::Y * 0.030 * (t * std::f32::consts::PI).sin();
                            // (shorter at the withers and behind the ears, and no two locks as long)
                            let long = (0.62 + 0.38 * (t * std::f32::consts::PI).sin()) * (0.86 + 0.16 * (k as f32 * 2.1).sin());
                            crest + v(x * (1.0 - 0.28 * t), down * if down < 0.0 { long } else { 1.0 }, -0.06 * down)
                        })
                        .collect()
                })
                .collect();
            all.push(hair(shape, &rows, 0.014, 0.008, [dark * 1.5, dark * 0.9]));
            if level < 2 {
                let forelock = [(v(0.0, 1.765, 0.895), 0.030), (v(0.0, 1.775, 0.965), 0.030), (v(0.004, 1.715, 1.045), 0.024), (v(0.010, 1.62, 1.115), 0.005)];
                all.push(bar(HEAD as u8, &forelock, 6, 1.0, [dark * 1.4, dark]));
            }
            if level == 0 {
                all.push(lips(shape, HEAD as u8, v(0.0, 1.325, 1.285), v(0.044, 1.385, 1.180), 0.0045, hex(0x1a1210)));
            }
            all
        }),
        coats: 1,
    }
}

fn make(model: Model) -> Made {
    let Model { bones, clay, cell, most, paint, eyes, hard, coats } = model;
    let head = bones.joints[HEAD];
    let size = bones.height;
    let shape = Shape { lumps: clay.lumps, uneven: clay.uneven };
    let plain = skin(&shape, cell, &most, |p| {
        // more for the head, and for what is thin
        let face = 1.0 + 5.0 * rise(size * 0.55, size * 0.25, p.distance(head));
        let low = 1.0 + 7.0 * rise(size * 0.75, size * 0.55, p.y);
        face.max(low)
    });
    let skins = (0..coats)
        .map(|coat| {
            plain
                .iter()
                .enumerate()
                .map(|(level, plain)| {
                    let mut all = plain.clone();
                    for ((colour, &at), &out) in all.colour.iter_mut().zip(&all.at).zip(&all.out) {
                        *colour *= paint(at, out, coat).max(Vec3::ZERO);
                    }
                    let looks = if level < 2 { eyes.skins(&shape, coat, level == 0, &paint) } else { Vec::new() };
                    for part in hard(level, coat, &shape).into_iter().chain(looks) {
                        all.join(part.held(&shape));
                    }
                    all
                })
                .collect()
        })
        .collect();
    Made { bones, skins, eye: (eyes.near, eyes.r) }
}

fn model(kind: Kind) -> Model {
    match kind {
        Kind::Deer => deer(),
        Kind::Boar => boar(),
        Kind::Rabbit => rabbit(),
        Kind::Wolf => wolf(),
        Kind::Sheep => sheep(),
        Kind::Cow => cow(),
        Kind::Chicken => chicken(),
        Kind::Pig => pig(),
        Kind::Dog => dog(),
        Kind::Cat => cat(),
        Kind::Horse => horse(),
    }
}

/// Sculpts an animal, which takes a while.
pub(crate) fn made(kind: Kind) -> Made {
    make(model(kind))
}

/// Only its bones, which takes no time.
pub(crate) fn bones(kind: Kind) -> Bones {
    model(kind).bones
}
