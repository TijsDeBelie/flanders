use std::collections::BTreeMap;

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    image::{
        CompressedImageFormats, ImageAddressMode, ImageSampler, ImageSamplerDescriptor, ImageType,
    },
    mesh::Indices,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        render_resource::{AsBindGroup, PrimitiveTopology},
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use game_core::World;

use crate::{
    scene::WorldScene,
    session::Session,
    terrain::{FARTHEST, Ground},
};

const HALF: f32 = 1.3;
const EDGE: f32 = HALF * 1.3;
type PositionKey = (u32, u32);
type BatchKey = (i32, i32);

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub struct RoadSurface {
    #[texture(100, dimension = "2d_array")]
    #[sampler(101)]
    surfaces: Handle<Image>,
    #[uniform(102)]
    clock: Vec4,
    #[storage(103, read_only)]
    climate: Handle<ShaderBuffer>,
}

impl MaterialExtension for RoadSurface {
    fn fragment_shader() -> ShaderRef {
        "embedded://flanders_bevy/road.wesl".into()
    }
}

pub type RoadMaterial = ExtendedMaterial<StandardMaterial, RoadSurface>;

pub struct RoadPlugin;
impl Plugin for RoadPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "road.wesl");
        app.add_plugins(MaterialPlugin::<RoadMaterial>::default());
    }
}

fn material(
    images: &mut Assets<Image>,
    origin: Vec2,
    climate: Handle<ShaderBuffer>,
) -> RoadMaterial {
    let mut surface = Image::from_buffer(
        include_bytes!("../assets/road-surfaces.png"),
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::MirrorRepeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        }),
        RenderAssetUsages::RENDER_WORLD,
    )
    .expect("the browser road texture atlas is a PNG");
    surface
        .reinterpret_stacked_2d_as_array(4)
        .expect("four regular road surfaces");
    RoadMaterial {
        base: StandardMaterial {
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 1.0,
            metallic: 0.0,
            depth_bias: 0.01,
            ..default()
        },
        extension: RoadSurface {
            surfaces: images.add(surface),
            clock: Vec4::new(origin.x, origin.y, 1.0e9, 0.0),
            climate,
        },
    }
}

fn key(point: Vec2) -> PositionKey {
    let bits = |value: f32| if value == 0.0 { 0 } else { value.to_bits() };
    (bits(point.x), bits(point.y))
}

pub(crate) struct Line {
    pub kind: u8,
    pub birth: f32,
    pub tier: f32,
    /// What its design puts beside it (see roadside.rs).
    pub design: u8,
    pub points: Vec<Vec2>,
}

/// The roads joined where they run on into each other.
pub(crate) fn whole_roads(flat: &[f32], origin: Vec2) -> Vec<Line> {
    join(parse(flat, origin))
}

fn parse(flat: &[f32], origin: Vec2) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut tail = flat;
    while let [kind, birth, tier, design, count, points @ ..] = tail {
        let count = *count as usize;
        let Some((samples, rest)) = points.split_at_checked(count.saturating_mul(2)) else {
            break;
        };
        tail = rest;
        let points: Vec<_> = samples
            .chunks_exact(2)
            .map(|pair| Vec2::new(pair[0], pair[1]) - origin)
            .collect();
        if points.len() >= 2
            && points
                .iter()
                .any(|point| point.abs().max_element() < FARTHEST)
        {
            lines.push(Line {
                kind: *kind as u8,
                birth: *birth,
                tier: tier.clamp(0.0, 3.0),
                design: *design as u8,
                points,
            });
        }
    }
    lines
}

#[derive(Default)]
struct Junction {
    ends: Vec<(usize, bool)>,
    tier: f32,
}

fn junctions(lines: &[Line]) -> BTreeMap<PositionKey, Junction> {
    let mut junctions = BTreeMap::<_, Junction>::new();
    for (index, line) in lines.iter().enumerate() {
        for (finish, at) in [
            (false, line.points[0]),
            (true, *line.points.last().unwrap()),
        ] {
            let node = junctions.entry(key(at)).or_default();
            node.ends.push((index, finish));
            node.tier = node.tier.max(line.tier);
        }
    }
    junctions
}

