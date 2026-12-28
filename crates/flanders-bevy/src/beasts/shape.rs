//! Shapes animals as a sculptor does: lumps that flow into each other, one skin over all of them, and that skin made
//! of as few triangles as the distance allows. Every corner of the skin knows which joints it moves with.

use std::{cmp::Ordering, collections::BinaryHeap};

use bevy::prelude::*;

/// A bar between two points, each end with its own thickness, that belongs to a joint.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lump {
    pub joint: u8,
    pub a: Vec3,
    pub b: Vec3,
    pub ra: f32,
    pub rb: f32,
    /// How wide it is (along x) for its height.
    pub wide: f32,
    /// How far it flows into the others.
    pub flows: f32,
}

impl Lump {
    /// How far a place is from it: below zero inside.
    fn far(&self, p: Vec3) -> f32 {
        let across = |x: f32| self.a.x + (x - self.a.x) / self.wide;
        let (p, b) = (Vec3::new(across(p.x), p.y, p.z), Vec3::new(across(self.b.x), self.b.y, self.b.z));
        let (pa, ba) = (p - self.a, b - self.a);
        // (a cone with round ends, after Inigo Quilez)
        let long = ba.length_squared();
        let thinner = self.ra - self.rb;
        let away = if long < 1e-9 || long <= thinner * thinner {
            (pa.length() - self.ra).min((p - b).length() - self.rb)
        } else {
            let (a2, il2) = (long - thinner * thinner, 1.0 / long);
            let y = pa.dot(ba);
            let z = y - long;
            let x2 = (pa * long - ba * y).length_squared();
            let (y2, z2) = (y * y * long, z * z * long);
            let k = thinner.signum() * thinner * thinner * x2;
            if z.signum() * a2 * z2 > k {
                (x2 + z2).sqrt() * il2 - self.rb
            } else if y.signum() * a2 * y2 < k {
                (x2 + y2).sqrt() * il2 - self.ra
            } else {
                ((x2 * a2 * il2).sqrt() + y * thinner) * il2 - self.ra
            }
        };
        away * self.wide.min(1.0)
    }

    /// Within how far of its joint's neighbours its skin moves with both.
    fn soft(&self) -> f32 {
        (self.ra + self.rb) * 0.16
    }
}

/// The skin of an animal, or of a part of it: corners and triangles.
#[derive(Clone, Default, Debug)]
pub(crate) struct Skin {
    pub at: Vec<Vec3>,
    pub out: Vec<Vec3>,
    pub colour: Vec<Vec3>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub faces: Vec<[u32; 3]>,
}

/// For what moves with the skin that it lies on, such as a mane.
pub(crate) const LOOSE: u8 = u8::MAX;

impl Skin {
    /// The same, its loose parts held by what they lie on.
    pub(crate) fn held(mut self, shape: &Shape) -> Self {
        for i in 0..self.at.len() {
            if self.joints[i][0] == u16::from(LOOSE) {
                (self.joints[i], self.weights[i]) = holds(&shape.lumps, self.at[i]);
            }
        }
        self
    }

    pub(crate) fn join(&mut self, other: Skin) {
        let base = self.at.len() as u32;
        self.at.extend(other.at);
        self.out.extend(other.out);
        self.colour.extend(other.colour);
        self.joints.extend(other.joints);
        self.weights.extend(other.weights);
        self.faces.extend(other.faces.into_iter().map(|face| face.map(|i| i + base)));
    }
}

/// What makes a skin uneven, such as wool: how much farther out it is at a place.
pub(crate) type Uneven = fn(Vec3) -> f32;

/// The lumps of an animal, and how uneven its skin is.
pub(crate) struct Shape {
    pub lumps: Vec<Lump>,
    pub uneven: Option<Uneven>,
}

/// How far a place is from all the lumps together.
fn far(shape: &Shape, p: Vec3) -> f32 {
    let mut all = f32::MAX;
    for lump in &shape.lumps {
        let one = lump.far(p);
        let h = (lump.flows - (all - one).abs()).max(0.0);
        all = all.min(one) - if h > 0.0 { h * h / (4.0 * lump.flows) } else { 0.0 };
    }
    // (only near the skin: it is asked very often)
    all - shape.uneven.filter(|_| all.abs() < 0.12).map_or(0.0, |uneven| uneven(p))
}

/// Which way is out here, not of length one.
fn slope(shape: &Shape, p: Vec3, step: f32) -> Vec3 {
    // (four corners of a cube are enough)
    [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::ONE]
        .into_iter()
        .map(|way| way * far(shape, p + way * step))
        .sum::<Vec3>()
        / (4.0 * step)
}

