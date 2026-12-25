//! What the skinned figures (`character_art.rs`) wear over the body from `people.glb`: a tunic or
//! a gown that hangs from the waist and is pushed along by the legs, a belt, and the tops of the
//! boots and sleeves. They are sewn onto the body's own meshes, so they cost no extra drawing.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::f32::consts::TAU;

/// The bones of the skirt, after those of the skeleton: the front from the hips to the knees and
/// from the knees down, and the back likewise.
pub(crate) const SKIRT: [Vec3; 4] = [HIP, KNEE, HIP, KNEE];
/// The bone each of them hangs from (`None`: the pelvis).
pub(crate) const HANGS_FROM: [Option<usize>; 4] = [None, Some(0), None, Some(2)];

const HIP: Vec3 = Vec3::new(0.0, 0.938, -0.034);
const KNEE: Vec3 = Vec3::new(0.0, 0.528, -0.034);
/// How long the thigh is, and the leg below the knee.
pub(crate) const THIGH: f32 = 0.41;
pub(crate) const SHIN: f32 = 0.528;
/// How many times a cloth's picture repeats in a metre (as on the body).
const WEAVE: f32 = 1.56;

/// A leg: how far the thigh swings forward and how far the knee bends, in radians.
pub(crate) type Leg = (f32, f32);