fn join(mut lines: Vec<Line>) -> Vec<Line> {
    let nodes = junctions(&lines);
    let mut joined = Vec::new();
    for i in 0..lines.len() {
        if lines[i].points.is_empty() {
            continue;
        }
        let mut points = std::mem::take(&mut lines[i].points);
        let mut birth = lines[i].birth;
        let tier = lines[i].tier;
        let mut design = lines[i].design;
        if lines[i].kind == 1 {
            for _ in 0..2 {
                while let Some(node) = nodes.get(&key(*points.last().unwrap())) {
                    if node.ends.len() != 2 {
                        break;
                    }
                    let next = node.ends.iter().find(|&&(j, _)| {
                        j != i
                            && lines[j].kind == 1
                            && lines[j].tier == tier
                            && !lines[j].points.is_empty()
                    });
                    let Some(&(j, reverse)) = next else {
                        break;
                    };
                    birth = birth.max(lines[j].birth);
                    design &= lines[j].design;
                    let mut rest = std::mem::take(&mut lines[j].points);
                    if reverse {
                        rest.reverse();
                    }
                    points.extend(rest.into_iter().skip(1));
                }
                points.reverse();
            }
        }
        joined.push(Line {
            kind: lines[i].kind,
            birth,
            tier,
            design,
            points,
        });
    }
    joined
}

#[derive(Default)]
struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    shared: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

fn road_height(ground: &Ground, at: Vec2) -> Option<f32> {
    let height = ground.height_afar(at)?;
    let dx = (ground.height_afar(at + Vec2::X * 0.8).unwrap_or(height) - height).abs();
    let dz = (ground.height_afar(at + Vec2::Y * 0.8).unwrap_or(height) - height).abs();
    Some(height + 0.09 + (dx.max(dz) * 0.25).min(0.14))
}

impl MeshBuilder {
    fn vertex(&mut self, at: Vec3, paved: &Paved) -> u32 {
        self.positions.push(at.to_array());
        self.colors.push([paved.birth, paved.along, paved.tier, paved.edge * 0.95]);
        self.uv.push(paved.uv);
        self.shared.push([paved.shared, 0.0]);
        self.positions.len() as u32 - 1
    }

    fn mesh(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        let normals = vec![[0.0, 1.0, 0.0]; self.positions.len()];
        Some(
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.shared)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices)),
        )
    }
}

fn batch_key(at: Vec2) -> BatchKey {
    let at = (at / 64.0).floor().as_ivec2();
    (at.x, at.y)
}

fn smooth(from: f32, to: f32, at: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One road on its way through the paving.
struct Arm<'a> {
    points: &'a [Vec2],
    lengths: Vec<f32>,
    birth: f32,
    tier: f32,
    /// Whether nothing follows at its beginning and at its end: there it runs out in a point.
    loose: [bool; 2],
}

/// Over how much of its length a road that leads nowhere runs out, and by how much of its breadth.
const TAPER: (f32, f32) = (2.0, 0.4);

impl Arm<'_> {
    /// How much narrower the road is here than elsewhere.
    fn narrows(&self, distance: f32) -> f32 {
        let ends = [distance, self.length() - distance];
        let near = |(loose, away): (bool, f32)| if loose { 1.0 - smooth(0.0, TAPER.0, away) } else { 0.0 };
        self.loose.into_iter().zip(ends).map(near).fold(0.0, f32::max) * TAPER.1
    }

    fn length(&self) -> f32 {
        *self.lengths.last().unwrap()
    }

    fn passes(&self, at: Vec2, reach: f32) -> bool {
        self.points.windows(2).any(|pair| {
            let along = pair[1] - pair[0];
            let t = ((at - pair[0]).dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0);
            (pair[0] + along * t).distance_squared(at) < reach * reach
        })
    }
}

/// How a road lies by a place: how far off its middle is, and how far along the road that is.
#[derive(Clone, Copy)]
struct Beside {
    arm: usize,
    away: f32,
    distance: f32,
    /// The same two for its stones, which go straight on past the end of a road, and right or left of it.
    aside: f32,
    stones: f32,
    /// From the middle of the road to the place.
    out: Vec2,
    /// By how much the road is narrower here.
    narrows: f32,
}