/// The joints that a place on the skin moves with.
fn holds(lumps: &[Lump], p: Vec3) -> ([u16; 4], [f32; 4]) {
    let away: Vec<f32> = lumps.iter().map(|lump| lump.far(p)).collect();
    let near = away.iter().copied().fold(f32::MAX, f32::min);
    let mut by_joint: Vec<(u16, f32)> = Vec::new();
    for (lump, away) in lumps.iter().zip(&away) {
        let weight = (-(away - near) / lump.soft()).exp();
        match by_joint.iter_mut().find(|(joint, _)| *joint == u16::from(lump.joint)) {
            Some((_, most)) => *most = most.max(weight),
            None => by_joint.push((u16::from(lump.joint), weight)),
        }
    }
    by_joint.sort_by(|a, b| b.1.total_cmp(&a.1));
    by_joint.truncate(4);
    by_joint.retain(|(_, weight)| *weight > 0.03);
    let all: f32 = by_joint.iter().map(|(_, weight)| weight).sum();
    let mut held = ([0; 4], [0.0; 4]);
    for (k, (joint, weight)) in by_joint.into_iter().enumerate() {
        held.0[k] = joint;
        held.1[k] = weight / all;
    }
    held
}

/// One skin over the lumps, first in squares of `cell`, then with only `most` triangles. Where `finer` is more than
/// one, more of them are kept.
pub(crate) fn skin(shape: &Shape, cell: f32, most: &[usize], finer: impl Fn(Vec3) -> f32) -> Vec<Skin> {
    let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
    for lump in &shape.lumps {
        for (end, r) in [(lump.a, lump.ra), (lump.b, lump.rb)] {
            let r = Vec3::new(r * lump.wide.max(1.0), r, r) + lump.flows * 0.3;
            low = low.min(end - r);
            high = high.max(end + r);
        }
    }
    let (at, faces) = nets(shape, low - cell * 2.0, high + cell * 2.0, cell);
    let mut simpler = Simpler::new(at, faces, finer);
    most.iter()
        .map(|&most| {
            simpler.down_to(most);
            let (mut at, faces) = simpler.shown();
            let step = cell * 0.35;
            for p in &mut at {
                for _ in 0..3 {
                    let way = slope(shape, *p, step);
                    let much = far(shape, *p) / way.length_squared().max(0.05);
                    *p -= (way * much).clamp_length_max(cell);
                }
            }
            let out: Vec<Vec3> = at.iter().map(|&p| slope(shape, p, step).normalize_or(Vec3::Y)).collect();
            // where little sky comes in, between the legs and below the belly, it is darker
            let colour = at
                .iter()
                .zip(&out)
                .map(|(&p, &out)| {
                    let shut: f32 = [2.0, 5.0, 10.0]
                        .into_iter()
                        .map(|far_off| {
                            let far_off = far_off * cell;
                            (1.0 - far(shape, p + out * far_off) / far_off).clamp(0.0, 1.0)
                        })
                        .sum();
                    Vec3::splat(1.0 - 0.21 * shut)
                })
                .collect();
            let (joints, weights) = at.iter().map(|&p| holds(&shape.lumps, p)).unzip();
            Skin { at, out, colour, joints, weights, faces }
        })
        .collect()
}

