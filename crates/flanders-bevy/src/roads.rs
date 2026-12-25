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
const TRANSITION: f32 = 4.5;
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

#[derive(Clone, Copy)]
struct Vertex {
    at: Vec2,
    uv: [f32; 2],
    road: [f32; 4],
}

#[derive(Default)]
struct MeshBuilder {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

fn road_height(ground: &Ground, at: Vec2) -> Option<f32> {
    let height = ground.height_afar(at)?;
    let dx = (ground.height_afar(at + Vec2::X * 0.8).unwrap_or(height) - height).abs();
    let dz = (ground.height_afar(at + Vec2::Y * 0.8).unwrap_or(height) - height).abs();
    Some(height + 0.09 + (dx.max(dz) * 0.25).min(0.14))
}

impl MeshBuilder {
    fn face<const N: usize>(&mut self, ground: &Ground, vertices: [Vertex; N]) {
        let points = vertices.map(|point| road_height(ground, point.at));
        if points.iter().any(Option::is_none) {
            return;
        }
        let first = self.positions.len() as u32;
        for (point, level) in vertices.into_iter().zip(points) {
            self.positions
                .push([point.at.x, level.unwrap(), point.at.y]);
            self.uv.push(point.uv);
            self.colors.push(point.road);
        }
        let reverse =
            (vertices[1].at - vertices[0].at).perp_dot(vertices[2].at - vertices[0].at) > 0.0;
        for i in 1..N as u32 - 1 {
            self.indices.extend(if reverse {
                [first, first + i + 1, first + i]
            } else {
                [first, first + i, first + i + 1]
            });
        }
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
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices)),
        )
    }
}

fn batch_key(at: Vec2) -> BatchKey {
    let at = (at / 64.0).floor().as_ivec2();
    (at.x, at.y)
}

fn cross_section(points: &[Vec2], i: usize) -> [Vec2; 3] {
    let at = points[i];
    let prev = points[i.saturating_sub(1)];
    let next = points[(i + 1).min(points.len() - 1)];
    let tangent = (next - prev).normalize_or_zero();
    let normal = tangent.perp();
    let a = at - prev;
    let b = next - at;
    let angle = a.normalize_or_zero().angle_to(b.normalize_or_zero());
    let mut widths = [EDGE; 2];
    if i > 0 && i + 1 < points.len() && angle.abs() > 0.001 {
        let wide = (1.0 / (0.5 * angle).cos().max(0.3)).min(1.6);
        let narrow = (0.4 * a.length().min(b.length()) / angle.sin().abs().max(0.1)).min(EDGE);
        widths = if angle > 0.0 {
            [narrow, EDGE * wide]
        } else {
            [EDGE * wide, narrow]
        };
    }
    [at + normal * widths[0], at, at - normal * widths[1]]
}

fn soften(distance: f32) -> f32 {
    let t = (1.0 - distance / TRANSITION).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn build_meshes(flat: &[f32], ground: &Ground) -> Vec<Mesh> {
    let lines = join(parse(flat, ground.origin()));
    let nodes = junctions(&lines);
    let mut batches = BTreeMap::<BatchKey, MeshBuilder>::new();
    for line in &lines {
        let points = &line.points;
        let last = points.len() - 1;
        let ends = [&nodes[&key(points[0])], &nodes[&key(points[last])]];
        let own = match line.kind {
            0 => ends[1].tier,
            2 => (ends[0].tier + ends[1].tier) * 0.5,
            _ => line.tier,
        };
        let mut lengths = vec![0.0];
        for pair in points.windows(2) {
            lengths.push(lengths.last().unwrap() + pair[0].distance(pair[1]));
        }
        let length = lengths[last];
        if length < 0.3 {
            continue;
        }
        let row = |positions: [Vec2; 3], distance: f32| -> [Vertex; 3] {
            let tier = (own
                + (ends[0].tier.max(own) - own) * soften(distance)
                + (ends[1].tier.max(own) - own) * soften(length - distance))
            .clamp(0.0, 3.0);
            std::array::from_fn(|i| Vertex {
                at: positions[i],
                uv: [i as f32 * 0.5, distance * 0.25],
                road: [
                    line.birth,
                    distance / length,
                    tier,
                    if i == 1 { 0.95 } else { 0.0 },
                ],
            })
        };
        for i in 0..last {
            let before = cross_section(points, i);
            let after = cross_section(points, i + 1);
            // Project long sections in short steps so a ribbon follows the triangles of the ground.
            let parts = ((lengths[i + 1] - lengths[i]) / 1.25).ceil().max(1.0) as usize;
            let sample = |part| {
                let t = part as f32 / parts as f32;
                row(
                    std::array::from_fn(|k| before[k].lerp(after[k], t)),
                    lengths[i] + (lengths[i + 1] - lengths[i]) * t,
                )
            };
            for part in 0..parts {
                let (a, b) = (sample(part), sample(part + 1));
                let at = (a[1].at + b[1].at) * 0.5;
                let batch = batches.entry(batch_key(at)).or_default();
                for k in 0..2 {
                    batch.face(ground, [a[k], a[k + 1], b[k + 1], b[k]]);
                }
            }
        }
        // Round off an isolated endpoint. Junction disks are emitted once for each shared node.
        for (index, node) in [(0, ends[0]), (last, ends[1])] {
            if node.ends.len() == 1 {
                disc(
                    &mut batches,
                    ground,
                    points[index],
                    line.birth,
                    index as f32 / last as f32,
                    own,
                );
            }
        }
    }
    for node in nodes.values().filter(|node| node.ends.len() > 1) {
        let (index, end) = node.ends[0];
        let line = &lines[index];
        let at = if end {
            *line.points.last().unwrap()
        } else {
            line.points[0]
        };
        let born = node
            .ends
            .iter()
            .map(|(i, _)| lines[*i].birth)
            .fold(f32::NEG_INFINITY, f32::max);
        disc(&mut batches, ground, at, born, 0.5, node.tier);
    }
    batches
        .into_values()
        .filter_map(MeshBuilder::mesh)
        .collect()
}

fn disc(
    batches: &mut BTreeMap<BatchKey, MeshBuilder>,
    ground: &Ground,
    at: Vec2,
    birth: f32,
    along: f32,
    tier: f32,
) {
    let batch = batches.entry(batch_key(at)).or_default();
    let make = |offset: Vec2, opacity| Vertex {
        at: at + offset,
        uv: (Vec2::splat(0.5) + offset / (EDGE * 2.0)).to_array(),
        road: [birth, along, tier, opacity],
    };
    let corner = |i| {
        make(
            Vec2::from_angle(std::f32::consts::TAU * i as f32 / 10.0) * EDGE,
            0.0,
        )
    };
    for i in 0..10 {
        batch.face(ground, [make(Vec2::ZERO, 0.95), corner(i), corner(i + 1)]);
    }
}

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
            meshes: build_meshes(&world.road_lines_flat(), ground),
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
    build_meshes(&flat, ground)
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
        let roads = build_meshes(&[1.0, 0.0, 2.0, 0.0, 2.0, 6.0, 6.0, 18.0, 13.0], &ground);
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
            assert!(colors.iter().all(|color| color[2] == 2.0));
            assert!(colors.iter().any(|color| color[3] == 0.0));
            assert!(colors.iter().any(|color| color[3] > 0.9));
        }
    }
}