impl Beside {
    /// 1 in the middle of the road, 0 at its edge, and less beside it.
    fn cover(&self) -> f32 {
        1.0 - self.away / EDGE - self.narrows
    }

    fn part(&self, arms: &[Arm]) -> f32 {
        self.distance / arms[self.arm].length()
    }
}

/// The paving at a place.
#[derive(Clone, Copy)]
struct Paved {
    /// 1 in the middle of a road, 0 at the edge.
    edge: f32,
    uv: [f32; 2],
    /// From 0 on a road by itself to 1 where roads meet: there the stones lie by the compass, not along a road.
    shared: f32,
    birth: f32,
    along: f32,
    tier: f32,
}

/// Roads meet with rounded corners: so far apart they already flow together.
const ROUNDED: f32 = 1.5;
/// How far from its middle a road can still matter, in the corner between two.
const REACH: f32 = EDGE * 1.45;

/// All roads by a place, `near` it, as one surface.
fn pave(arms: &[Arm], near: &mut [Beside]) -> Option<Paved> {
    near.sort_unstable_by(|a, b| a.away.total_cmp(&b.away).then(a.arm.cmp(&b.arm)));
    let first = near.first()?;
    let mut edge = first.cover();
    for (i, a) in near.iter().enumerate() {
        for b in &near[i + 1..] {
            // (a road that runs on into the next one gets no broader there)
            let round = ROUNDED * (1.0 - a.out.dot(b.out)).clamp(0.0, 1.0);
            let part = (round - (a.cover() - b.cover()).abs()).max(0.0);
            if part > 0.0 {
                edge = edge.max(a.cover().max(b.cover()) + part * part / round * 0.25);
            }
        }
    }
    // The oldest road here was laid first: a new one that joins it does not make it fade in again.
    let oldest = near
        .iter()
        .filter(|road| road.away < EDGE)
        .min_by(|a, b| arms[a.arm].birth.total_cmp(&arms[b.arm].birth).then(a.part(arms).total_cmp(&b.part(arms))))
        .unwrap_or(first);
    let (mut tier, mut all) = (0.0, 0.0);
    for road in near.iter() {
        let weight = (road.cover() + 0.45).max(0.001).powi(2);
        tier += arms[road.arm].tier * weight;
        all += weight;
    }
    tier /= all;
    // The better road keeps its stones up to its edge, and the other begins there.
    let better = near.iter().map(|road| tier + (arms[road.arm].tier - tier) * smooth(-0.15, 0.25, road.cover()));
    let tier = better.fold(tier, f32::max);
    let second = near.get(1).map_or(f32::NEG_INFINITY, Beside::cover);
    let apart = smooth(0.6, 1.2, first.cover() - second);
    Some(Paved {
        edge: edge.min(1.0),
        uv: [0.5 + first.aside / (EDGE * 2.0), first.stones * 0.25],
        shared: 1.0 - apart,
        birth: arms[oldest.arm].birth,
        along: oldest.part(arms),
        tier,
    })
}

/// A short road of which everything lies under a better one is no road to see.
const STUB: f32 = 9.0;

fn hidden(arms: &[Arm], i: usize) -> bool {
    let arm = &arms[i];
    let mut left: Vec<Vec2> = arm
        .points
        .windows(2)
        .flat_map(|pair| (0..=4).map(|k| pair[0].lerp(pair[1], k as f32 / 4.0)))
        .collect();
    if arm.length() < STUB {
        for (j, other) in arms.iter().enumerate() {
            if j != i && (other.tier, other.length(), j) > (arm.tier, arm.length(), i) {
                left.retain(|&at| !other.passes(at, EDGE));
            }
        }
    }
    left.is_empty()
}

/// Squares of the ground that are paved together.
const BLOCK: i32 = 8;