/// Lays a net over the lumps: a corner in every cell that their surface goes through.
fn nets(shape: &Shape, low: Vec3, high: Vec3, cell: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let size = ((high - low) / cell).ceil().as_uvec3() + UVec3::ONE;
    let [nx, ny, nz] = size.to_array().map(|n| n as usize);
    let place = |x: usize, y: usize, z: usize| low + Vec3::new(x as f32, y as f32, z as f32) * cell;
    let index = |x: usize, y: usize, z: usize| x + nx * (y + ny * z);
    // only the blocks near the surface are looked at closely
    const BLOCK: usize = 6;
    let mut field = vec![f32::MAX; nx * ny * nz];
    let half = BLOCK as f32 * 0.5;
    for z0 in (0..nz).step_by(BLOCK) {
        for y0 in (0..ny).step_by(BLOCK) {
            for x0 in (0..nx).step_by(BLOCK) {
                let middle = place(x0, y0, z0) + Vec3::splat(half * cell);
                let away = far(shape, middle);
                let close = away.abs() < half * cell * 2.6;
                for z in z0..(z0 + BLOCK).min(nz) {
                    for y in y0..(y0 + BLOCK).min(ny) {
                        for x in x0..(x0 + BLOCK).min(nx) {
                            field[index(x, y, z)] = if close { far(shape, place(x, y, z)) } else { away };
                        }
                    }
                }
            }
        }
    }
    let mut corners = Vec::new();
    let mut faces = Vec::new();
    let mut found = vec![u32::MAX; nx * ny * nz];
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let at = |k: usize| (x + (k & 1), y + (k >> 1 & 1), z + (k >> 2 & 1));
                let values: [f32; 8] = std::array::from_fn(|k| {
                    let (x, y, z) = at(k);
                    field[index(x, y, z)]
                });
                let inside = values.iter().filter(|value| **value < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for a in 0..8 {
                    for bit in [1, 2, 4] {
                        let b = a | bit;
                        if b == a || (values[a] < 0.0) == (values[b] < 0.0) {
                            continue;
                        }
                        let t = values[a] / (values[a] - values[b]);
                        let [from, to] = [a, b].map(|k| {
                            let (x, y, z) = at(k);
                            place(x, y, z)
                        });
                        sum += from.lerp(to, t);
                        count += 1.0;
                    }
                }
                found[index(x, y, z)] = corners.len() as u32;
                corners.push(sum / count);
            }
        }
    }
    let mut square = |cells: [usize; 4], turned: bool| {
        let c = cells.map(|cell| found[cell]);
        if c.contains(&u32::MAX) {
            return;
        }
        let c = if turned { [c[0], c[3], c[2], c[1]] } else { c };
        faces.push([c[0], c[1], c[2]]);
        faces.push([c[0], c[2], c[3]]);
    };
    for z in 1..nz - 1 {
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = field[index(x, y, z)] < 0.0;
                if here != (field[index(x + 1, y, z)] < 0.0) {
                    square([index(x, y - 1, z - 1), index(x, y, z - 1), index(x, y, z), index(x, y - 1, z)], !here);
                }
                if here != (field[index(x, y + 1, z)] < 0.0) {
                    square([index(x - 1, y, z - 1), index(x - 1, y, z), index(x, y, z), index(x, y, z - 1)], !here);
                }
                if here != (field[index(x, y, z + 1)] < 0.0) {
                    square([index(x - 1, y - 1, z), index(x, y - 1, z), index(x, y, z), index(x - 1, y, z)], !here);
                }
            }
        }
    }
    (corners, faces)
}

/// How far a place is from a set of planes, all squared and added up.
#[derive(Clone, Copy, Default)]
struct Planes([f64; 10]);

impl Planes {
    fn add_plane(&mut self, out: Vec3, through: Vec3, weight: f64) {
        let [a, b, c] = out.to_array().map(f64::from);
        let d = -f64::from(out.dot(through));
        let all = [a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d];
        for (sum, more) in self.0.iter_mut().zip(all) {
            *sum += more * weight;
        }
    }

    fn with(mut self, other: &Planes) -> Planes {
        for (sum, more) in self.0.iter_mut().zip(other.0) {
            *sum += more;
        }
        self
    }

    fn at(&self, p: Vec3) -> f64 {
        let [x, y, z] = p.to_array().map(f64::from);
        let q = &self.0;
        q[0] * x * x + 2.0 * q[1] * x * y + 2.0 * q[2] * x * z + 2.0 * q[3] * x + q[4] * y * y + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y + q[7] * z * z + 2.0 * q[8] * z + q[9]
    }

    /// The place that is nearest to all of them.
    fn best(&self) -> Option<Vec3> {
        let q = &self.0;
        let (a, b, c, d, e, f) = (q[0], q[1], q[2], q[4], q[5], q[7]);
        let det = a * (d * f - e * e) - b * (b * f - e * c) + c * (b * e - d * c);
        let size = (a + d + f) / 3.0;
        if det.abs() < size * size * size * 1e-3 {
            return None;
        }
        let r = [-q[3], -q[6], -q[8]];
        let x = r[0] * (d * f - e * e) - b * (r[1] * f - e * r[2]) + c * (r[1] * e - d * r[2]);
        let y = a * (r[1] * f - e * r[2]) - r[0] * (b * f - e * c) + c * (b * r[2] - r[1] * c);
        let z = a * (d * r[2] - r[1] * e) - b * (b * r[2] - r[1] * c) + r[0] * (b * e - d * c);
        Some(Vec3::new((x / det) as f32, (y / det) as f32, (z / det) as f32))
    }
}

/// An edge that could go, the cheapest first.
struct Edge {
    cost: f64,
    ends: [u32; 2],
    /// How often its ends had changed when it was looked at.
    seen: [u32; 2],
    to: Vec3,
}

