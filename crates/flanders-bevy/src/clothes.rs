//! What the skinned figures (`character_art.rs`) wear over the body from `people.glb`: a tunic or
//! a gown that hangs from the waist and is pushed along by the legs, a belt, and the tops of the
//! boots and sleeves. They are sewn onto the body's own meshes, so they cost no extra drawing.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

use crate::figure::{Geo, gear::PICTURE};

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
    pub head: u16,
    pub thigh: [u16; 2],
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

impl Round {
    fn wider(self, by: f32) -> Self {
        Self { size: self.size + by, ..self }
    }
}

pub(crate) type Weights = ([u16; 4], [f32; 4]);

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

/// Part of a round, from one angle to another (0 in front, a quarter turn to the left hand).
type Arc = (f32, f32);
const WHOLE: Arc = (0.0, TAU);

fn colour(hex: u32) -> [f32; 3] {
    let [r, g, b, _] = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8).to_linear().to_f32_array();
    [r, g, b]
}

const UNDYED: [f32; 3] = [1.0; 3];

/// A mesh with a skeleton while it is being sewn.
#[derive(Default, Clone)]
pub(crate) struct Cloth {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colours: Vec<[f32; 4]>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Cloth {
    /// One of the body's meshes, to cut and to sew on.
    pub(crate) fn of(mesh: &Mesh) -> Option<Self> {
        let (
            Some(VertexAttributeValues::Float32x3(positions)),
            Some(VertexAttributeValues::Float32x3(normals)),
            Some(VertexAttributeValues::Float32x2(uvs)),
            Some(VertexAttributeValues::Float32x4(colours)),
            Some(VertexAttributeValues::Uint16x4(joints)),
            Some(VertexAttributeValues::Float32x4(weights)),
            Some(indices),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
            mesh.attribute(Mesh::ATTRIBUTE_UV_0),
            mesh.attribute(Mesh::ATTRIBUTE_COLOR),
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX),
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT),
            mesh.indices(),
        )
        else {
            return None;
        };
        Some(Self {
            positions: positions.clone(),
            normals: normals.clone(),
            uvs: uvs.clone(),
            colours: colours.clone(),
            joints: joints.clone(),
            weights: weights.clone(),
            indices: indices.iter().map(|index| index as u32).collect(),
        })
    }

    pub(crate) fn mesh(&self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colours.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(self.joints.clone()))
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, self.weights.clone())
            .with_inserted_indices(Indices::U32(self.indices.clone()))
    }

    pub(crate) fn corners(&self) -> usize {
        self.positions.len()
    }

    pub(crate) fn places(&self) -> impl Iterator<Item = Vec3> {
        self.positions.iter().map(|&at| Vec3::from(at))
    }

    /// Where its corners are when the bones have these places (already times the inverse of their places at rest).
    pub(crate) fn bent(&self, bones: &[Mat4]) -> Vec<Vec3> {
        self.places()
            .zip(&self.joints)
            .zip(&self.weights)
            .map(|((at, joints), weights)| {
                joints
                    .iter()
                    .zip(weights)
                    .filter(|(_, weight)| **weight > 0.0)
                    .map(|(&joint, &weight)| bones[usize::from(joint)].transform_point3(at) * weight)
                    .sum()
            })
            .collect()
    }

    pub(crate) fn with(mut self, other: Self) -> Self {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.uvs.extend(other.uvs);
        self.colours.extend(other.colours);
        self.joints.extend(other.joints);
        self.weights.extend(other.weights);
        self.indices.extend(other.indices.into_iter().map(|index| index + base));
        self
    }

    /// Only the faces whose three corners pass, without what they leave behind.
    pub(crate) fn cut(&self, keep: impl Fn(Vec3) -> bool) -> Self {
        self.only(|cloth, corner| keep(Vec3::from(cloth.positions[corner])))
    }

    fn only(&self, keep: impl Fn(&Self, usize) -> bool) -> Self {
        let mut new = vec![u32::MAX; self.positions.len()];
        let mut out = Self::default();
        for face in self.indices.chunks_exact(3) {
            if !face.iter().all(|&corner| keep(self, corner as usize)) {
                continue;
            }
            for &corner in face {
                let i = corner as usize;
                if new[i] == u32::MAX {
                    new[i] = out.positions.len() as u32;
                    out.positions.push(self.positions[i]);
                    out.normals.push(self.normals[i]);
                    out.uvs.push(self.uvs[i]);
                    out.colours.push(self.colours[i]);
                    out.joints.push(self.joints[i]);
                    out.weights.push(self.weights[i]);
                }
                out.indices.push(new[i]);
            }
        }
        out
    }

    /// What lies where `inside` is above 0, with a clean edge: faces across it are cut through.
    pub(crate) fn clipped(&self, inside: impl Fn(Vec3) -> f32) -> Self {
        let deep: Vec<f32> = self.places().map(inside).collect();
        let mut out = self.only(|_, corner| deep[corner] > 0.0);
        for face in self.indices.chunks_exact(3) {
            let face: [usize; 3] = std::array::from_fn(|k| face[k] as usize);
            let kept = face.iter().filter(|&&corner| deep[corner] > 0.0).count();
            if kept == 0 || kept == 3 {
                continue;
            }
            let mut ring = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (face[k], face[(k + 1) % 3]);
                if deep[a] > 0.0 {
                    ring.push(out.copy(self, a, a, 0.0));
                }
                if (deep[a] > 0.0) != (deep[b] > 0.0) {
                    ring.push(out.copy(self, a, b, deep[a] / (deep[a] - deep[b])));
                }
            }
            for k in 1..ring.len() as u32 - 1 {
                out.indices.extend([ring[0], ring[k as usize], ring[k as usize + 1]]);
            }
        }
        out
    }

    /// Takes over a corner of another cloth, this far on the way to a second one.
    fn copy(&mut self, from: &Self, a: usize, b: usize, share: f32) -> u32 {
        fn between<const N: usize>(a: [f32; N], b: [f32; N], share: f32) -> [f32; N] {
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share)
        }
        self.positions.push(between(from.positions[a], from.positions[b], share));
        self.normals.push(Vec3::from(between(from.normals[a], from.normals[b], share)).normalize_or(Vec3::Y).to_array());
        self.uvs.push(between(from.uvs[a], from.uvs[b], share));
        self.colours.push(between(from.colours[a], from.colours[b], share));
        // (it moves with the nearer one)
        let near = if share < 0.5 { a } else { b };
        self.joints.push(from.joints[near]);
        self.weights.push(from.weights[near]);
        self.positions.len() as u32 - 1
    }

    /// How far to the front its surface is at this place, seen from there.
    pub(crate) fn front(&self, x: f32, y: f32) -> Option<f32> {
        let here = Vec2::new(x, y);
        self.indices
            .chunks_exact(3)
            .filter_map(|face| {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(self.positions[face[k] as usize]));
                let (ab, ac, off) = (b.xy() - a.xy(), c.xy() - a.xy(), here - a.xy());
                let det = ab.perp_dot(ac);
                let (u, v) = (off.perp_dot(ac) / det, ab.perp_dot(off) / det);
                (det.abs() > 1e-10 && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| a.z + u * (b.z - a.z) + v * (c.z - a.z))
            })
            .reduce(f32::max)
    }

    /// How much each corner hangs on these bones.
    fn share(&self, corner: usize, bones: &[u16]) -> f32 {
        self.joints[corner].iter().zip(self.weights[corner]).filter(|(joint, _)| bones.contains(joint)).map(|(_, weight)| weight).sum()
    }

    /// Moves its corners: to where, from where they are and which way they look.
    pub(crate) fn shaped(mut self, to: impl Fn(Vec3, Vec3) -> Vec3) -> Self {
        for (at, normal) in self.positions.iter_mut().zip(&self.normals) {
            *at = to(Vec3::from(*at), Vec3::from(*normal)).to_array();
        }
        self
    }

    /// Multiplies its colours by these.
    pub(crate) fn painted(mut self, tint: impl Fn(Vec3) -> [f32; 3]) -> Self {
        for (at, colour) in self.positions.iter().zip(&mut self.colours) {
            let tint = tint(Vec3::from(*at));
            for k in 0..3 {
                colour[k] = (colour[k] * tint[k]).min(1.0);
            }
        }
        self
    }

    /// The same in one tint, whatever it was before.
    pub(crate) fn evened(mut self, tint: [f32; 3]) -> Self {
        self.colours.fill([tint[0], tint[1], tint[2], 1.0]);
        self
    }

    /// A second skin over a part of this: how much of it there is at a place, and where a corner goes with so much.
    pub(crate) fn shell(&self, much: impl Fn(Vec3) -> f32, to: impl Fn(Vec3, Vec3, f32) -> Vec3) -> Self {
        let mut out = Self::default();
        let mut new = vec![u32::MAX; self.positions.len()];
        let much: Vec<f32> = self.places().map(much).collect();
        for face in self.indices.chunks_exact(3) {
            if face.iter().all(|&corner| much[corner as usize] < 0.03) {
                continue;
            }
            for &corner in face {
                let i = corner as usize;
                if new[i] == u32::MAX {
                    new[i] = out.positions.len() as u32;
                    out.positions.push(to(Vec3::from(self.positions[i]), Vec3::from(self.normals[i]), much[i]).to_array());
                    out.normals.push(self.normals[i]);
                    out.uvs.push(self.uvs[i]);
                    out.colours.push(self.colours[i]);
                    out.joints.push(self.joints[i]);
                    out.weights.push(self.weights[i]);
                }
                out.indices.push(new[i]);
            }
        }
        out
    }

    /// The same with one point of a picture everywhere.
    pub(crate) fn unwoven(mut self) -> Self {
        self.uvs.fill([0.5, 0.5]);
        self
    }

    /// Evens out its bumps where `much` is above 0, so many times.
    pub(crate) fn eased(mut self, times: usize, much: impl Fn(Vec3) -> f32) -> Self {
        let key = |at: &[f32; 3]| at.map(|v| (v * 20_000.0).round() as i32);
        let mut ids: HashMap<[i32; 3], usize> = HashMap::default();
        let mut spots: Vec<(Vec3, f32)> = Vec::new();
        let of: Vec<usize> = self
            .positions
            .iter()
            .map(|at| {
                *ids.entry(key(at)).or_insert_with(|| {
                    spots.push((Vec3::from(*at), much(Vec3::from(*at)).clamp(0.0, 1.0)));
                    spots.len() - 1
                })
            })
            .collect();
        for _ in 0..times {
            let mut sums = vec![(Vec3::ZERO, 0.0_f32); spots.len()];
            for face in self.indices.chunks_exact(3) {
                for k in 0..3 {
                    let (a, b) = (of[face[k] as usize], of[face[(k + 1) % 3] as usize]);
                    if spots[a].1 > 0.0 {
                        sums[a].0 += spots[b].0;
                        sums[a].1 += 1.0;
                    }
                }
            }
            for (spot, (sum, count)) in spots.iter_mut().zip(sums) {
                if count > 0.0 {
                    spot.0 = spot.0.lerp(sum / count, spot.1 * 0.6);
                }
            }
        }
        for (at, id) in self.positions.iter_mut().zip(of) {
            *at = spots[id].0.to_array();
        }
        self
    }

    /// Works out again which way its corners look, as one smooth surface where they lie together.
    pub(crate) fn smoothed(mut self) -> Self {
        let key = |at: &[f32; 3]| at.map(|v| (v * 20_000.0).round() as i32);
        let mut sums: HashMap<[i32; 3], Vec3> = HashMap::default();
        for face in self.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(self.positions[face[k] as usize]));
            let way = (b - a).cross(c - a);
            for &corner in face {
                *sums.entry(key(&self.positions[corner as usize])).or_default() += way;
            }
        }
        for (at, normal) in self.positions.iter().zip(&mut self.normals) {
            if let Some(way) = sums.get(&key(at)).and_then(|sum| sum.try_normalize()) {
                *normal = way.to_array();
            }
        }
        self
    }

    /// The same with its other side: for cloth that one looks under.
    fn lined(self, dark: f32) -> Self {
        let mut inside = self.clone();
        for normal in &mut inside.normals {
            *normal = normal.map(|v| -v);
        }
        for (at, normal) in inside.positions.iter_mut().zip(&inside.normals) {
            *at = (Vec3::from(*at) + Vec3::from(*normal) * 0.003).to_array();
        }
        for tint in &mut inside.colours {
            for part in &mut tint[..3] {
                *part *= dark;
            }
        }
        for face in inside.indices.chunks_exact_mut(3) {
            face.swap(1, 2);
        }
        self.with(inside)
    }

    /// A stiff thing that hangs on one bone.
    pub(crate) fn hang(&mut self, thing: Geo, bone: u16) {
        self.lay(thing, |_| whole(bone));
    }

    /// A thing that moves with the bones as its places tell.
    pub(crate) fn lay(&mut self, thing: Geo, weights: impl Fn(Vec3) -> Weights) {
        let base = self.positions.len() as u32;
        let (positions, normals, colours, indices) = thing.raw();
        for &at in positions {
            let (joints, shares) = weights(Vec3::from(at));
            self.joints.push(joints);
            self.weights.push(shares);
        }
        self.positions.extend(positions);
        self.normals.extend(normals);
        self.uvs.extend(thing.uvs());
        self.colours.extend(colours);
        self.indices.extend(indices.iter().map(|index| index + base));
    }

    /// Cloth round the body, from its first round down to its last (or, turned up, the inside).
    /// `fold` gives its shape at an angle (0 in front) and a height.
    fn wrap(&mut self, rounds: &[Round], sides: usize, fold: impl Fn(f32, f32) -> Shape, weights: impl Fn(f32, f32) -> Weights) {
        self.wrap_part(rounds, sides, WHOLE, UNDYED, fold, weights);
    }

    fn wrap_part(
        &mut self,
        rounds: &[Round],
        sides: usize,
        arc: Arc,
        dye: [f32; 3],
        fold: impl Fn(f32, f32) -> Shape,
        weights: impl Fn(f32, f32) -> Weights,
    ) {
        let start = self.positions.len() as u32;
        let closed = arc == WHOLE;
        let turn = |c: usize| arc.0 + (arc.1 - arc.0) * if closed { c % sides } else { c.min(sides) } as f32 / sides as f32;
        let at = |r: usize, c: usize| {
            let (round, angle) = (rounds[r], turn(c));
            let (sin, cos) = angle.sin_cos();
            let shape = fold(angle, round.y);
            let out = 1.0 + shape.out;
            Vec3::new(round.at.x + round.size.x * sin * out, round.y + shape.up, round.at.y + round.size.y * cos * out)
        };
        let mut down = 0.0;
        for r in 0..rounds.len() {
            if r > 0 {
                down += at(r, 0).distance(at(r - 1, 0));
            }
            // (thirds of a metre, so that what is stitched goes on all round)
            let girth = ((arc.1 - arc.0) * (rounds[0].size.x + rounds[0].size.y) * 1.5).round().max(1.0) / 3.0;
            for c in 0..=sides {
                let angle = turn(c);
                let along = at((r + 1).min(rounds.len() - 1), c) - at(r.saturating_sub(1), c);
                let before = if closed { c + sides - 1 } else { c.saturating_sub(1) };
                let across = at(r, c + 1) - at(r, before);
                let light = fold(angle, rounds[r].y).light;
                self.positions.push(at(r, c).to_array());
                self.normals.push(along.cross(across).normalize_or(Vec3::Y).to_array());
                self.uvs.push([c as f32 / sides as f32 * girth * WEAVE, down * WEAVE]);
                self.colours.push([dye[0] * light, dye[1] * light, dye[2] * light, 1.0]);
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

    /// Lays a texture on the back and the sleeves anew: round the body and up along it. (The model's own pictures lie
    /// every way, which shows on mail and on what is stitched.)
    fn rolled(self, bones: &Bones) -> Self {
        let arms = [bones.arm[0], bones.arm[1], bones.fore[0], bones.fore[1]];
        let place = |corner: usize| {
            let at = Vec3::from(self.positions[corner]);
            let (middle, girth) = if self.share(corner, &arms) > 0.5 {
                let t = ((1.401 - at.y) / 0.45).clamp(-0.2, 1.2);
                (Vec2::new((0.203 + 0.085 * t).copysign(at.x), -0.062), 1.0 / 3.0)
            } else {
                (Vec2::new(0.0, -0.030), 1.0)
            };
            let way = at.xz() - middle;
            Vec2::new(way.x.atan2(-way.y) / TAU * girth, 1.5 - at.y) * WEAVE
        };
        let mut out = Self::default();
        for face in self.indices.chunks_exact(3) {
            let mut uv = [0, 1, 2].map(|k| place(face[k] as usize));
            let girth = if self.share(face[0] as usize, &arms) > 0.5 { 1.0 / 3.0 } else { 1.0 } * WEAVE;
            let most = uv.iter().fold(f32::MIN, |most, uv| most.max(uv.x));
            for uv in &mut uv {
                if most - uv.x > girth * 0.5 {
                    uv.x += girth;
                }
            }
            for (k, &corner) in face.iter().enumerate() {
                let i = corner as usize;
                out.indices.push(out.positions.len() as u32);
                out.positions.push(self.positions[i]);
                out.normals.push(self.normals[i]);
                out.uvs.push(uv[k].to_array());
                out.colours.push(self.colours[i]);
                out.joints.push(self.joints[i]);
                out.weights.push(self.weights[i]);
            }
        }
        out.joined()
    }

    /// One corner instead of several that are the same.
    fn joined(self) -> Self {
        let mut first: HashMap<[i32; 8], u32> = HashMap::default();
        let mut out = Self::default();
        for &corner in &self.indices {
            let i = corner as usize;
            let (p, n, uv) = (self.positions[i], self.normals[i], self.uvs[i]);
            let fine = |v: f32| (v * 20_000.0).round() as i32;
            let key = [fine(p[0]), fine(p[1]), fine(p[2]), fine(n[0] * 0.05), fine(n[1] * 0.05), fine(n[2] * 0.05), fine(uv[0] * 0.2), fine(uv[1] * 0.2)];
            let next = out.positions.len() as u32;
            let index = *first.entry(key).or_insert(next);
            if index == next {
                out.positions.push(p);
                out.normals.push(n);
                out.uvs.push(uv);
                out.colours.push(self.colours[i]);
                out.joints.push(self.joints[i]);
                out.weights.push(self.weights[i]);
            }
            out.indices.push(index);
        }
        out
    }
}

pub(crate) fn whole(bone: u16) -> Weights {
    ([bone, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
}

pub(crate) fn between(a: u16, b: u16, share: f32) -> Weights {
    ([a, b, 0, 0], [1.0 - share, share, 0.0, 0.0])
}

/// The waist, on the hips under the belt (there the model has nothing under its own belt).
const WAIST: [Round; 7] = [
    round(1.075, 0.148, 0.114, [0.0, -0.010]),
    round(1.030, 0.156, 0.122, [0.0, -0.018]),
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
/// A padded coat is shorter and stands off.
const COAT: [Round; 3] = [
    round(0.584, 0.268, 0.215, [0.0, -0.034]),
    round(0.574, 0.256, 0.204, [0.0, -0.034]),
    round(0.670, 0.238, 0.187, [0.0, -0.034]),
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

/// What is sewn from the linen of the body.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Garment {
    Tunic,
    Gown,
    /// Of a monk or a priest: to the feet, with wide sleeves.
    Habit,
    /// Padded and stitched, for the war.
    Coat,
    Mail,
}

impl Garment {
    pub(crate) const ALL: [Self; 5] = [Self::Tunic, Self::Gown, Self::Habit, Self::Coat, Self::Mail];

    pub(crate) fn long(self) -> bool {
        matches!(self, Self::Gown | Self::Habit)
    }
}

/// What hangs on the skirt's bones at an angle and a height.
fn hanging(bones: &Bones, angle: f32, y: f32) -> Weights {
    let (pelvis, first) = (bones.pelvis, bones.skirt);
    let front = 0.5 + 0.5 * angle.cos();
    let hangs = smooth(0.975, 0.80, y);
    let low = smooth(0.63, 0.41, y);
    if hangs < 1.0 {
        ([pelvis, first, first + 2, 0], [1.0 - hangs, hangs * front, hangs * (1.0 - front), 0.0])
    } else {
        (
            [first, first + 2, first + 1, first + 3],
            [(1.0 - low) * front, (1.0 - low) * (1.0 - front), low * front, low * (1.0 - front)],
        )
    }
}

fn skirt(level: usize, garment: Garment, bones: &Bones) -> Cloth {
    let (sides, folds, _) = DETAIL[level];
    let mut rounds = WAIST.to_vec();
    match garment {
        Garment::Gown | Garment::Habit => rounds.extend(GOWN),
        Garment::Coat => rounds.extend(COAT),
        Garment::Tunic | Garment::Mail => rounds.extend(TUNIC),
    }
    let hem = match garment {
        Garment::Gown | Garment::Habit => 0.10,
        Garment::Coat => 0.574,
        _ => 0.56,
    };
    // (mail and padding are too heavy to fall in folds)
    let much = match garment {
        Garment::Coat => 0.25,
        Garment::Mail => 0.40,
        Garment::Habit => 1.25,
        _ => 1.0,
    };
    let mut cloth = Cloth::default();
    cloth.wrap(
        &rounds,
        sides,
        |angle, y| {
            // a band along the hem, and dust from the road above it
            let band = if garment == Garment::Gown || garment == Garment::Tunic { 0.80 + 0.20 * smooth(hem + 0.03, hem + 0.045, y) } else { 1.0 };
            let dust = if garment.long() { 0.80 + 0.20 * smooth(hem, hem + 0.22, y) } else { 1.0 };
            if folds == 0.0 {
                return plain(0.93 * band * dust);
            }
            let deep = smooth(0.95, 0.50, y) * much;
            // (folds of different widths)
            let wave = (angle * folds + 0.9 * (angle * 2.0).sin()).cos();
            Shape {
                out: 0.055 * deep * wave,
                light: (0.94 + 0.06 * wave * much.min(1.0) - 0.24 * deep * (0.5 - 0.5 * wave)) * band * dust,
                up: 0.0,
            }
        },
        |angle, y| hanging(bones, angle, y),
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
pub(crate) fn close_hands(mut body: Cloth) -> Cloth {
    for (at, normal) in body.positions.iter_mut().zip(&mut body.normals) {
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
        *normal = (Quat::from_rotation_z(-side * angle) * Vec3::from(*normal)).to_array();
    }
    body
}

/// The fingers close round a line this far from the middle of the body, at the height of the
/// knuckles, at this distance.
const PALM: f32 = 0.287;
const KNUCKLES: f32 = 0.80;
const GRIP: f32 = 0.041;
/// The middle of what the hand holds, from the elbow.
pub(crate) const HELD: Vec3 = Vec3::new(PALM - 0.253, KNUCKLES - 1.166, 0.018);

/// How the back and the sleeves differ from the model's: narrower shoulders and a waist for a gown, cloth that hangs
/// over the belt, padding.
fn cut_to_fit(garment: Garment, at: Vec3, normal: Vec3) -> Vec3 {
    let Vec3 { mut x, y, mut z } = at;
    let on_arm = smooth(0.19, 0.24, x.abs() + (1.40 - y).max(0.0) * 0.06);
    match garment {
        Garment::Gown => {
            // (the arms come along inwards)
            let shoulders = smooth(1.02, 1.22, y) * 0.018 * smooth(0.06, 0.17, x.abs());
            x -= shoulders.copysign(x);
            if on_arm < 0.5 {
                let waist = smooth(0.99, 1.10, y) * smooth(1.30, 1.16, y);
                x *= 1.0 - 0.11 * waist;
                z = -0.02 + (z + 0.02) * (1.0 - 0.10 * waist);
                // the bust, under heavy cloth
                let bust = ((x.abs() - 0.075) / 0.075).powi(2) + ((y - 1.285) / 0.085).powi(2);
                if z > 0.02 {
                    z += 0.024 * (1.0 - bust).max(0.0).sqrt() * smooth(0.02, 0.09, z);
                }
            } else {
                let slim = smooth(1.42, 1.28, y) * smooth(0.98, 1.06, y) * 0.011;
                return Vec3::new(x, y, z) - normal * slim;
            }
            Vec3::new(x, y, z)
        }
        Garment::Tunic | Garment::Habit => {
            // some of it is pulled up over the belt
            let over = smooth(1.02, 1.055, y) * smooth(1.20, 1.07, y) * (1.0 - on_arm);
            let wide = if garment == Garment::Habit { 0.010 } else { 0.003 };
            let fold = 0.5 + 0.5 * (x.atan2(z + 0.02) * 9.0).sin();
            at + normal * (wide + over * (0.010 + 0.008 * fold))
        }
        Garment::Coat => {
            // the padding is thickest on the chest, and in ridges on the arms
            let ridge = if on_arm > 0.5 { 0.0035 * (y * 150.0).sin() } else { 0.0 };
            at + normal * (0.012 + ridge)
        }
        Garment::Mail => at + normal * 0.006,
    }
}

/// How dark the cloth is where little light comes: under the arms, below the chest and at the belt.
fn shaded(garment: Garment, at: Vec3) -> [f32; 3] {
    let under = smooth(0.13, 0.17, at.x.abs()) * smooth(0.215, 0.185, at.x.abs()) * smooth(1.40, 1.30, at.y) * smooth(1.05, 1.12, at.y);
    let belt = smooth(1.085, 1.040, at.y) * smooth(0.95, 1.0, at.y) * smooth(0.235, 0.215, at.x.abs());
    let folds = if garment == Garment::Coat { 0.0 } else { 0.07 * (at.y * 34.0 + at.x * 21.0 + (at.x * 13.0).sin() * 2.0).sin() };
    let light = (0.95 + folds) * (1.0 - 0.30 * under) * (1.0 - 0.25 * belt);
    [light; 3]
}

/// The linen of the body as something to wear, with its skirt, cuffs and neckline.
pub(crate) fn sew_linen(body: &Cloth, level: usize, garment: Garment, bones: &Bones) -> Cloth {
    let sides = DETAIL[level].2;
    // (what the skirt covers can go: the thighs)
    let arms = [bones.arm[0], bones.arm[1], bones.fore[0], bones.fore[1]];
    let mut cloth = body
        .only(|cloth, corner| cloth.positions[corner][1] > 0.93 || cloth.share(corner, &arms) > 0.3)
        .smoothed()
        .painted(|at| shaded(garment, at))
        .shaped(|at, normal| cut_to_fit(garment, at, normal))
        .smoothed();
    if matches!(garment, Garment::Coat | Garment::Mail) {
        cloth = cloth.rolled(bones);
    }
    cloth = cloth.with(skirt(level, garment, bones));
    if level < 2 {
        let wide = match garment {
            Garment::Habit => 0.026,
            Garment::Coat => 0.006,
            Garment::Mail => 0.003,
            _ => 0.0,
        };
        for (side, fore) in [1.0, -1.0].into_iter().zip(bones.fore) {
            let at = [side * 0.285, -0.066];
            let mut cuff = Cloth::default();
            cuff.wrap(
                &[
                    round(if wide > 0.02 { 1.070 } else { 1.000 }, 0.036, 0.038, at),
                    round(0.990, 0.047, 0.049, at).wider(wide * 0.6),
                    round(0.905, 0.045, 0.050, at).wider(wide),
                    round(0.905, 0.034, 0.036, at).wider(wide),
                    round(0.950, 0.030, 0.032, at),
                ],
                sides,
                |_, y| plain(if y < 0.93 { 0.80 } else { 0.95 }),
                |_, _| whole(fore),
            );
            cloth = cloth.with(cuff);
        }
        let mut hem = Cloth::default();
        // a hem along the edge of the neckline; a coat has a collar that stands up
        let neck = |y: f32, wide: f32| round(y, 0.097 + wide, 0.078 + wide, [0.0, -0.053]);
        let rounds = match garment {
            Garment::Coat => [neck(0.045, -0.026), neck(0.048, -0.014), neck(0.012, 0.010), neck(-0.022, 0.016)],
            _ => [neck(0.012, -0.012), neck(0.013, 0.003), neck(0.0, 0.012), neck(-0.016, 0.012)],
        };
        hem.wrap(
            &rounds,
            sides * 2,
            |angle, _| {
                let (out, up) = neckline(angle);
                Shape { out, light: 0.80, up }
            },
            |_, _| whole(bones.torso),
        );
        cloth = cloth.with(hem);
    }
    cloth
}

/// What is worn over it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Over {
    /// Without sleeves, open at the neck.
    Jerkin,
    Apron,
    /// From the shoulders down the back.
    Cloak,
    /// The hood of a monk, on his shoulders.
    Cowl,
    /// Over mail, with somebody's arms on the chest.
    Surcoat,
    /// Short and padded, over mail.
    Jack,
}

impl Over {
    pub(crate) const ALL: [Self; 6] = [Self::Jerkin, Self::Apron, Self::Cloak, Self::Cowl, Self::Surcoat, Self::Jack];
}

/// The back without the sleeves, this far off the body and down to that height.
fn vest(body: &Cloth, off: f32, low: f32, under: Garment, bones: &Bones) -> Cloth {
    let arms = [bones.arm[0], bones.arm[1], bones.fore[0], bones.fore[1]];
    body.only(|cloth, corner| cloth.positions[corner][1] > low && cloth.share(corner, &arms) < if cloth.positions[corner][1] > 1.33 { 0.99 } else { 0.5 })
        .smoothed()
        // (the holes for the arms)
        .clipped(|at| 0.186 + 0.10 * (1.42 - at.y).max(0.0) - at.x.abs())
        .shaped(|at, normal| cut_to_fit(under, at, normal) + normal * off + Vec3::Y * if at.y > 1.44 { off * 0.4 } else { 0.0 })
        // (out from the neck, whose edge is the shirt's)
        .clipped(|at| {
            let out = Vec2::new(at.x / 0.113, (at.z + 0.053) / 0.094);
            (out.length() - 1.0 - neckline((at.x).atan2(at.z + 0.053)).0).max(1.440 - at.y)
        })
        .smoothed()
}

pub(crate) fn sew_over(body: &Cloth, level: usize, over: Over, bones: &Bones) -> Cloth {
    let (sides, folds, few) = DETAIL[level];
    let hem = |rounds: &[Round], low: f32, wide: f32| -> Vec<Round> {
        // the skirt of something worn over another down to this height, with its inside
        let mut out: Vec<Round> = rounds.iter().filter(|round| round.y > low + 0.02).map(|round| round.wider(wide)).collect();
        let next = rounds.iter().find(|round| round.y <= low + 0.02).copied().unwrap_or(rounds[rounds.len() - 1]);
        let last = out[out.len() - 1];
        let share = ((last.y - low) / (last.y - next.y).max(0.01)).clamp(0.0, 1.0);
        let end = Round { y: low, size: last.size.lerp(next.size + wide, share), at: last.at };
        out.extend([end, Round { y: low - 0.004, ..end.wider(-0.008) }, Round { y: low + 0.09, ..end.wider(-0.022) }]);
        out
    };
    let long: Vec<Round> = WAIST.into_iter().chain([TUNIC[0]]).chain(GOWN[1..4].iter().copied()).collect();
    let weights = |angle: f32, y: f32| hanging(bones, angle, y);
    let wave = |angle: f32, y: f32, much: f32| {
        if folds == 0.0 {
            return plain(0.94);
        }
        let deep = smooth(0.95, 0.50, y) * much;
        let wave = (angle * folds + 0.9 * (angle * 2.0).sin()).cos();
        Shape { out: 0.055 * deep * wave, light: 0.95 + 0.05 * wave - 0.20 * deep * (0.5 - 0.5 * wave), up: 0.0 }
    };
    match over {
        Over::Jerkin => {
            let open = |at: Vec3| if at.z > 0.0 && at.y > 1.06 { at.x.abs() - 0.004 - 0.30 * (at.y - 1.06).powf(1.35) } else { 1.0 };
            let mut cloth = vest(body, 0.010, 0.955, Garment::Tunic, bones)
                .clipped(open)
                .painted(|at| [0.92 + 0.08 * smooth(0.02, 0.05, at.x.abs()) - 0.05 * (at.y * 29.0 + at.x * 17.0).sin().abs(); 3]);
            cloth.wrap(&hem(&long, 0.790, 0.013), sides, |angle, y| wave(angle, y, 0.75), weights);
            if level < 2 {
                for k in 0..4 {
                    // laces across the opening
                    let y = 1.120 + 0.050 * k as f32;
                    let wide = 0.012 + 0.30 * (y - 1.06_f32).powf(1.35);
                    let z = 0.136 + 0.012 * smooth(1.10, 1.30, y);
                    let lace = Geo::rod(&[Vec3::new(-wide, y, z), Vec3::new(wide, y + 0.018, z)], &[0.0032], 4, 0xd8c8a4);
                    cloth.hang(lace, bones.torso);
                }
            }
            cloth
        }
        Over::Apron => {
            let mut cloth = Cloth::default();
            let mut rounds = hem(&long, 0.480, 0.012);
            rounds.truncate(rounds.len() - 2);
            rounds.retain(|round| round.y < 1.0);
            rounds.insert(0, round(1.022, 0.166, 0.132, [0.0, -0.013]));
            let part = |angle: f32, y: f32| {
                let shape = wave(angle, y, 1.0);
                let edge = smooth(1.28, 1.18, angle.abs());
                Shape { light: shape.light * (0.86 + 0.14 * edge) * (0.88 + 0.12 * smooth(0.50, 0.75, y)), ..shape }
            };
            cloth.wrap_part(&rounds, (sides * 2 / 5).max(4), (-1.28, 1.28), UNDYED, part, weights);
            cloth = cloth.lined(0.7);
            // its band, and the ends of the bow at the back
            let band = |y: f32, by: f32| round(y, 0.171 + by, 0.136 + by, [0.0, -0.013]);
            cloth.wrap(&[band(1.060, -0.006), band(1.056, 0.004), band(1.024, 0.006), band(1.018, -0.004)], few * 2, |_, _| plain(0.92), |_, _| between(bones.pelvis, bones.torso, 0.5));
            if level < 2 {
                for side in [-1.0, 1.0] {
                    let end = [Vec3::new(0.008 * side, 1.035, -0.156), Vec3::new(0.030 * side, 0.960, -0.192), Vec3::new(0.042 * side, 0.860, -0.222)];
                    cloth.hang(Geo::rod(&end, &[0.008, 0.012, 0.014], 4, 0xffffff), bones.pelvis);
                }
            }
            cloth
        }
        Over::Cloak => {
            const BACK: [Round; 8] = [
                round(1.516, 0.112, 0.090, [0.0, -0.058]),
                round(1.496, 0.236, 0.126, [0.0, -0.058]),
                round(1.440, 0.288, 0.156, [0.0, -0.052]),
                round(1.300, 0.326, 0.184, [0.0, -0.050]),
                round(1.000, 0.350, 0.206, [0.0, -0.052]),
                round(0.750, 0.352, 0.240, [0.0, -0.050]),
                round(0.500, 0.356, 0.282, [0.0, -0.044]),
                round(0.300, 0.366, 0.312, [0.0, -0.040]),
            ];
            let mut cloth = Cloth::default();
            let falls = |angle: f32, y: f32| {
                let deep = smooth(1.42, 0.60, y);
                let fold = (angle * 13.0 + 0.8 * (angle * 3.0).sin()).cos();
                Shape { out: 0.050 * deep * fold, light: 0.92 + 0.08 * fold - 0.20 * deep * (0.5 - 0.5 * fold), up: 0.0 }
            };
            let (from, to) = (1.72, TAU - 1.72);
            cloth.wrap_part(&BACK, if level == 0 { 34 } else if level == 1 { 18 } else { 8 }, (from, to), UNDYED, falls, |angle, y| {
                if y > 1.0 {
                    return between(bones.torso, bones.pelvis, smooth(1.18, 1.0, y));
                }
                hanging(bones, angle, y)
            });
            cloth = cloth.lined(0.6);
            if level < 2 {
                // over the shoulders to a clasp on the chest
                for side in [-1.0, 1.0] {
                    let edge = [[0.150, 1.478, -0.050], [0.140, 1.476, 0.000], [0.090, 1.462, 0.048], [0.014, 1.432, 0.088]].map(|[x, y, z]| Vec3::new(x * side, y, z));
                    cloth.hang(Geo::rod(&edge, &[0.020, 0.019, 0.015, 0.010], 6, 0xffffff), bones.torso);
                }
                cloth.hang(Geo::sphere(0.017, 8, 5, 0xffffff).scaled(Vec3::new(1.0, 1.0, 0.5)).moved(Vec3::new(0.0, 1.430, 0.095)), bones.torso);
            }
            cloth
        }
        Over::Cowl => {
            const CAPE: [Round; 7] = [
                round(1.500, 0.088, 0.072, [0.0, -0.050]),
                round(1.530, 0.100, 0.086, [0.0, -0.052]),
                round(1.520, 0.128, 0.110, [0.0, -0.056]),
                round(1.496, 0.234, 0.130, [0.0, -0.055]),
                round(1.440, 0.290, 0.164, [0.0, -0.045]),
                round(1.330, 0.322, 0.194, [0.0, -0.030]),
                round(1.325, 0.308, 0.182, [0.0, -0.030]),
            ];
            let mut cloth = Cloth::default();
            cloth.wrap(&CAPE, if level == 0 { 36 } else if level == 1 { 20 } else { 10 }, |angle, y| {
                let fold = (angle * 9.0 + (angle * 2.0).sin()).cos();
                let deep = smooth(1.50, 1.33, y);
                Shape { out: 0.030 * deep * fold, light: 0.92 + 0.06 * fold - 0.14 * deep * (0.5 - 0.5 * fold), up: 0.0 }
            }, |_, _| whole(bones.torso));
            cloth
        }
        Over::Surcoat | Over::Jack => {
            let (off, low) = if over == Over::Surcoat { (0.016, 0.628) } else { (0.018, 0.745) };
            let mut cloth = vest(body, off, 0.955, Garment::Mail, bones);
            if over == Over::Jack {
                cloth = cloth.rolled(bones);
            }
            cloth = cloth.painted(|at| [0.96 - 0.05 * (at.y * 31.0 + at.x * 15.0).sin().abs() - 0.14 * smooth(1.085, 1.045, at.y); 3]);
            let much = if over == Over::Surcoat { 0.8 } else { 0.2 };
            // (outside of the mail at each angle, which falls in the same folds)
            cloth.wrap(&hem(&long, low, off + 0.004), sides, |angle, y| {
                let shape = wave(angle, y, much);
                Shape { out: shape.out.max(0.4 * shape.out) + 0.012 * smooth(0.95, 0.6, y), ..shape }
            }, weights);
            if over == Over::Surcoat {
                emblazon(&mut cloth);
            }
            cloth
        }
    }
}

/// Lays the picture with somebody's arms over the chest and the back of a surcoat; its lowest row goes on over the skirt.
fn emblazon(cloth: &mut Cloth) {
    for (at, uv) in cloth.positions.iter().zip(&mut cloth.uvs) {
        let half = if at[1] > 0.98 { 0.200 } else { 0.190 + (0.98 - at[1]) * 0.25 };
        let across = (at[0] / half).clamp(-1.0, 1.0);
        let down = ((1.500 - at[1]) / 0.450).clamp(0.01, 0.985);
        *uv = [0.5 + 0.485 * across, down * PICTURE];
    }
}

/// What people have on that has colours of its own: boots, a belt and what hangs from it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Kit {
    /// Boots, a belt with a purse and a knife.
    Man,
    /// Shoes, a narrow girdle and a purse.
    Woman,
    /// Shoes and a rope.
    Monk,
    /// A broad belt with a dagger.
    Soldier,
    /// The sheath of a sword.
    Swordsman,
    /// Arrows on the back.
    Archer,
}

impl Kit {
    pub(crate) const ALL: [Self; 6] = [Self::Man, Self::Woman, Self::Monk, Self::Soldier, Self::Swordsman, Self::Archer];
}

const BELT: u32 = 0x53371f;
const BOOT: u32 = 0x49311e;
const DARK_LEATHER: u32 = 0x35241a;
const BUCKLE: u32 = 0xb59450;

/// Both feet in shoes (the model has bare toes), this much larger, of this colour and with a sole.
fn feet(level: usize, larger: f32, upper: [f32; 3], sole: [f32; 3], bones: &Bones) -> Cloth {
    // from the heel to the toes: how far to the front, how far outwards its middle is, half its width, and its height
    const SHOE: [(f32, f32, f32, f32); 11] = [
        (-0.150, 0.0, 0.0, 0.012),
        (-0.148, 0.0, 0.012, 0.050),
        (-0.142, 0.0, 0.032, 0.085),
        (-0.115, 0.0, 0.043, 0.112),
        (-0.065, 0.001, 0.044, 0.116),
        (-0.020, 0.003, 0.043, 0.092),
        (0.030, 0.007, 0.049, 0.070),
        (0.080, 0.009, 0.051, 0.056),
        (0.118, 0.006, 0.038, 0.043),
        (0.140, 0.001, 0.016, 0.026),
        (0.147, 0.001, 0.0, 0.012),
    ];
    let around = [14, 8, 5][level];
    let mut cloth = Cloth::default();
    for (side, shin) in [1.0_f32, -1.0].into_iter().zip(bones.shin) {
        let start = cloth.positions.len() as u32;
        for (z, off, wide, high) in SHOE {
            for k in 0..=around + 2 {
                // over the top from one side to the other, and then the sole
                let turn = (k.min(around)) as f32 / around as f32 * PI;
                let more = if wide > 0.0 { larger } else { 0.0 };
                let (mut x, mut y) = ((wide + more) * turn.cos(), 0.012 + (high - 0.012 + more) * turn.sin().max(0.0).powf(0.75));
                if k > around {
                    x = (wide + more) * if k == around + 1 { -1.0 } else { 1.0 };
                    y = 0.0;
                }
                let at = Vec3::new(side * (0.1235 + off) + x, y, z * (1.0 + larger * 7.0));
                cloth.positions.push(at.to_array());
                cloth.normals.push([0.0, 1.0, 0.0]);
                cloth.uvs.push([0.5, 0.5]);
                let dye = if k > around || k == 0 || k == around { sole } else { upper };
                cloth.colours.push([dye[0], dye[1], dye[2], 1.0]);
                let (joints, shares) = whole(shin);
                cloth.joints.push(joints);
                cloth.weights.push(shares);
            }
        }
        let row = around as u32 + 3;
        for r in 0..SHOE.len() as u32 - 1 {
            for k in 0..row {
                let (a, b) = (start + r * row + k, start + r * row + (k + 1) % row);
                cloth.indices.extend([a, b, a + row, b, b + row, a + row]);
            }
        }
    }
    cloth.smoothed()
}

/// Where a strap from the right shoulder to the left hip lies at an angle round the back.
fn strap(angle: f32) -> Vec3 {
    let (sin, cos) = angle.sin_cos();
    let y = 1.265 - 0.205 * (angle - 0.10).sin();
    // the back at this height: half its width, and how far it goes to the front and to the rear
    const BACK: [(f32, f32, f32, f32); 6] = [(1.05, 0.172, 0.128, 0.140), (1.15, 0.186, 0.140, 0.158), (1.25, 0.205, 0.146, 0.174), (1.35, 0.205, 0.138, 0.184), (1.45, 0.150, 0.075, 0.170), (1.50, 0.115, 0.030, 0.140)];
    let next = BACK.iter().position(|row| row.0 >= y).unwrap_or(BACK.len() - 1).max(1);
    let (a, b) = (BACK[next - 1], BACK[next]);
    let t = ((y - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let of = |a: f32, b: f32| a + (b - a) * t;
    let deep = if cos > 0.0 { of(a.2, b.2) } else { of(a.3, b.3) };
    Vec3::new(sin * of(a.1, b.1), y, cos * deep)
}

pub(crate) fn sew_kit(body: &Cloth, level: usize, kit: Kit, bones: &Bones) -> Cloth {
    let sides = DETAIL[level].2;
    let shoes = matches!(kit, Kit::Woman | Kit::Monk);
    let (belt, boot, dark) = (colour(BELT), colour(if shoes { 0x5a4029 } else { BOOT }), colour(DARK_LEATHER));
    // (the model's own belt lies under the clothes)
    let mut cloth = body.clipped(|at| (if shoes { 0.125 } else { 0.5 } - at.y).min(at.y - 0.085)).painted(|_| boot);
    cloth = cloth.with(feet(level, 0.0, boot, dark, bones));
    let hips = |_: f32, _: f32| between(bones.pelvis, bones.torso, 0.28);
    let waist = [0.0, -0.013];
    let (top, low, by) = match kit {
        Kit::Man => (1.040, 0.984, 0.006),
        Kit::Woman => (1.030, 0.994, 0.001),
        Kit::Monk => (1.024, 0.996, 0.008),
        Kit::Archer => (1.042, 0.986, 0.019),
        Kit::Soldier | Kit::Swordsman => (1.046, 0.980, 0.024),
    };
    let girth = |y: f32, more: f32| round(y, 0.172 + by + more, 0.138 + by + more, waist);
    let dye = if kit == Kit::Monk { colour(0xb8a47a) } else { belt };
    cloth.wrap_part(
        &[girth(top + 0.006, -0.024), girth(top, 0.0), girth(low, 0.007), girth(low - 0.007, -0.014)],
        sides * 2,
        WHOLE,
        dye,
        |angle, y| if kit == Kit::Monk { plain(0.85 + 0.15 * (angle * 40.0 + y * 90.0).sin()) } else { plain(0.95) },
        hips,
    );
    if !shoes {
        for (side, shin) in [1.0, -1.0].into_iter().zip(bones.shin) {
            let at = [side * 0.1235, -0.082];
            cloth.wrap_part(
                &[round(0.350, 0.052, 0.058, at), round(0.345, 0.067, 0.074, at), round(0.268, 0.065, 0.072, at), round(0.262, 0.052, 0.058, at)],
                sides,
                WHOLE,
                colour(0x664628),
                |_, _| plain(0.95),
                |_, _| whole(shin),
            );
        }
    }
    if level == 2 && !matches!(kit, Kit::Swordsman | Kit::Archer) {
        return cloth.unwoven();
    }
    // where something hangs on the belt: how far round from the front, how much below it and off it
    let hip = |angle: f32, below: f32, off: f32| {
        let (sin, cos) = angle.sin_cos();
        Vec3::new((0.180 + by + below * 0.27 + off) * sin, 1.010 - below, -0.013 - below * 0.06 + (0.146 + by + below * 0.22 + off) * cos)
    };
    let purse = |angle: f32, size: f32, hex: u32| {
        let turn = Quat::from_rotation_y(angle);
        Geo::sphere(1.0, 9, 6, hex)
            .scaled(Vec3::new(0.043, 0.050, 0.022) * size)
            .with(Geo::boxed(Vec3::new(0.070, 0.036, 0.012) * size, DARK_LEATHER, Vec3::new(0.0, 0.026, 0.019) * size))
            .with(Geo::sphere(0.007, 6, 4, BUCKLE).moved(Vec3::new(0.0, 0.012, 0.027) * size))
            .turned(turn)
            .moved(hip(angle, 0.078, 0.014))
    };
    if level < 2 {
        let front = hip(0.0, -0.002, 0.012);
        match kit {
            Kit::Monk => {
                for (x, long) in [(0.050, 0.34), (0.072, 0.28)] {
                    let ends = [hip(x * 5.0, 0.0, 0.010), hip(x * 5.0, long * 0.5, 0.020), hip(x * 5.0, long, 0.022)];
                    cloth.hang(Geo::rod(&ends, &[0.007, 0.007, 0.010], 5, 0xb8a47a), bones.pelvis);
                }
            }
            Kit::Woman => {
                cloth.hang(purse(-0.95, 0.85, 0x8a4a3a), bones.pelvis);
                let end = [hip(0.10, 0.0, 0.008), hip(0.10, 0.14, 0.018), hip(0.11, 0.30, 0.026)];
                cloth.hang(Geo::rod(&end, &[0.008, 0.007, 0.007], 4, BELT), bones.pelvis);
                cloth.hang(Geo::sphere(0.012, 7, 5, BUCKLE).scaled(Vec3::new(1.0, 1.0, 0.5)).moved(front), bones.pelvis);
            }
            _ => {
                let big = if matches!(kit, Kit::Soldier | Kit::Swordsman) { 1.25 } else { 1.0 };
                let ring = [(-0.022, -0.022), (-0.022, 0.022), (0.022, 0.022), (0.022, -0.022), (-0.022, -0.022)].map(|(x, y): (f32, f32)| front + Vec3::new(x, y, 0.004) * big);
                cloth.hang(Geo::rod(&ring, &[0.0045 * big], 4, BUCKLE), bones.pelvis);
                // the end of the belt hangs down beside it
                let end = [hip(0.15, 0.0, 0.010), hip(0.17, 0.05, 0.014), hip(0.16, 0.15, 0.016)];
                cloth.hang(Geo::rod(&end, &[0.012, 0.012, 0.009], 4, BELT).scaled(Vec3::new(1.0, 1.0, 1.0)), bones.pelvis);
            }
        }
        if matches!(kit, Kit::Man | Kit::Archer) {
            cloth.hang(purse(-0.80, 1.0, 0x6b4527), bones.pelvis);
        }
        if matches!(kit, Kit::Man | Kit::Soldier | Kit::Archer) {
            // a knife or a dagger at the other side
            let (long, thick) = if kit == Kit::Soldier { (0.27, 0.015) } else { (0.16, 0.011) };
            let (a, b) = (hip(1.15, 0.015, 0.016), hip(1.28, long, 0.022));
            let up = (a - b).normalize();
            cloth.hang(Geo::rod(&[a, b], &[thick, thick * 0.6], 6, DARK_LEATHER), bones.pelvis);
            cloth.hang(Geo::rod(&[a, a + up * 0.085], &[0.0095, 0.0115], 6, 0x8a6238), bones.pelvis);
            if kit == Kit::Soldier {
                cloth.hang(Geo::rod(&[a - Vec3::Z * 0.035, a + Vec3::Z * 0.035], &[0.006], 5, 0x9aa1a9), bones.pelvis);
                cloth.hang(Geo::sphere(0.016, 7, 5, 0x9aa1a9).moved(a + up * 0.092), bones.pelvis);
            }
        }
    }
    if kit == Kit::Swordsman {
        let (top, low) = (hip(1.25, -0.020, 0.024), hip(1.95, 0.62, 0.060));
        let middle = top.lerp(low, 0.5) + Vec3::X * 0.020;
        cloth.hang(Geo::rod(&[top, middle, low], &[0.025, 0.022, 0.013], if level == 2 { 4 } else { 7 }, 0x3d2a1c).scaled(Vec3::ONE), bones.pelvis);
        if level < 2 {
            cloth.hang(Geo::rod(&[top + (top - middle).normalize() * 0.012, top], &[0.027], 7, BUCKLE), bones.pelvis);
            cloth.hang(Geo::rod(&[low, low + (low - middle).normalize() * 0.030], &[0.015, 0.006], 6, BUCKLE), bones.pelvis);
        }
    }
    if kit == Kit::Archer {
        // a bag of arrows on the back, whose feathers come out above the right shoulder
        let (foot, mouth) = (Vec3::new(0.085, 1.045, -0.215), Vec3::new(-0.095, 1.445, -0.232));
        let up = (mouth - foot).normalize();
        let bag = Geo::rod(&[foot, foot.lerp(mouth, 0.1), mouth], &[0.036, 0.046, 0.052], if level == 2 { 5 } else { 10 }, 0x6b4527);
        cloth.hang(bag, bones.torso);
        let count = [9, 5, 2][level];
        for k in 0..count {
            let turn = k as f32 * 2.4;
            let side = up.any_orthonormal_vector();
            let off = Quat::from_axis_angle(up, turn) * side * (0.012 + 0.024 * ((k * 7 % 5) as f32 / 5.0));
            let lean = (up + off * 1.2).normalize();
            let feather = [0xe8e2d2, 0xb8493a, 0xe8e2d2][k % 3];
            let arrow = crate::figure::gear::arrow(feather).turned(Quat::from_rotation_arc(Vec3::Y, lean));
            cloth.hang(arrow.moved(foot.lerp(mouth, 0.05) + off - up * (0.04 * (k % 3) as f32 / 3.0)), bones.torso);
        }
        if level < 2 {
            let steps = if level == 0 { 40 } else { 20 };
            let line: Vec<Vec3> = (0..=steps).map(|k| strap(k as f32 / steps as f32 * TAU)).collect();
            cloth.lay(band(&line, 0.018, BELT), |_| whole(bones.torso));
            // a guard on the arm that holds the bow
            let at = [0.273, -0.070];
            cloth.wrap_part(
                &[round(1.075, 0.040, 0.043, at), round(1.070, 0.052, 0.055, at), round(0.955, 0.047, 0.050, [0.283, -0.068]), round(0.950, 0.036, 0.038, [0.283, -0.068])],
                sides,
                WHOLE,
                colour(0x7a5230),
                |_, _| plain(0.95),
                |_, _| whole(bones.fore[0]),
            );
        }
    }
    cloth.unwoven()
}

/// A flat band along a closed line, this much to either side.
fn band(line: &[Vec3], half: f32, hex: u32) -> Geo {
    let c = colour(hex);
    let (mut positions, mut normals, mut uvs, mut colours, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let count = line.len() - 1;
    for (i, &at) in line.iter().enumerate() {
        let along = line[(i + 1) % count] - line[(i + count - 1) % count];
        let out = Vec3::new(at.x, 0.0, at.z).normalize_or(Vec3::Z);
        let up = along.cross(out).normalize_or(Vec3::Y);
        for (by, off) in [(-half * 1.15, -0.012), (-half, 0.006), (half, 0.006), (half * 1.15, -0.012)] {
            positions.push((at + up * by + out * off).to_array());
            normals.push((out + up * by.signum() * if off < 0.0 { 1.0 } else { 0.15 }).normalize().to_array());
            uvs.push([0.5, 0.5]);
            colours.push([c[0], c[1], c[2], 1.0]);
        }
    }
    for i in 0..count as u32 {
        for k in 0..3 {
            let (a, b) = (i * 4 + k, i * 4 + k + 4);
            let p = |i: u32| Vec3::from(positions[i as usize]);
            let looks = (p(b) - p(a)).cross(p(a + 1) - p(a)).dot(Vec3::from(normals[a as usize]) + Vec3::from(normals[a as usize + 1])) > 0.0;
            indices.extend(if looks { [a, b, a + 1, a + 1, b, b + 1] } else { [a, a + 1, b, a + 1, b + 1, b] });
        }
    }
    Geo::from_parts(positions, normals, uvs, colours, indices)
}

/// The plates of a knight: on his shoulders, elbows, knees and shins, his feet and his hands.
pub(crate) fn sew_plate(leather: &Cloth, skin: &Cloth, level: usize, bones: &Bones) -> Cloth {
    let sides = DETAIL[level].2;
    let steel = 0xb9bfc6;
    let trim = 0x8d8468;
    let fine = if level == 0 { 1 } else { 0 };
    // shoes of steel over the boots, and gauntlets over the hands
    let metal = colour(steel);
    let mut cloth = leather.clipped(|at| (0.16 - at.y).min(at.y - 0.085)).smoothed().shaped(|at, normal| at + normal * 0.005).evened(metal);
    cloth = cloth.with(feet(level, 0.004, metal, colour(0x70767d), bones).painted(|at| [0.72 + 0.28 * (at.z * 150.0).sin().abs().sqrt(); 3]));
    let hands = skin.clipped(|at| (0.955 - at.y).min(at.x.abs() - 0.2)).smoothed();
    cloth = cloth.with(hands.shaped(|at, normal| at + normal * 0.0045).evened(metal).painted(|at| [0.78 + 0.22 * (at.y * 210.0).sin().abs().sqrt(); 3]));
    for (side, (arm, fore)) in [1.0_f32, -1.0].into_iter().zip(bones.arm.into_iter().zip(bones.fore)) {
        let dome = |size: Vec3, at: Vec3, hex: u32| Geo::sphere(1.0, 10 + 4 * fine, 6 + 2 * fine, hex).scaled(size).moved(at);
        // three plates over each other
        for (k, (y, r)) in [(1.418, 0.086), (1.372, 0.080), (1.332, 0.072)].into_iter().enumerate() {
            if level == 2 && k > 0 {
                continue;
            }
            let at = Vec3::new(side * (0.222 + 0.008 * k as f32), y, -0.062);
            cloth.hang(dome(Vec3::new(r * 0.86, r * 0.72, r), at, if k == 0 { steel } else { 0xa9b0b8 }).turned(Quat::IDENTITY), arm);
        }
        cloth.hang(dome(Vec3::new(0.052, 0.050, 0.058), Vec3::new(side * 0.258, 1.166, -0.078), steel), fore);
        let at = |t: f32| [side * (0.262 + 0.023 * t), -0.068];
        cloth.wrap_part(
            &[round(1.100, 0.046, 0.049, at(0.2)), round(1.095, 0.053, 0.056, at(0.2)), round(0.985, 0.046, 0.049, at(0.8)), round(0.940, 0.060, 0.064, at(1.0)), round(0.938, 0.050, 0.054, at(1.0))],
            sides,
            WHOLE,
            colour(steel),
            |_, y| plain(if y < 0.945 { 0.80 } else { 0.97 }),
            |_, _| whole(fore),
        );
    }
    for (side, (thigh, shin)) in [1.0_f32, -1.0].into_iter().zip(bones.thigh.into_iter().zip(bones.shin)) {
        let x = side * 0.1175;
        cloth.hang(Geo::sphere(1.0, 10 + 4 * fine, 6 + 2 * fine, steel).scaled(Vec3::new(0.068, 0.062, 0.066)).moved(Vec3::new(x, 0.522, -0.006)), shin);
        cloth.hang(Geo::boxed(Vec3::new(0.012, 0.110, 0.012), trim, Vec3::new(x, 0.522, 0.058)), shin);
        let at = |y: f32| [side * (0.1175 + 0.014 * (0.5 - y)), (-0.036 - 0.27 * (0.52 - y)).max(-0.082)];
        cloth.wrap_part(
            &[round(0.470, 0.062, 0.068, at(0.47)), round(0.465, 0.070, 0.077, at(0.47)), round(0.360, 0.077, 0.086, at(0.36)), round(0.240, 0.070, 0.079, at(0.24)), round(0.125, 0.060, 0.070, at(0.125)), round(0.120, 0.048, 0.056, at(0.12))],
            sides,
            WHOLE,
            colour(steel),
            |angle, _| plain(0.86 + 0.14 * (1.0 - (angle.sin()).abs())),
            |_, _| whole(shin),
        );
        cloth.wrap_part(
            &[round(0.690, 0.076, 0.084, [side * 0.112, -0.030]), round(0.685, 0.084, 0.092, [side * 0.112, -0.030]), round(0.575, 0.073, 0.080, [x, -0.032]), round(0.570, 0.062, 0.068, [x, -0.032])],
            sides,
            WHOLE,
            colour(0xa9b0b8),
            |_, _| plain(0.95),
            |_, _| whole(thigh),
        );
    }
    cloth
}

/// The body's own tunic was cut in two round the legs, as wide breeches. Under a skirt the thighs
/// only need to be thighs.
pub(crate) fn slim_legs(mut body: Cloth, bones: &Bones) -> Cloth {
    let arms = [bones.arm[0], bones.arm[1], bones.fore[0], bones.fore[1]];
    let on_arm: Vec<bool> = (0..body.corners()).map(|corner| body.share(corner, &arms) > 0.3).collect();
    for (at, on_arm) in body.positions.iter_mut().zip(on_arm) {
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
    body
}

/// Eyes and their whites with their own colours, for among what has those (`Kit`).
pub(crate) fn eyes(iris: &Cloth, white: &Cloth) -> Cloth {
    let (dark, light) = (colour(0x4a382b), colour(0xd2c6b6));
    let iris = iris.clone().painted(|_| dark);
    white.clone().painted(|_| light).with(iris).unwoven()
}