/// All roads as one surface, on squares that fit in those of the ground: `parts` to a side of it. (Ribbons that lie over
/// each other showed every junction as a patch.)
fn build_meshes(flat: &[f32], ground: &Ground, parts: f32) -> Vec<Mesh> {
    let lines = join(parse(flat, ground.origin()));
    let nodes = junctions(&lines);
    let mut arms: Vec<Arm> = lines
        .iter()
        .filter_map(|line| {
            let points = &line.points[..];
            let ends = [points[0], points[points.len() - 1]].map(|at| nodes[&key(at)].tier);
            let tier = match line.kind {
                0 => ends[1],
                2 => (ends[0] + ends[1]) * 0.5,
                _ => line.tier,
            };
            let mut lengths = vec![0.0];
            for pair in points.windows(2) {
                lengths.push(lengths.last().unwrap() + pair[0].distance(pair[1]));
            }
            let alone = |at: Vec2| nodes[&key(at)].ends.len() < 2;
            // (a path begins at a door)
            let loose = [line.kind == 1 && alone(points[0]), line.kind < 2 && alone(points[points.len() - 1])];
            (*lengths.last().unwrap() >= 0.3).then_some(Arm { points, lengths, birth: line.birth, tier, loose })
        })
        .collect();
    let seen: Vec<bool> = (0..arms.len()).map(|i| !hidden(&arms, i)).collect();
    let mut seen = seen.into_iter();
    arms.retain(|_| seen.next().unwrap());
    let (corner, step) = ground.squares();
    let side = step / parts;
    let place = |x: i32, z: i32| corner + Vec2::new(x as f32, z as f32) * side;
    // which stretches of road matter in which block
    let mut blocks = BTreeMap::<(i32, i32), Vec<(usize, usize)>>::new();
    let wide = side * BLOCK as f32;
    for (i, arm) in arms.iter().enumerate() {
        for (k, pair) in arm.points.windows(2).enumerate() {
            let from = ((pair[0].min(pair[1]) - REACH - corner) / wide).floor().as_ivec2();
            let to = ((pair[0].max(pair[1]) + REACH - corner) / wide).floor().as_ivec2();
            for z in from.y..=to.y {
                for x in from.x..=to.x {
                    blocks.entry((x, z)).or_default().push((i, k));
                }
            }
        }
    }
    let mut batches = BTreeMap::<BatchKey, MeshBuilder>::new();
    let mut near = Vec::<Beside>::new();
    const ROW: usize = BLOCK as usize + 1;
    for ((x, z), stretches) in blocks {
        let mut paved = [None::<Paved>; ROW * ROW];
        for (i, paved) in paved.iter_mut().enumerate() {
            let at = place(x * BLOCK + (i % ROW) as i32, z * BLOCK + (i / ROW) as i32);
            near.clear();
            for &(arm, k) in &stretches {
                let (a, b) = (arms[arm].points[k], arms[arm].points[k + 1]);
                let along = b - a;
                let free = (at - a).dot(along) / along.length_squared().max(1e-9);
                let t = free.clamp(0.0, 1.0);
                let out = at - (a + along * t);
                let away = out.length();
                let last = near.last().filter(|last| last.arm == arm).map(|last| last.away);
                if away > REACH || last.is_some_and(|last| last <= away) {
                    continue;
                }
                if last.is_some() {
                    near.pop();
                }
                let (start, long) = (arms[arm].lengths[k], arms[arm].lengths[k + 1] - arms[arm].lengths[k]);
                let past = (k == 0 && free < 0.0) || (k + 2 == arms[arm].points.len() && free > 1.0);
                let across = -along.perp_dot(out);
                near.push(Beside {
                    arm,
                    away,
                    aside: if past { across / long.max(1e-6) } else { away.copysign(across) },
                    distance: start + long * t,
                    stones: start + long * if past { free } else { t },
                    out: out / away.max(1e-6),
                    narrows: arms[arm].narrows(start + long * t),
                });
            }
            *paved = pave(&arms, &mut near);
        }
        let mut built = [None::<u32>; ROW * ROW];
        let batch = batches.entry(batch_key(place(x * BLOCK + BLOCK / 2, z * BLOCK + BLOCK / 2))).or_default();
        for i in (0..ROW * ROW - ROW).filter(|i| i % ROW + 1 < ROW) {
            let corners = [i, i + 1, i + ROW + 1, i + ROW];
            if !corners.iter().any(|&k| paved[k].is_some_and(|paved| paved.edge > 0.0)) {
                continue;
            }
            // (where no road is near at all: just as far off as matters)
            let square = corners.map(|k| {
                built[k].or_else(|| {
                    let at = place(x * BLOCK + (k % ROW) as i32, z * BLOCK + (k / ROW) as i32);
                    let known = corners.iter().find_map(|&k| paved[k].filter(|paved| paved.edge > 0.0))?;
                    let here = paved[k].unwrap_or(Paved { edge: 1.0 - REACH / EDGE, ..known });
                    built[k] = Some(batch.vertex(Vec3::new(at.x, road_height(ground, at)?, at.y), &here));
                    built[k]
                })
            });
            let [Some(a), Some(b), Some(c), Some(d)] = square else { continue };
            // (cut across as the ground is)
            let [ha, hb, hc, hd] = [a, b, c, d].map(|k| batch.positions[k as usize][1]);
            batch.indices.extend(if (ha - hc).abs() <= (hb - hd).abs() { [a, d, c, a, c, b] } else { [a, d, b, b, d, c] });
        }
    }
    batches.into_values().filter_map(MeshBuilder::mesh).collect()
}