impl PartialEq for Edge {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Edge {}
impl PartialOrd for Edge {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Edge {
    fn cmp(&self, other: &Self) -> Ordering {
        // (by its ends too, so that every computer makes the same animal)
        other.cost.total_cmp(&self.cost).then_with(|| other.ends.cmp(&self.ends))
    }
}

/// Takes edges away from a skin where that is seen the least (after Garland and Heckbert).
struct Simpler {
    at: Vec<Vec3>,
    planes: Vec<Planes>,
    faces: Vec<Option<[u32; 3]>>,
    round: Vec<Vec<u32>>,
    changes: Vec<u32>,
    left: usize,
    edges: BinaryHeap<Edge>,
}

impl Simpler {
    fn new(at: Vec<Vec3>, faces: Vec<[u32; 3]>, finer: impl Fn(Vec3) -> f32) -> Self {
        let mut all = Self {
            planes: vec![Planes::default(); at.len()],
            round: vec![Vec::new(); at.len()],
            changes: vec![0; at.len()],
            left: faces.len(),
            edges: BinaryHeap::new(),
            faces: faces.iter().copied().map(Some).collect(),
            at,
        };
        for (i, face) in faces.iter().enumerate() {
            let [a, b, c] = face.map(|k| all.at[k as usize]);
            let out = (b - a).cross(c - a);
            let area = out.length();
            if area > 0.0 {
                let weight = f64::from(area * finer((a + b + c) / 3.0));
                for &k in face {
                    all.planes[k as usize].add_plane(out / area, a, weight);
                }
            }
            for &k in face {
                all.round[k as usize].push(i as u32);
            }
        }
        for face in &faces {
            for (a, b) in [(face[0], face[1]), (face[1], face[2]), (face[2], face[0])] {
                if a < b {
                    all.look_at(a, b);
                }
            }
        }
        all
    }

    fn look_at(&mut self, a: u32, b: u32) {
        let planes = self.planes[a as usize].with(&self.planes[b as usize]);
        let (pa, pb) = (self.at[a as usize], self.at[b as usize]);
        let long = pa.distance(pb);
        let middle = pa.lerp(pb, 0.5);
        let mut to = middle;
        let mut cost = planes.at(middle);
        let better = planes.best().filter(|best| best.distance(middle) < long);
        for other in [Some(pa), Some(pb), better].into_iter().flatten() {
            let one = planes.at(other);
            if one < cost {
                (to, cost) = (other, one);
            }
        }
        // (a short edge before a long one, or flat parts get splinters)
        let weight = planes.0[0] + planes.0[4] + planes.0[7];
        let cost = cost.max(0.0) + weight * f64::from(long * long) * 2e-3;
        let seen = [self.changes[a as usize], self.changes[b as usize]];
        self.edges.push(Edge { cost, ends: [a, b], seen, to });
    }