/// The numbers of the skeleton's bones in the body's meshes (left, then right).
#[derive(Clone, Copy)]
pub(crate) struct Bones {
    pub pelvis: u16,
    pub torso: u16,
    pub shin: [u16; 2],
    pub fore: [u16; 2],
    pub arm: [u16; 2],
    /// The first of the skirt's four.
    pub skirt: u16,
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the hips sink below their height when standing, so that the lower foot is on the ground.
pub(crate) fn sink(legs: &[Leg; 2], thigh: f32, shin: f32) -> f32 {
    let reach = legs.map(|(swing, knee)| {
        let foot = swing - knee;
        // the heel and the ball of the foot
        let below = |ahead: f32| shin * foot.cos() - ahead * foot.sin();
        thigh * swing.cos() + below(-0.08).max(below(0.15))
    });
    thigh + shin - reach[0].max(reach[1])
}

/// How the skirt's bones turn (forwards, in radians): it hangs straight down until a leg pushes it.
pub(crate) fn drape(legs: &[Leg; 2]) -> [f32; 4] {
    let knees = legs.map(|(swing, _)| THIGH * swing.sin());
    let ankles = legs.map(|(swing, knee)| THIGH * swing.sin() + SHIN * (swing - knee).sin());
    let push = |v: f32| 0.5 * (v + (v * v + 0.0009).sqrt());
    // seated, the whole skirt lies on the thighs and hangs from the knees
    let sits = smooth(0.75, 1.3, legs[0].0.min(legs[1].0));
    let seated = (
        0.5 * (legs[0].0 + legs[1].0),
        0.5 * (legs[0].0 - legs[0].1 + legs[1].0 - legs[1].1),
    );
    let half = |side: f32| {
        let far = |v: [f32; 2]| (v[0] * side).max(v[1] * side);
        let knee = push(far(knees) + 0.075 - 0.205);
        let ankle = push(far(ankles) + 0.07 - 0.28);
        let upper = side * (knee / THIGH).min(1.0).asin();
        let lower = side * ((ankle - knee) / SHIN).clamp(-1.0, 1.0).asin();
        let upper = upper + (seated.0 - upper) * sits;
        let lower = lower + (seated.1 - lower) * sits;
        [upper, lower - upper]
    };
    let ([a, b], [c, d]) = (half(1.0), half(-1.0));
    [a, b, c, d]
}

/// One round of a piece of cloth: its height, half its width and depth, and its middle.
#[derive(Clone, Copy)]
struct Round {
    y: f32,
    size: Vec2,
    at: Vec2,
}

const fn round(y: f32, x: f32, z: f32, at: [f32; 2]) -> Round {
    Round { y, size: Vec2::new(x, z), at: Vec2::new(at[0], at[1]) }
}

type Weights = ([u16; 4], [f32; 4]);

/// How a round of cloth differs at an angle: how far it stands out, how light it is, and how much
/// higher it is there.
struct Shape {
    out: f32,
    light: f32,
    up: f32,
}

const fn plain(light: f32) -> Shape {
    Shape { out: 0.0, light, up: 0.0 }
}

#[derive(Default)]
struct Cloth {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Cloth {
    /// Cloth round the body, from its first round down to its last (or, turned up, the inside).
    /// `fold` gives its shape at an angle (0 in front) and a height.
    fn wrap(
        &mut self,
        rounds: &[Round],
        sides: usize,
        fold: impl Fn(f32, f32) -> Shape,
        weights: impl Fn(f32, f32) -> Weights,
    ) {
        let start = self.positions.len() as u32;
        let at = |r: usize, c: usize| {
            let (round, angle) = (rounds[r], (c % sides) as f32 / sides as f32 * TAU);
            let (sin, cos) = angle.sin_cos();
            let shape = fold(angle, round.y);
            let out = 1.0 + shape.out;
            Vec3::new(
                round.at.x + round.size.x * sin * out,
                round.y + shape.up,
                round.at.y + round.size.y * cos * out,
            )
        };
        let mut down = 0.0;
        for r in 0..rounds.len() {
            if r > 0 {
                down += at(r, 0).distance(at(r - 1, 0));
            }
            let girth = TAU * (rounds[0].size.x + rounds[0].size.y) * 0.5;
            for c in 0..=sides {
                let angle = (c % sides) as f32 / sides as f32 * TAU;
                let along = at((r + 1).min(rounds.len() - 1), c) - at(r.saturating_sub(1), c);
                let across = at(r, c + 1) - at(r, c + sides - 1);
                let light = fold(angle, rounds[r].y).light;
                self.positions.push(at(r, c).to_array());
                self.normals.push(along.cross(across).normalize_or(Vec3::Y).to_array());
                self.uvs.push([c as f32 / sides as f32 * girth.max(0.2) * WEAVE, down * WEAVE]);
                self.colours.push([light, light, light, 1.0]);
                let (joints, shares) = weights(angle, rounds[r].y);
                self.joints.push(joints);
                self.weights.push(shares);
            }
        }
        let row = sides as u32 + 1;
        for r in 0..rounds.len() as u32 - 1 {
            for c in 0..sides as u32 {
                let a = start + r * row + c;
                self.indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }

    /// Sews it onto one of the body's meshes.
    fn onto(self, body: &mut Mesh) {
        // (the atlas coordinates of the distant figures are given out afterwards)
        body.remove_attribute(Mesh::ATTRIBUTE_UV_1);
        let cloth = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours)
            .with_inserted_attribute(
                Mesh::ATTRIBUTE_JOINT_INDEX,
                VertexAttributeValues::Uint16x4(self.joints),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, self.weights)
            .with_inserted_indices(Indices::U32(self.indices));
        if let Err(error) = body.merge(&cloth) {
            warn!("Could not dress the figures: {error}");
        }
    }
}

fn whole(bone: u16) -> Weights {
    ([bone, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
}

/// The waist, on the hips under the belt.
const WAIST: [Round; 5] = [
    round(0.985, 0.160, 0.125, [0.0, -0.024]),
    round(0.950, 0.184, 0.148, [0.0, -0.025]),
    round(0.890, 0.206, 0.163, [0.0, -0.028]),
    round(0.800, 0.224, 0.176, [0.0, -0.032]),
    round(0.690, 0.241, 0.190, [0.0, -0.034]),
];
/// A man's tunic ends above the knee; the last rounds are the inside of its hem.
const TUNIC: [Round; 3] = [
    round(0.565, 0.258, 0.206, [0.0, -0.034]),
    round(0.560, 0.250, 0.199, [0.0, -0.034]),
    round(0.660, 0.236, 0.185, [0.0, -0.034]),
];
const GOWN: [Round; 6] = [
    round(0.560, 0.262, 0.212, [0.0, -0.034]),
    round(0.420, 0.286, 0.238, [0.0, -0.034]),
    round(0.270, 0.312, 0.266, [0.0, -0.034]),
    round(0.105, 0.340, 0.296, [0.0, -0.034]),
    round(0.100, 0.330, 0.287, [0.0, -0.034]),
    round(0.240, 0.308, 0.262, [0.0, -0.034]),
];

/// How many sides a round has and how many folds fall in the skirt, for each level of detail.
const DETAIL: [(usize, f32, usize); 3] = [(66, 11.0, 16), (32, 8.0, 10), (12, 0.0, 6)];

fn skirt(level: usize, gown: bool, bones: &Bones) -> Cloth {
    let (sides, folds, _) = DETAIL[level];
    let mut rounds = WAIST.to_vec();
    if gown {
        rounds.extend(GOWN);
    } else {
        rounds.extend(TUNIC);
    }
    let mut cloth = Cloth::default();
    let (pelvis, first) = (bones.pelvis, bones.skirt);
    cloth.wrap(
        &rounds,
        sides,
        |angle, y| {
            if folds == 0.0 {
                return plain(0.93);
            }
            let deep = smooth(0.95, 0.50, y);
            // (folds of different widths)
            let wave = (angle * folds + 0.9 * (angle * 2.0).sin()).cos();
            Shape {
                out: 0.055 * deep * wave,
                light: 0.94 + 0.06 * wave - 0.13 * deep * (0.5 - 0.5 * wave),
                up: 0.0,
            }
        },
        |angle, y| {
            let front = 0.5 + 0.5 * angle.cos();
            let hangs = smooth(0.975, 0.80, y);
            let low = smooth(0.63, 0.41, y);
            if hangs < 1.0 {
                (
                    [pelvis, first, first + 2, 0],
                    [1.0 - hangs, hangs * front, hangs * (1.0 - front), 0.0],
                )
            } else {
                (
                    [first, first + 2, first + 1, first + 3],
                    [
                        (1.0 - low) * front,
                        (1.0 - low) * (1.0 - front),
                        low * front,
                        low * (1.0 - front),
                    ],
                )
            }
        },
    );
    cloth
}

/// Where the edge between the skin and the linen runs round the neck, by the angle from the front:
/// how far outside an ellipse, and how high.
fn neckline(angle: f32) -> (f32, f32) {
    const EDGE: [(f32, f32, f32); 7] = [
        (0.0, 0.0, 1.472),
        (28.0, -0.02, 1.484),
        (57.0, -0.07, 1.502),
        (102.0, 0.05, 1.504),
        (134.0, 0.27, 1.487),
        (158.0, 0.08, 1.481),
        (180.0, 0.02, 1.480),
    ];
    let turn = angle.to_degrees().rem_euclid(360.0);
    let turn = turn.min(360.0 - turn);
    let next = EDGE.iter().position(|edge| edge.0 >= turn).unwrap_or(EDGE.len() - 1).max(1);
    let (a, b) = (EDGE[next - 1], EDGE[next]);
    let share = ((turn - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    (a.1 + (b.1 - a.1) * share, a.2 + (b.2 - a.2) * share)
}

/// The skin with fingers that are half closed, as round the handle of a tool.
pub(crate) fn close_hands(body: &Mesh) -> Mesh {
    let mut mesh = body.clone();
    let mut turns = Vec::new();
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for (i, at) in positions.iter_mut().enumerate() {
            // (the fingers of the hand that hangs down begin at this height)
            let below = KNUCKLES - at[1];
            if below <= 0.0 || at[0].abs() < 0.30 {
                continue;
            }
            let side = 1.0_f32.copysign(at[0]);
            let angle = below / GRIP;
            let from = at[0].abs() - PALM;
            let (sin, cos) = angle.sin_cos();
            at[0] = side * (PALM + from * cos);
            at[1] = KNUCKLES - from * sin;
            turns.push((i, Quat::from_rotation_z(-side * angle)));
        }
    }
    if let Some(VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for (i, turn) in turns {
            normals[i] = (turn * Vec3::from(normals[i])).to_array();
        }
    }
    mesh
}

/// The fingers close round a line this far from the middle of the body, at the height of the
/// knuckles, at this distance.
const PALM: f32 = 0.287;
const KNUCKLES: f32 = 0.80;
const GRIP: f32 = 0.041;
/// The middle of what the hand holds, from the elbow.
pub(crate) const HELD: Vec3 = Vec3::new(PALM - 0.253, KNUCKLES - 1.166, 0.018);

/// The linen of the body with a tunic or a gown on it, and cuffs and a neckline.
pub(crate) fn sew_linen(body: &Mesh, level: usize, gown: bool, bones: &Bones) -> Mesh {
    let mut mesh = body.clone();
    slim_legs(&mut mesh, bones);
    let mut cloth = skirt(level, gown, bones);
    let sides = DETAIL[level].2;
    if level < 2 {
        for (side, fore) in [1.0, -1.0].into_iter().zip(bones.fore) {
            let at = [side * 0.285, -0.066];
            cloth.wrap(
                &[
                    round(1.000, 0.036, 0.038, at),
                    round(0.990, 0.047, 0.049, at),
                    round(0.905, 0.045, 0.050, at),
                    round(0.905, 0.034, 0.036, at),
                ],
                sides,
                |_, _| plain(0.95),
                |_, _| whole(fore),
            );
        }
        // a hem along the edge of the neckline
        let neck = |y: f32, wide: f32| round(y, 0.097 + wide, 0.078 + wide, [0.0, -0.053]);
        cloth.wrap(
            &[neck(0.012, -0.012), neck(0.013, 0.003), neck(0.0, 0.012), neck(-0.016, 0.012)],
            sides * 2,
            |angle, _| {
                let (out, up) = neckline(angle);
                Shape { out, light: 0.86, up }
            },
            |_, _| whole(bones.torso),
        );
    }
    cloth.onto(&mut mesh);
    mesh
}

/// The leather with a belt over the seam of the tunic and turned-down tops on the boots.
pub(crate) fn sew_leather(body: &Mesh, level: usize, bones: &Bones) -> Mesh {
    let mut mesh = body.clone();
    let sides = DETAIL[level].2;
    let mut cloth = Cloth::default();
    let waist = [0.0, -0.024];
    cloth.wrap(
        &[
            round(1.047, 0.160, 0.128, waist),
            round(1.040, 0.184, 0.149, waist),
            round(0.978, 0.192, 0.156, waist),
            round(0.970, 0.178, 0.143, waist),
        ],
        sides * 2,
        |_, _| plain(0.95),
        |_, _| ([bones.pelvis, bones.torso, 0, 0], [0.72, 0.28, 0.0, 0.0]),
    );
    for (side, shin) in [1.0, -1.0].into_iter().zip(bones.shin) {
        let at = [side * 0.1235, -0.082];
        cloth.wrap(
            &[
                round(0.350, 0.052, 0.058, at),
                round(0.345, 0.067, 0.074, at),
                round(0.260, 0.064, 0.071, at),
                round(0.255, 0.052, 0.058, at),
            ],
            sides,
            |_, _| plain(0.95),
            |_, _| whole(shin),
        );
    }
    cloth.onto(&mut mesh);
    mesh
}

/// The body's own tunic was cut in two round the legs, as wide breeches. Under a skirt the thighs
/// only need to be thighs.
pub(crate) fn slim_legs(mesh: &mut Mesh, bones: &Bones) {
    let on_arm: Vec<bool> = match (
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
    ) {
        (
            Some(VertexAttributeValues::Uint16x4(joints)),
            Some(VertexAttributeValues::Float32x4(weights)),
        ) => joints
            .iter()
            .zip(weights)
            .map(|(joints, weights)| {
                let arm: f32 = joints
                    .iter()
                    .zip(weights)
                    .filter(|(joint, _)| bones.arm.contains(joint) || bones.fore.contains(joint))
                    .map(|(_, weight)| weight)
                    .sum();
                arm > 0.3
            })
            .collect(),
        _ => return,
    };
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    for (at, on_arm) in positions.iter_mut().zip(on_arm) {
        if on_arm || at[1] > 0.95 || at[1] < 0.56 {
            continue;
        }
        let middle = Vec2::new(0.113_f32.copysign(at[0]), -0.041);
        let out = Vec2::new(at[0], at[2]) - middle;
        let far = out.length();
        let room = 0.068 + 0.034 * ((at[1] - 0.58) / 0.3).clamp(0.0, 1.0);
        if far <= room {
            continue;
        }
        let near = room + (far - room) * 0.1;
        let share = smooth(0.95, 0.86, at[1]);
        let to = middle + out * (1.0 + (near / far - 1.0) * share);
        (at[0], at[2]) = (to.x, to.y);
    }
}

/// Where a skinned mesh's corners are when its bones have these places (already times the inverse
/// of their places at rest).
pub(crate) fn bent(mesh: &Mesh, bones: &[Mat4]) -> Vec<Vec3> {
    let (
        Some(VertexAttributeValues::Float32x3(positions)),
        Some(VertexAttributeValues::Uint16x4(joints)),
        Some(VertexAttributeValues::Float32x4(weights)),
    ) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
        mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
    )
    else {
        return Vec::new();
    };
    positions
        .iter()
        .zip(joints)
        .zip(weights)
        .map(|((at, joints), weights)| {
            joints
                .iter()
                .zip(weights)
                .filter(|(_, weight)| **weight > 0.0)
                .map(|(&joint, &weight)| {
                    bones[usize::from(joint)].transform_point3(Vec3::from(*at)) * weight
                })
                .sum()
        })
        .collect()
}