/// So many squares of paving to a side of a square of the ground: in the own village, and in the others.
const FINE: f32 = 5.0;
const COARSE: f32 = 3.0;

#[derive(Resource)]
pub struct RoadViews {
    entities: Vec<Entity>,
    material: Handle<RoadMaterial>,
    signature: (u64, u32, u32, u32),
    tick: u64,
    revision: Option<u64>,
}

pub struct PreparedRoads {
    pub meshes: Vec<Mesh>,
    signature: (u64, u32, u32, u32),
}

impl PreparedRoads {
    pub fn from_world(world: &World, ground: &Ground) -> Self {
        Self {
            meshes: build_meshes(&world.road_lines_flat(), ground, FINE),
            signature: world.road_render_revision(),
        }
    }

    pub fn spawn(
        self,
        ground: &Ground,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<RoadMaterial>,
        images: &mut Assets<Image>,
        climate: Handle<ShaderBuffer>,
    ) -> RoadViews {
        let mut views = RoadViews {
            entities: Vec::new(),
            material: materials.add(material(images, ground.origin(), climate)),
            signature: self.signature,
            tick: u64::MAX,
            revision: None,
        };
        views.update(self.meshes, commands, meshes);
        views
    }
}

/// The roads of another village, all long since laid: its clock is not the player's.
pub(crate) fn finished_meshes(world: &World, ground: &Ground) -> Vec<Mesh> {
    let mut flat = world.road_lines_flat();
    let mut at = 0;
    while at + 5 <= flat.len() {
        flat[at + 1] = LONG_AGO;
        at += 5 + 2 * flat[at + 4] as usize;
    }
    through_gates(&mut flat, &world.buildings_flat());
    build_meshes(&flat, ground, COARSE)
}

/// How far from a gate a road may end for its paving to run on through the doorway.
const GATEWAY: f32 = 14.0;
const GATEHOUSE: u8 = 22;

/// How far past the middle of a gate the paving goes where no road meets it outside.
const THRESHOLD: f32 = 4.0;

/// A road's end that no other road takes up: where it is, which way it was going, its surface.
#[derive(Clone, Copy)]
struct LooseEnd {
    at: Vec2,
    way: Vec2,
    tier: f32,
}