    fn neighbours(&self, a: u32) -> Vec<u32> {
        let mut all: Vec<u32> = self.round[a as usize]
            .iter()
            .filter_map(|&face| self.faces[face as usize])
            .flatten()
            .filter(|&k| k != a)
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether a triangle would turn over if this corner moved.
    fn turns_over(&self, a: u32, other: u32, to: Vec3) -> bool {
        self.round[a as usize].iter().filter_map(|&face| self.faces[face as usize]).any(|face| {
            if face.contains(&other) {
                return false;
            }
            let old = face.map(|k| self.at[k as usize]);
            let new = face.map(|k| if k == a { to } else { self.at[k as usize] });
            let out = |[a, b, c]: [Vec3; 3]| (b - a).cross(c - a);
            let (old, new) = (out(old), out(new));
            let longest = new.length();
            longest < 1e-10 || old.dot(new) < 0.25 * old.length() * longest
        })
    }

    fn down_to(&mut self, most: usize) {
        while self.left > most {
            let Some(edge) = self.edges.pop() else { return };
            let [a, b] = edge.ends;
            if [a, b].map(|k| self.changes[k as usize]) != edge.seen || edge.seen.contains(&u32::MAX) {
                continue;
            }
            let (na, nb) = (self.neighbours(a), self.neighbours(b));
            if na.iter().filter(|k| nb.contains(k)).count() != 2
                || self.turns_over(a, b, edge.to)
                || self.turns_over(b, a, edge.to)
            {
                continue;
            }
            self.at[a as usize] = edge.to;
            self.planes[a as usize] = self.planes[a as usize].with(&self.planes[b as usize]);
            for face in std::mem::take(&mut self.round[b as usize]) {
                let Some(corners) = self.faces[face as usize] else { continue };
                if corners.contains(&a) {
                    self.faces[face as usize] = None;
                    self.left -= 1;
                } else {
                    self.faces[face as usize] = Some(corners.map(|k| if k == b { a } else { k }));
                    self.round[a as usize].push(face);
                }
            }
            let faces = &self.faces;
            self.round[a as usize].retain(|&face| faces[face as usize].is_some());
            self.changes[a as usize] += 1;
            self.changes[b as usize] = u32::MAX;
            for near in self.neighbours(a) {
                self.look_at(a.min(near), a.max(near));
            }
        }
    }

    fn shown(&self) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let mut new = vec![u32::MAX; self.at.len()];
        let mut at = Vec::new();
        let faces = self
            .faces
            .iter()
            .flatten()
            .map(|face| {
                face.map(|k| {
                    let k = k as usize;
                    if new[k] == u32::MAX {
                        new[k] = at.len() as u32;
                        at.push(self.at[k]);
                    }
                    new[k]
                })
            })
            .collect();
        (at, faces)
    }
}

// ---- the hard parts: horns, hooves, ears and eyes -----------------------------------------------

/// A round bar through these points, each with its own thickness, that moves with one joint.
pub(crate) fn bar(joint: u8, points: &[(Vec3, f32)], sides: usize, wide: f32, colours: [Vec3; 2]) -> Skin {
    let mut skin = Skin::default();
    let last = points.len() - 1;
    let mut across = Vec3::X;
    for (i, &(p, r)) in points.iter().enumerate() {
        let along = (points[(i + 1).min(last)].0 - points[i.saturating_sub(1)].0).normalize_or(Vec3::Y);
        across = (across - along * across.dot(along)).normalize_or(along.any_orthonormal_vector());
        let up = along.cross(across);
        for side in 0..sides {
            let (sin, cos) = (side as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            skin.at.push(p + (across * cos * wide + up * sin) * r);
            skin.out.push((across * cos / wide + up * sin).normalize());
            skin.colour.push(colours[0].lerp(colours[1], i as f32 / last as f32));
        }
    }
    for i in 0..last {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let [a, b] = [i, i + 1].map(|ring| (ring * sides + side) as u32);
            let [c, d] = [i + 1, i].map(|ring| (ring * sides + next) as u32);
            skin.faces.extend([[a, d, c], [a, c, b]]);
        }
    }
    // (both ends are closed)
    for (ring, flip) in [(0, true), (last, false)] {
        let along = (points[last.min(ring.max(1))].0 - points[last.min(ring.max(1)) - 1].0).normalize_or(Vec3::Y);
        let middle = skin.at.len() as u32;
        skin.at.push(points[ring].0);
        skin.out.push(if flip { -along } else { along });
        skin.colour.push(colours[usize::from(!flip)]);
        for side in 0..sides {
            let [a, b] = [side, (side + 1) % sides].map(|side| (ring * sides + side) as u32);
            skin.faces.push(if flip { [middle, b, a] } else { [middle, a, b] });
        }
    }
    held_by(skin, joint)
}

fn held_by(mut skin: Skin, joint: u8) -> Skin {
    skin.joints = vec![[u16::from(joint), 0, 0, 0]; skin.at.len()];
    skin.weights = vec![[1.0, 0.0, 0.0, 0.0]; skin.at.len()];
    skin
}

/// An egg of these half-sizes.
pub(crate) fn ball(joint: u8, at: Vec3, half: Vec3, (sides, rings): (usize, usize), colour: Vec3) -> Skin {
    let mut skin = Skin::default();
    for ring in 0..=rings {
        let (sin, cos) = (ring as f32 / rings as f32 * std::f32::consts::PI).sin_cos();
        for side in 0..sides {
            let (s, c) = (side as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let out = Vec3::new(c * sin, cos, s * sin);
            skin.at.push(at + out * half);
            skin.out.push((out / half).normalize());
            skin.colour.push(colour);
        }
    }
    for ring in 0..rings {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let [a, d] = [side, next].map(|side| (ring * sides + side) as u32);
            let [b, c] = [side, next].map(|side| ((ring + 1) * sides + side) as u32);
            if ring > 0 {
                skin.faces.push([a, d, c]);
            }
            if ring + 1 < rings {
                skin.faces.push([a, c, b]);
            }
        }
    }
    held_by(skin, joint)
}

/// A leaf, for an ear or a feather: from its foot to its tip, open towards `open`, this wide halfway, and hollow by
/// `cup` of its width.
pub(crate) fn leaf(
    joint: u8,
    [foot, tip]: [Vec3; 2],
    open: Vec3,
    wide: &[f32],
    cup: f32,
    [back, inside]: [Vec3; 2],
) -> Skin {
    let mut skin = Skin::default();
    let along = tip - foot;
    let open = (open - along * open.dot(along) / along.length_squared()).normalize_or(Vec3::Z);
    let across = open.cross(along).normalize_or(Vec3::X);
    let last = wide.len() - 1;
    // the back and the hollow, each with its own corners
    for (side, colour) in [(-1.0, back), (1.0, inside)] {
        let base = skin.at.len() as u32;
        for (i, &w) in wide.iter().enumerate() {
            // (its foot is sunk in the head)
            let (p, w) = if i == 0 { (foot - along * 0.16, w * 0.55) } else { (foot + along * (i as f32 / last as f32), w) };
            for (x, deep) in [(-1.0, 0.0), (-0.55, 0.8), (0.0, 1.0), (0.55, 0.8), (1.0, 0.0_f32)] {
                let thick = 0.05 * w * (1.0 - f32::abs(x));
                skin.at.push(p + across * x * w - open * (deep * cup * w - side * thick));
                skin.out.push(((open + across * -x * cup) * side).normalize());
                let deep = if side > 0.0 { 1.0 - 0.6 * (1.0 - i as f32 / last as f32) * (1.0 - x * x) } else { 1.0 };
                skin.colour.push(colour * deep);
            }
        }
        for i in 0..last as u32 {
            for k in 0..4 {
                let [a, b, c, d] = [(i, k), (i, k + 1), (i + 1, k + 1), (i + 1, k)].map(|(i, k)| base + i * 5 + k);
                skin.faces.extend(if side < 0.0 { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] });
            }
        }
    }
    held_by(skin, joint)
}

/// The place on the skin nearest to this one, and which way is out there.
pub(crate) fn on(shape: &Shape, p: Vec3, fine: f32) -> (Vec3, Vec3) {
    let mut at = p;
    for _ in 0..12 {
        let way = slope(shape, at, fine);
        at -= way * (far(shape, at) / way.length_squared().max(0.05));
    }
    (at, slope(shape, at, fine).normalize_or(Vec3::Y))
}

/// The same points with rounder bends between them.
pub(crate) fn smooth(points: &[(Vec3, f32)], between: usize) -> Vec<(Vec3, f32)> {
    let last = points.len() - 1;
    let mut all = Vec::new();
    for i in 0..last {
        let [a, b, c, d] = [i.saturating_sub(1), i, i + 1, (i + 2).min(last)].map(|k| points[k]);
        for step in 0..between {
            let t = step as f32 / between as f32;
            let bent = |a: Vec3, b: Vec3, c: Vec3, d: Vec3| {
                b + (c - a) * 0.5 * t + (a - b * 2.5 + c * 2.0 - d * 0.5) * t * t + (b * 1.5 - a * 0.5 - c * 1.5 + d * 0.5) * t * t * t
            };
            all.push((bent(a.0, b.0, c.0, d.0), b.1 + (c.1 - b.1) * t));
        }
    }
    all.push(points[last]);
    all
}

/// Flat rings on top of each other, each round (or oval) about its middle.
pub(crate) fn pile(joint: u8, rings: &[(Vec3, Vec2)], sides: usize, colours: [Vec3; 2]) -> Skin {
    let mut skin = Skin::default();
    let last = rings.len() - 1;
    for (i, &(middle, wide)) in rings.iter().enumerate() {
        for side in 0..sides {
            let (sin, cos) = (side as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            skin.at.push(middle + Vec3::new(cos * wide.x, 0.0, sin * wide.y));
            skin.out.push(Vec3::new(cos / wide.x, 0.25 / wide.x, sin / wide.y).normalize());
            skin.colour.push(colours[0].lerp(colours[1], i as f32 / last as f32));
        }
    }
    for i in 0..last {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let [a, d] = [side, next].map(|side| (i * sides + side) as u32);
            let [b, c] = [side, next].map(|side| ((i + 1) * sides + side) as u32);
            skin.faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    let middle = skin.at.len() as u32;
    skin.at.push(rings[last].0);
    skin.out.push(Vec3::Y);
    skin.colour.push(colours[1]);
    for side in 0..sides {
        let [a, b] = [side, (side + 1) % sides].map(|side| (last * sides + side) as u32);
        skin.faces.push([middle, b, a]);
    }
    held_by(skin, joint)
}

/// A cloth of hair: rows of places from where it grows to where it ends. It lies on the skin, never in it.
pub(crate) fn hair(shape: &Shape, rows: &[Vec<Vec3>], thick: f32, fine: f32, colours: [Vec3; 2]) -> Skin {
    let mut skin = Skin::default();
    let (high, wide) = (rows.len(), rows[0].len());
    let place = |row: usize, k: usize| {
        let p = rows[row][k];
        let deep = far(shape, p);
        let over = if row + 1 == high { thick * 0.4 } else { thick };
        if deep < over { p + slope(shape, p, fine).normalize_or(Vec3::Y) * (over - deep) } else { p }
    };
    let at: Vec<Vec<Vec3>> = (0..high).map(|row| (0..wide).map(|k| place(row, k)).collect()).collect();
    for side in [1.0, -1.0] {
        let base = skin.at.len() as u32;
        for row in 0..high {
            for k in 0..wide {
                let down = at[(row + 1).min(high - 1)][k] - at[row.saturating_sub(1)][k];
                let along = at[row][(k + 1).min(wide - 1)] - at[row][k.saturating_sub(1)];
                let out = down.cross(along).normalize_or(Vec3::Y);
                skin.at.push(at[row][k] - if side < 0.0 { out * thick * 0.5 } else { Vec3::ZERO });
                skin.out.push(out * side);
                // (locks: lighter and darker in turn)
                let tone = colours[0].lerp(colours[1], row as f32 / (high - 1) as f32);
                skin.colour.push(tone * if k % 2 == 0 { 1.0 } else { 0.72 });
            }
        }
        for row in 0..high as u32 - 1 {
            for k in 0..wide as u32 - 1 {
                let n = wide as u32;
                let [a, b, c, d] = [row * n + k, (row + 1) * n + k, (row + 1) * n + k + 1, row * n + k + 1].map(|i| base + i);
                skin.faces.extend(if side > 0.0 { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] });
            }
        }
    }
    held_by(skin, LOOSE)
}

/// What an eye looks like.
#[derive(Clone, Copy)]
pub(crate) struct Eye {
    /// Its colour, and that of the lids at their edge.
    pub iris: Vec3,
    pub rim: Vec3,
    /// How far the pupil reaches along the eye and up, as parts of the iris.
    pub pupil: [f32; 2],
    /// How far the lids are open, along the eye and up, in radians seen from the middle of the ball.
    pub open: [f32; 2],
    /// How much higher the corner at the ear is, in radians.
    pub slant: f32,
}

/// An eye in its socket: a ball that is mostly in the head, lids over it, and the light of the sky in it. `at` is on
/// the skin, `looks` is where it looks. `skin` is the colour of the head there.
pub(crate) fn eye(joint: u8, at: Vec3, looks: Vec3, r: f32, kind: &Eye, skin: Vec3, fine: bool) -> Skin {
    let looks = looks.normalize();
    let middle = at - looks * r * 0.62;
    // along the eye, from the nose to the ear, and up
    let up = (Vec3::Y - looks * looks.y).normalize_or(Vec3::Z);
    let along = up.cross(looks);
    // (`along` runs forward on one side of the head and backward on the other)
    let back = if along.z < 0.0 { 1.0 } else { -1.0 };
    let turn = Quat::from_axis_angle(looks, kind.slant * back);
    let (up, along) = (turn * up, turn * along * back);
    let mirrored = back < 0.0;
    let toward = |away: f32, round: f32| {
        let (sin, cos) = round.sin_cos();
        looks * away.cos() + (along * cos + up * sin) * away.sin()
    };
    let oval = |[a, b]: [f32; 2], round: f32| {
        let (sin, cos) = round.sin_cos();
        ((cos / a).powi(2) + (sin / b).powi(2)).sqrt().recip()
    };
    let sides = if fine { 16 } else { 8 };
    let mut all = Skin::default();
    let iris = 0.92;
    let mut rings = |radius: f32, rings: &[&dyn Fn(f32) -> (f32, Vec3)], closed: Option<Vec3>, inward: f32| {
        let base = all.at.len() as u32;
        for ring in rings {
            for side in 0..sides {
                let round = side as f32 / sides as f32 * std::f32::consts::TAU;
                let (away, colour) = ring(round);
                let out = toward(away, round);
                all.at.push(middle + out * radius);
                all.out.push(out.lerp(looks, inward).normalize());
                all.colour.push(colour);
            }
        }
        let sides = sides as u32;
        for i in 0..rings.len() as u32 - 1 {
            for side in 0..sides {
                let next = (side + 1) % sides;
                let [a, b, c, d] = [i * sides + side, (i + 1) * sides + side, (i + 1) * sides + next, i * sides + next];
                all.faces.extend([[a, b, c], [a, c, d]].map(|[a, b, c]| if mirrored { [a, c, b] } else { [a, b, c] }).map(|face| face.map(|k| base + k)));
            }
        }
        if let Some(colour) = closed {
            let tip = all.at.len() as u32;
            all.at.push(middle + looks * radius);
            all.out.push(looks);
            all.colour.push(colour);
            all.faces.extend((0..sides).map(|side| {
                let next = (side + 1) % sides;
                if mirrored { [tip, base + next, base + side] } else { [tip, base + side, base + next] }
            }));
        }
    };
    let black = Vec3::splat(0.004);
    // the iris is lighter where the sky shines in it, and dark at its edge
    let lit = |round: f32, much: f32| kind.iris * (0.75 + 0.55 * round.sin().max(0.0)) * much;
    let pupil = |round: f32| oval(kind.pupil.map(|part| part * iris), round);
    if fine {
        rings(
            r,
            &[
                &|round| (pupil(round) * 0.96, black),
                &|round| (pupil(round) * 1.04 + 0.01, lit(round, 0.8)),
                &|round| (pupil(round) * 0.4 + iris * 0.6, lit(round, 1.15)),
                &|round| (iris * 0.95, lit(round, 0.55)),
                &|_| (iris * 1.02, black),
                &|_| (1.35, black),
            ],
            Some(black),
            0.0,
        );
        // the lids: a dark wet edge, a fold, and then the skin
        let edge = |round: f32| {
            // (the upper lid is straighter, and the corner at the nose lies lower)
            let [a, b] = kind.open;
            let high = if round.sin() > 0.0 { b * (1.0 - 0.10 * round.cos()) } else { b * (0.84 - 0.12 * round.cos()) };
            oval([a, high], round)
        };
        rings(
            r * 1.02,
            &[&|round| (edge(round), kind.rim * 0.5), &|round| (edge(round) + 0.05, kind.rim)],
            None,
            0.4,
        );
        rings(
            r * 1.10,
            &[
                &|round| (edge(round) + 0.03, kind.rim),
                &|round| (edge(round) + 0.16, kind.rim.lerp(skin, 0.45)),
                &|round| (edge(round).max(0.72) + 0.20, skin * 0.92),
                &|round| (edge(round).max(0.95) + 0.22, skin),
            ],
            None,
            0.35,
        );
    } else {
        rings(
            r * 1.02,
            &[&|round| (pupil(round), black), &|round| (oval([kind.open[0], kind.open[1] * 0.92], round), lit(round, 0.6)), &|_| (1.2, kind.rim)],
            Some(black),
            0.0,
        );
    }
    // a window of sky, high in the eye
    if fine {
        let out = toward(0.34, 1.95);
        let across = out.cross(Vec3::Y).normalize_or(along);
        let rise = across.cross(out);
        let base = all.at.len() as u32;
        all.at.push(middle + out * r * 1.02);
        all.out.push(out);
        all.colour.push(Vec3::new(0.80, 0.86, 0.95));
        for side in 0..7 {
            let (sin, cos) = (side as f32 / 7.0 * std::f32::consts::TAU).sin_cos();
            all.at.push(middle + (out + (across * cos * 0.14 + rise * sin * 0.10)).normalize() * r * 1.012);
            all.out.push(out);
            all.colour.push(Vec3::new(0.45, 0.50, 0.58));
        }
        all.faces.extend((0..7).map(|k| [base, base + 1 + (k + 1) % 7, base + 1 + k]));
    }
    held_by(all, joint)
}

/// The line where the lips meet, on both sides of a snout: from its front to this corner.
pub(crate) fn lips(shape: &Shape, joint: u8, front: Vec3, corner: Vec3, thick: f32, colour: Vec3) -> Skin {
    let mut all = Skin::default();
    for side in [1.0, -1.0] {
        let line: Vec<(Vec3, f32)> = (0..8)
            .map(|i| {
                let t = i as f32 / 7.0;
                // (from the side, so that it stays on the cheek)
                let from = front.lerp(corner, t) + Vec3::X * corner.x * 1.5 * t.sqrt();
                let (at, out) = on(shape, Vec3::new(from.x * side, from.y, from.z), thick);
                (at - out * thick * 0.45, thick * if i == 7 { 0.4 } else { 1.0 })
            })
            .collect();
        all.join(bar(joint, &line, 5, 1.0, [colour, colour]));
    }
    all
}