/// The core lays no road where a gatehouse stands, so a street stops short of it: here the
/// paving runs on through the gate, to the road's other end or to just past the doorway.
fn through_gates(flat: &mut Vec<f32>, buildings: &[f32]) {
    let gates: Vec<Vec2> = buildings
        .chunks_exact(10)
        .filter(|building| building[0] as u8 == GATEHOUSE)
        .map(|building| Vec2::new(building[2], building[3]))
        .collect();
    if gates.is_empty() {
        return;
    }
    let mut ends = BTreeMap::<PositionKey, (LooseEnd, usize)>::new();
    let mut tail = &flat[..];
    while let [kind, _, tier, _, count, points @ ..] = tail {
        let Some((samples, rest)) = points.split_at_checked((*count as usize).saturating_mul(2))
        else {
            break;
        };
        tail = rest;
        if *kind as u8 != 1 || samples.len() < 4 {
            continue;
        }
        let point = |i: usize| Vec2::new(samples[2 * i], samples[2 * i + 1]);
        let last = samples.len() / 2 - 1;
        for (end, before) in [(0, 1), (last, last - 1)] {
            let end = LooseEnd {
                at: point(end),
                way: (point(end) - point(before)).normalize_or_zero(),
                tier: *tier,
            };
            ends.entry(key(end.at)).or_insert((end, 0)).1 += 1;
        }
    }
    let loose: Vec<LooseEnd> = ends
        .into_values()
        .filter(|(end, uses)| *uses == 1 && gates.iter().any(|gate| gate.distance(end.at) < GATEWAY))
        .map(|(end, _)| end)
        .collect();
    for &gate in &gates {
        let near: Vec<_> = loose
            .iter()
            .filter(|end| end.at.distance(gate) < GATEWAY)
            .collect();
        let pair = near
            .iter()
            .enumerate()
            .flat_map(|(i, a)| near[i + 1..].iter().map(move |b| (*a, *b)))
            .filter(|(a, b)| {
                let way = (b.at - a.at).normalize_or_zero();
                (a.at - gate).dot(b.at - gate) < 0.0 && way.perp_dot(gate - a.at).abs() < 2.0
            })
            .min_by(|(a, b), (c, d)| a.at.distance(b.at).total_cmp(&c.at.distance(d.at)))
            .map(|(a, b)| (a.at, b.at, a.tier.max(b.tier)));
        let alone = || {
            near.iter()
                .filter(|end| end.way.dot((gate - end.at).normalize_or_zero()) > 0.85)
                .min_by(|a, b| a.at.distance(gate).total_cmp(&b.at.distance(gate)))
                .map(|end| {
                    let on = (gate - end.at).normalize_or_zero() * THRESHOLD;
                    (end.at, gate + on, end.tier)
                })
        };
        let Some((a, b, tier)) = pair.or_else(alone) else {
            continue;
        };
        // (a sample every two units, so that the paving lies on the ground between them)
        let steps = (a.distance(b) / 2.0).ceil().max(1.0) as usize;
        flat.extend([1.0, LONG_AGO, tier, 0.0, (steps + 1) as f32]);
        flat.extend((0..=steps).flat_map(|step| {
            let at = match step {
                0 => a,
                _ if step == steps => b,
                _ => a.lerp(b, step as f32 / steps as f32),
            };
            [at.x, at.y]
        }));
    }
}

const LONG_AGO: f32 = -1.0e6;

impl RoadViews {
    pub(crate) fn material(&self) -> Handle<RoadMaterial> {
        self.material.clone()
    }

    fn update(&mut self, next: Vec<Mesh>, commands: &mut Commands, meshes: &mut Assets<Mesh>) {
        let keep = next.len().min(self.entities.len());
        for entity in self.entities.drain(keep..) {
            commands.entity(entity).despawn();
        }
        for (i, mesh) in next.into_iter().enumerate() {
            let mesh = Mesh3d(meshes.add(mesh));
            if let Some(&entity) = self.entities.get(i) {
                commands.entity(entity).insert(mesh);
            } else {
                self.entities.push(
                    commands
                        .spawn((
                            mesh,
                            MeshMaterial3d(self.material.clone()),
                            bevy::light::NotShadowCaster,
                            Transform::IDENTITY,
                        ))
                        .id(),
                );
            }
        }
    }
}

pub fn update_roads(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    views: Option<ResMut<RoadViews>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RoadMaterial>>,
) {
    let (Some(session), Some(mut views)) = (session, views) else {
        return;
    };
    if views.revision == Some(session.revision()) {
        return;
    }
    views.revision = Some(session.revision());
    let world = session.world();
    let signature = world.road_render_revision();
    if views.signature != signature {
        let next = PreparedRoads::from_world(world, scene.ground());
        views.update(next.meshes, &mut commands, &mut meshes);
        views.signature = signature;
    }
    let tick = world.tick();
    if session.is_village()
        && views.tick != tick
        && let Some(mut material) = materials.get_mut(&views.material)
    {
        material.extension.clock.z = tick as f32;
        views.tick = tick;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn a_street_runs_on_through_a_gate_but_not_through_a_wall() {
        let street = |from: f32, to: f32| vec![1.0, 0.0, 3.0, 0.0, 2.0, from, 0.0, to, 0.0];
        let building = |kind: u8| [f32::from(kind), 1.0, 20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let laid = |kind: u8| {
            let mut flat = [street(0.0, 14.0), street(26.0, 40.0)].concat();
            through_gates(&mut flat, &building(kind));
            whole_roads(&flat, Vec2::ZERO)
        };
        assert_eq!(laid(2).len(), 2);
        let joined = laid(GATEHOUSE);
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].points.first(), Some(&Vec2::ZERO));
        assert_eq!(joined[0].points.last(), Some(&Vec2::new(40.0, 0.0)));
        // (with no road outside, the paving ends just past the doorway)
        let mut flat = street(0.0, 14.0);
        through_gates(&mut flat, &building(GATEHOUSE));
        let alone = whole_roads(&flat, Vec2::ZERO);
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].points.last(), Some(&Vec2::new(20.0 + THRESHOLD, 0.0)));
    }

    #[test]
    fn uninterrupted_roads_join_across_a_corner_and_keep_a_paving_change() {
        let line = |a, b, tier| Line {
            kind: 1,
            birth: 0.0,
            tier,
            design: 0,
            points: vec![a, b],
        };
        let corner = Vec2::new(4.0, 0.0);
        let turn = Vec2::new(8.0, 3.0);
        let roads = join(vec![
            line(Vec2::ZERO, corner, 1.0),
            line(turn, corner, 1.0),
            line(turn, Vec2::new(12.0, 4.0), 2.0),
        ]);
        assert_eq!(roads.len(), 2);
        assert_eq!(roads[0].points, [Vec2::ZERO, corner, turn]);
        assert_eq!(junctions(&roads)[&key(turn)].tier, 2.0);
    }

    #[test]
    fn road_vertices_follow_the_rendered_terrain_and_keep_transparent_verges() {
        let world = World::new(1337, 0, 0);
        let ground = Ground::new(&world, Vec2::ZERO);
        let roads = build_meshes(&[1.0, 0.0, 2.0, 0.0, 2.0, 6.0, 6.0, 18.0, 13.0], &ground, FINE);
        assert!(!roads.is_empty());
        for mesh in roads {
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("road mesh needs positions");
            };
            for &[x, y, z] in positions {
                let height = ground.height(Vec2::new(x, z)).unwrap();
                assert!((0.08..0.24).contains(&(y - height)));
            }
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("road mesh needs paving and opacity");
            };
            assert!(colors.iter().all(|color| (color[2] - 2.0).abs() < 1e-4));
            assert!(colors.iter().any(|color| color[3] <= 0.0));
            assert!(colors.iter().any(|color| color[3] > 0.7));
        }
    }

    /// What lies at a place where these roads pass, without the ground.
    fn paving(roads: &[&[Vec2]], at: Vec2) -> Option<Paved> {
        let arms: Vec<Arm> = roads
            .iter()
            .map(|points| Arm { points, lengths: vec![0.0, points[0].distance(points[1])], birth: 0.0, tier: 1.0, loose: [false; 2] })
            .collect();
        let mut near: Vec<Beside> = roads
            .iter()
            .enumerate()
            .map(|(arm, points)| {
                let along = points[1] - points[0];
                let t = ((at - points[0]).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                let out = at - (points[0] + along * t);
                let distance = t * along.length();
                Beside { arm, away: out.length(), aside: out.length(), stones: distance, distance, out: out.normalize_or_zero(), narrows: 0.0 }
            })
            .filter(|road| road.away <= REACH)
            .collect();
        pave(&arms, &mut near)
    }

    #[test]
    fn roads_flow_together_in_the_corners_and_stay_as_wide_where_they_run_on() {
        let v = Vec2::new;
        let main: &[Vec2] = &[v(-20.0, 0.0), v(20.0, 0.0)];
        let side: &[Vec2] = &[v(0.0, 0.0), v(0.0, 20.0)];
        // a rounded corner on both sides of the road that comes in
        for x in [-1.9, 1.9] {
            assert!(paving(&[main], v(x, 1.9)).is_none_or(|paved| paved.edge < 0.0));
            assert!(paving(&[main, side], v(x, 1.9)).unwrap().edge > 0.1);
        }
        // nothing sticks out on the other side of the main road, nor where one road becomes the next
        assert!(paving(&[main, side], v(0.0, -1.7)).unwrap().edge < 0.01);
        let (west, east): (&[Vec2], &[Vec2]) = (&[v(-20.0, 0.0), v(0.0, 0.0)], &[v(0.0, 0.0), v(20.0, 0.0)]);
        for x in [-1.0, -0.3, 0.0, 0.3, 1.0] {
            let paved = paving(&[west, east], v(x, 1.3)).unwrap();
            assert!((paved.edge - (1.0 - 1.3 / EDGE)).abs() < 0.12, "{x}: {}", paved.edge);
        }
        // the stones lie by the compass only where the roads meet
        assert_eq!(paving(&[main, side], v(0.3, 0.6)).unwrap().shared, 1.0);
        assert_eq!(paving(&[main, side], v(4.0, 0.0)).unwrap().shared, 0.0);
    }

    #[test]
    fn a_stub_under_a_better_road_is_not_drawn() {
        let arm = |points: &'static [Vec2], tier| Arm { points, lengths: vec![0.0, points[0].distance(points[1])], birth: 0.0, tier, loose: [false; 2] };
        const MAIN: &[Vec2] = &[Vec2::new(1.6, 23.0), Vec2::new(1.6, 35.0)];
        const STUB: &[Vec2] = &[Vec2::new(0.0, 31.0), Vec2::new(1.6, 34.5)];
        const PATH: &[Vec2] = &[Vec2::new(-4.0, 31.0), Vec2::new(1.6, 34.5)];
        let arms = [arm(MAIN, 3.0), arm(STUB, 0.0), arm(PATH, 0.0), arm(STUB, 0.0)];
        assert_eq!([0, 1, 2, 3].map(|i| hidden(&arms, i)), [false, true, false, true]);
        assert!(!hidden(&[arm(&[Vec2::ZERO, Vec2::X], 0.0)], 0));
        // (two of the same: one of them stays)
        let twins = [arm(STUB, 0.0), arm(STUB, 0.0)];
        assert_eq!([0, 1].map(|i| hidden(&twins, i)), [true, false]);
    }

    #[test]
    fn paving_does_not_lie_twice_anywhere() {
        let world = World::new(1337, 0, 0);
        let ground = Ground::new(&world, Vec2::ZERO);
        let road = |points: [f32; 4]| [vec![1.0, 0.0, 2.0, 0.0, 2.0], points.to_vec()].concat();
        let flat = [road([0.0, 0.0, 20.0, 0.0]), road([20.0, 0.0, 40.0, 3.0]), road([20.0, 0.0, 22.0, 20.0])].concat();
        let mut seen = std::collections::BTreeSet::new();
        for mesh in build_meshes(&flat, &ground, FINE) {
            let Some(VertexAttributeValues::Float32x3(at)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
            let Some(Indices::U32(indices)) = mesh.indices() else { panic!() };
            for square in indices.chunks_exact(6) {
                let middle = square.iter().map(|&i| Vec2::new(at[i as usize][0], at[i as usize][2])).sum::<Vec2>() / 6.0;
                assert!(seen.insert(((middle.x * 4.0).round() as i32, (middle.y * 4.0).round() as i32)), "twice at {middle}");
            }
        }
        assert!(seen.len() > 300, "{}", seen.len());
    }
}
