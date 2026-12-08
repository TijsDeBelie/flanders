use std::collections::BTreeMap;

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::render_resource::PrimitiveTopology,
};
use game_core::World;

use crate::{
    atmosphere::SceneMotion,
    building_surfaces::{self, BuildingMaterial},
    scene::WorldScene,
    session::Session,
    terrain::{Ground, GroundHeightChange},
};

const TILE: f32 = 128.0;
const STONE: usize = 0;
const CLAY: usize = 1;
const WET_CLAY: usize = 2;
const IRON: usize = 3;
const GOLD: usize = 4;
const TRACK: usize = 5;
const SURFACES: usize = 6;
const ROCK_COLORS: [u32; 4] = [0xa5a29b, 0xb9663a, 0x6d6560, 0x7c7770];
const WORKED: f32 = 0.72;
type Tile = (i32, i32);

pub(crate) struct DepositPlugin;

impl Plugin for DepositPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, refresh.after(crate::terrain::refresh_foundations));
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Work {
    at: Vec2,
    inward: Vec2,
}

#[derive(Clone, Copy, PartialEq)]
struct Deposit {
    index: usize,
    kind: usize,
    at: Vec2,
    scale: f32,
    dormant: bool,
    work: Option<Work>,
}

fn deposit_scale(remaining: f32, capacity: f32, dormant: bool) -> f32 {
    let fraction = (remaining / capacity).clamp(0.0, 1.0);
    if dormant {
        0.45 + 0.15 * (fraction / 0.15).min(1.0)
    } else {
        0.55 + 0.45 * fraction
    }
}

#[derive(PartialEq)]
pub(crate) struct DepositLayout {
    tiles: BTreeMap<Tile, Vec<Deposit>>,
    terrain_version: u32,
}

impl DepositLayout {
    pub(crate) fn from_world(world: &World) -> Self {
        Self::from_rows(
            &world.deposits_flat(),
            &world.deposits_asleep(),
            &world.buildings_flat(),
            world.terrain_version(),
        )
    }

    fn from_rows(flat: &[f32], asleep: &[u8], buildings: &[f32], terrain_version: u32) -> Self {
        let mut deposits: Vec<_> = flat
            .chunks_exact(5)
            .enumerate()
            .filter_map(|(index, row)| {
                let kind = row[0] as usize;
                if row[4] <= 0.0 || kind >= ROCK_COLORS.len() {
                    return None;
                }
                let dormant = asleep.get(index) == Some(&1);
                Some(Deposit {
                    index,
                    kind,
                    at: Vec2::new(row[1], row[2]),
                    scale: deposit_scale(row[3], row[4], dormant),
                    dormant,
                    work: None,
                })
            })
            .collect();
        for row in buildings.chunks_exact(10) {
            let kind = match row[0] as u8 {
                6 => 0,
                7 => 1,
                9 => 2,
                10 => 3,
                _ => continue,
            };
            let at = Vec2::new(row[2], row[3]);
            let nearest = deposits
                .iter_mut()
                .filter(|deposit| deposit.kind == kind)
                .filter_map(|deposit| {
                    let distance = deposit.at.distance_squared(at);
                    (distance < 100.0).then_some((distance, deposit))
                })
                .min_by(|(a, _), (b, _)| a.total_cmp(b));
            if let Some((_, deposit)) = nearest {
                let a = (row[4] as u8 & 7) as f32 * std::f32::consts::FRAC_PI_4;
                deposit.work = Some(Work {
                    at,
                    inward: Vec2::new(-a.sin(), -a.cos()),
                });
            }
        }
        let mut tiles = BTreeMap::<_, Vec<_>>::new();
        for deposit in deposits {
            let at = (deposit.at / TILE).floor().as_ivec2();
            tiles.entry((at.x, at.y)).or_default().push(deposit);
        }
        Self {
            tiles,
            terrain_version,
        }
    }

    pub(crate) fn spawn(
        self,
        ground: &Ground,
        distant: Option<&Ground>,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        standard: &mut Assets<StandardMaterial>,
        weathered: &mut Assets<BuildingMaterial>,
        motion: &SceneMotion,
    ) {
        let origin = ground.origin();
        let levels = |point: Vec2| {
            let at = point - origin;
            ground
                .height(at)
                .or_else(|| distant.and_then(|grid| grid.height(at)))
        };
        let mut views = DepositViews {
            layout: self,
            meshes: BTreeMap::new(),
            palette: Palette::new(standard, weathered, origin, motion),
            shapes: Shapes::new(),
            revision: None,
        };
        for (&tile, deposits) in &views.layout.tiles {
            let batch = meshes_for(deposits, &views.shapes, origin, &levels);
            let mut entities = [None; SURFACES];
            views
                .palette
                .replace(&mut entities, batch, commands, meshes);
            views.meshes.insert(tile, entities);
        }
        commands.insert_resource(views);
    }
}

#[derive(Resource)]
struct DepositViews {
    layout: DepositLayout,
    meshes: BTreeMap<Tile, [Option<Entity>; SURFACES]>,
    palette: Palette,
    shapes: Shapes,
    revision: Option<u64>,
}

fn refresh(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    views: Option<ResMut<DepositViews>>,
    scene: Res<WorldScene>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut changes: MessageReader<GroundHeightChange>,
) {
    let (Some(session), Some(mut views)) = (session, views) else {
        return;
    };
    let edits = changes.read().fold(None::<(Vec2, Vec2)>, |range, edit| {
        Some(range.map_or((edit.lower, edit.upper), |(lower, upper)| {
            (lower.min(edit.lower), upper.max(edit.upper))
        }))
    });
    let revision = session.revision();
    if views.revision == Some(revision) && edits.is_none() {
        return;
    }
    views.revision = Some(revision);
    let world = session.world();
    let next = DepositLayout::from_world(world);
    if next == views.layout && edits.is_none() {
        return;
    }
    let ground = scene.ground();
    let origin = ground.origin();
    let height = |point: Vec2| {
        ground
            .height(point - origin)
            .or_else(|| Some(world.height_at(point.x, point.y)))
    };
    let terrain_changed = next.terrain_version != views.layout.terrain_version;
    let previous = std::mem::replace(&mut views.layout, next);
    let DepositViews {
        layout,
        meshes: batches,
        palette,
        shapes,
        ..
    } = &mut *views;
    batches.retain(|tile, entities| {
        if layout.tiles.contains_key(tile) {
            return true;
        }
        for entity in entities.iter().flatten() {
            commands.entity(*entity).despawn();
        }
        false
    });
    for (&tile, deposits) in &layout.tiles {
        let changed_height = edits.map_or(terrain_changed, |(lower, upper)| {
            // Rocks and worked hills can extend into the next tile.
            let start = Vec2::new(tile.0 as f32, tile.1 as f32) * TILE;
            let pad = Vec2::splat(24.0);
            lower.cmple(start + Vec2::splat(TILE) + pad).all() && upper.cmpge(start - pad).all()
        });
        if !changed_height && previous.tiles.get(&tile) == Some(deposits) {
            continue;
        }
        let batch = meshes_for(deposits, shapes, origin, &height);
        palette.replace(
            batches.entry(tile).or_default(),
            batch,
            &mut commands,
            &mut meshes,
        );
    }
}

struct Palette {
    rock: Handle<BuildingMaterial>,
    clay: Handle<BuildingMaterial>,
    details: [Handle<StandardMaterial>; 4],
}

impl Palette {
    fn new(
        standard: &mut Assets<StandardMaterial>,
        seasonal: &mut Assets<BuildingMaterial>,
        origin: Vec2,
        motion: &SceneMotion,
    ) -> Self {
        let [rock, clay] = [1.0, 0.7].map(|perceptual_roughness| {
            seasonal.add(building_surfaces::material(
                StandardMaterial {
                    perceptual_roughness,
                    ..default()
                },
                origin,
                motion,
            ))
        });
        let details = [
            StandardMaterial {
                perceptual_roughness: 0.25,
                ..default()
            },
            StandardMaterial {
                perceptual_roughness: 0.6,
                metallic: 0.3,
                ..default()
            },
            StandardMaterial {
                perceptual_roughness: 0.25,
                metallic: 0.9,
                emissive: LinearRgba::rgb(0.9 * color(0x9a6a00).x, 0.9 * color(0x9a6a00).y, 0.0),
                ..default()
            },
            StandardMaterial {
                perceptual_roughness: 1.0,
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
        ]
        .map(|material| standard.add(material));
        Self {
            rock,
            clay,
            details,
        }
    }

    fn replace(
        &self,
        entities: &mut [Option<Entity>; SURFACES],
        batches: [Geometry; SURFACES],
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
    ) {
        for (surface, (geometry, entity)) in batches.into_iter().zip(entities).enumerate() {
            let Some(mesh) = geometry.mesh() else {
                if let Some(existing) = entity.take() {
                    commands.entity(existing).despawn();
                }
                continue;
            };
            let mesh = Mesh3d(meshes.add(mesh));
            if let Some(existing) = *entity {
                commands.entity(existing).insert(mesh);
                continue;
            }
            let mut added = commands.spawn((mesh, Transform::IDENTITY));
            if surface <= CLAY {
                let material = if surface == STONE {
                    &self.rock
                } else {
                    &self.clay
                };
                added.insert(MeshMaterial3d(material.clone()));
            } else {
                added.insert((
                    MeshMaterial3d(self.details[surface - WET_CLAY].clone()),
                    NotShadowCaster,
                    NotShadowReceiver,
                ));
            }
            *entity = Some(added.id());
        }
    }
}

fn color(rgb: u32) -> Vec3 {
    let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

fn random(seed: f64) -> f32 {
    let x = (seed * 127.1 + 311.7).sin() * 43_758.5453;
    (x - x.floor()) as f32
}

struct Shapes {
    rocks: [[Vec3; 20]; 12],
    ore: [Vec3; 6],
}

impl Shapes {
    fn new() -> Self {
        let phi = 1.618_034;
        let r = 1.0 / phi;
        // A unit dodecahedron, cut into triangles to match the browser's rock.
        let points = [
            [-1., -1., -1.],
            [-1., -1., 1.],
            [-1., 1., -1.],
            [-1., 1., 1.],
            [1., -1., -1.],
            [1., -1., 1.],
            [1., 1., -1.],
            [1., 1., 1.],
            [0., -r, -phi],
            [0., -r, phi],
            [0., r, -phi],
            [0., r, phi],
            [-r, -phi, 0.],
            [-r, phi, 0.],
            [r, -phi, 0.],
            [r, phi, 0.],
            [-phi, 0., -r],
            [phi, 0., -r],
            [-phi, 0., r],
            [phi, 0., r],
        ]
        .map(|point| Vec3::from_array(point).normalize());
        Self {
            rocks: std::array::from_fn(|variant| {
                points.map(|p| {
                    let key = f64::from(p.dot(Vec3::new(10.0, 7.0, 13.0)));
                    let amplitude =
                        0.75 + 0.5 * random((9001 + variant * 37) as f64 + (key + 0.5).floor());
                    p * Vec3::new(1.0, 0.75, 1.0) * amplitude
                })
            }),
            ore: [
                Vec3::X,
                Vec3::NEG_X,
                Vec3::Y,
                Vec3::NEG_Y,
                Vec3::Z,
                Vec3::NEG_Z,
            ],
        }
    }
}

const ROCK_FACES: [[usize; 5]; 12] = [
    [3, 11, 7, 15, 13],
    [7, 19, 17, 6, 15],
    [17, 4, 8, 10, 6],
    [8, 0, 16, 2, 10],
    [0, 12, 1, 18, 16],
    [6, 10, 2, 13, 15],
    [2, 16, 18, 3, 13],
    [18, 1, 9, 11, 3],
    [4, 14, 12, 0, 8],
    [11, 9, 5, 19, 7],
    [19, 5, 14, 4, 17],
    [1, 12, 14, 5, 9],
];
const ORE_FACES: [[usize; 3]; 8] = [
    [0, 2, 4],
    [0, 4, 3],
    [0, 3, 5],
    [0, 5, 2],
    [1, 2, 5],
    [1, 5, 3],
    [1, 3, 4],
    [1, 4, 2],
];

#[derive(Default)]
struct Geometry {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Geometry {
    fn triangle(&mut self, vertices: [Vec3; 3], color: Vec4) {
        let [a, b, c] = vertices;
        let normal = (b - a).cross(c - a).normalize_or_zero();
        if normal == Vec3::ZERO {
            return;
        }
        self.positions
            .extend(vertices.map(|point| point.to_array()));
        self.normals.extend([normal.to_array(); 3]);
        self.colors.extend([color.to_array(); 3]);
    }

    fn mesh(self) -> Option<Mesh> {
        (!self.positions.is_empty()).then(|| {
            Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::RENDER_WORLD,
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
        })
    }
}

fn meshes_for(
    deposits: &[Deposit],
    shapes: &Shapes,
    origin: Vec2,
    height: &impl Fn(Vec2) -> Option<f32>,
) -> [Geometry; SURFACES] {
    let mut batches: [Geometry; SURFACES] = std::array::from_fn(|_| Geometry::default());
    for deposit in deposits {
        let Some(ground) = height(deposit.at).filter(|&level| level >= 0.3) else {
            continue;
        };
        let sample = |point| height(point).unwrap_or(ground);
        deposit.rocks(shapes, origin, &sample, &mut batches);
        if let Some(work) = deposit.work {
            work.track(deposit.kind, origin, &sample, &mut batches[TRACK]);
            if deposit.kind != 1 {
                work.hill(deposit, origin, &sample, &mut batches[STONE]);
            }
        }
    }
    batches
}

impl Deposit {
    fn rocks(
        &self,
        shapes: &Shapes,
        origin: Vec2,
        height: &impl Fn(Vec2) -> f32,
        batches: &mut [Geometry; SURFACES],
    ) {
        let seed = self.index * 5;
        let clay = self.kind == 1;
        let count = if clay { 8 } else { 6 };
        for k in 0..count {
            let noise = |n| random(n as f64);
            let pit = clay && k == 0;
            let (size, angle, reach, proportions, surface) = if pit {
                (
                    2.3,
                    noise(seed) * TAU_APPROX,
                    0.0,
                    Vec3::new(2.3, 0.1, 2.3),
                    WET_CLAY,
                )
            } else if clay {
                let size = 0.55 + noise(seed * 3 + k) * 0.5;
                (
                    size,
                    (k - 1) as f32 / 7.0 * TAU_APPROX + noise(seed + k) * 0.4,
                    2.4 + noise(seed + k * 11) * 0.7,
                    Vec3::new(1.5, 0.5, 1.1) * size,
                    CLAY,
                )
            } else {
                let size = 0.9 + noise(seed * 3 + k) * 1.4;
                let reach = if k == 0 {
                    0.0
                } else {
                    1.3 + noise(seed + k * 11) * 1.6
                };
                (
                    size,
                    noise(seed + k * 7) * TAU_APPROX,
                    reach,
                    Vec3::splat(size),
                    STONE,
                )
            };
            let at = self.at + Vec2::from_angle(angle) * reach * self.scale;
            let dimensions = proportions * self.scale;
            if self
                .work
                .is_some_and(|work| work.buries(self.kind, at, dimensions.x))
            {
                continue;
            }
            let offset = dimensions.x * 0.6;
            let seat = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                .map(|direction| height(at + direction * offset))
                .into_iter()
                .fold(f32::INFINITY, f32::min);
            let altitude = seat + (0.35 * proportions.y - 0.2) * self.scale;
            let tint = if self.dormant {
                color(0x8a8782)
            } else {
                let raw = if pit {
                    0x6e3b22
                } else {
                    ROCK_COLORS[self.kind]
                };
                let worked = self
                    .work
                    .is_some_and(|work| at.distance(work.at + work.inward * 2.0) < 3.4);
                color(raw) * if worked { WORKED } else { 1.0 }
            };
            let position = in_scene(at, altitude, origin);
            let orientation = Quat::from_rotation_y(angle);
            let rock = shapes.rocks[(seed + k) % shapes.rocks.len()]
                .map(|point| position + orientation * (point * dimensions));
            for face in ROCK_FACES {
                for j in 1..4 {
                    batches[surface].triangle(
                        [rock[face[0]], rock[face[j]], rock[face[j + 1]]],
                        tint.extend(1.0),
                    );
                }
            }
            if self.kind >= 2 && !self.dormant {
                for chip in 0..3 {
                    let scale = (0.28 + noise(seed + k + chip) * 0.2) * self.scale;
                    let a = angle + (chip as f32 - 1.0) * 0.6;
                    let centre = at + Vec2::from_angle(a) * size * 0.7 * self.scale;
                    let pos = in_scene(
                        centre,
                        altitude + (0.2 + chip as f32 * 0.18) * self.scale,
                        origin,
                    );
                    let rotation = Quat::from_euler(
                        EulerRot::XYZ,
                        noise(chip) * 3.0,
                        noise(chip + 3) * 3.0,
                        0.0,
                    );
                    let points = shapes.ore.map(|p| pos + rotation * (p * scale));
                    let (surface, rgb) = if self.kind == 2 {
                        (IRON, 0xa8482a)
                    } else {
                        (GOLD, 0xffd23a)
                    };
                    for face in ORE_FACES {
                        batches[surface]
                            .triangle(face.map(|index| points[index]), color(rgb).extend(1.0));
                    }
                }
            }
        }
    }
}

// The browser's layout uses 6.28, including when a ring closes.
const TAU_APPROX: f32 = 628.0 / 100.0;

fn in_scene(at: Vec2, altitude: f32, origin: Vec2) -> Vec3 {
    let point = at - origin;
    Vec3::new(point.x, altitude, point.y)
}

impl Work {
    fn face(self, kind: usize) -> Vec2 {
        self.at + self.inward * if kind == 0 { 3.3 } else { 2.05 }
    }

    fn buries(self, kind: usize, rock: Vec2, radius: f32) -> bool {
        if kind == 1 {
            return false;
        }
        let from_face = rock - self.face(kind);
        let width = if kind == 0 { 5.2 } else { 4.6 };
        let lip = if kind == 0 { 1.2 } else { 0.5 };
        from_face.dot(self.inward) - radius * 0.6 < lip
            && from_face.perp_dot(self.inward).abs() < width * 0.8
    }

    fn track(self, kind: usize, origin: Vec2, height: &impl Fn(Vec2) -> f32, batch: &mut Geometry) {
        let centre = self.at
            + self.inward
                * match kind {
                    0 => 0.0,
                    1 => 2.4,
                    _ => 0.5,
                };
        let vertex = |at| in_scene(at, height(at) + 0.07, origin);
        let middle = vertex(centre);
        let across = self.inward.perp();
        let radii = if kind == 1 {
            Vec2::new(1.35, 0.8)
        } else {
            Vec2::ONE
        } * 2.7;
        let edge = |i| {
            let at = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 20.0) * radii;
            vertex(centre + across * at.x + self.inward * at.y)
        };
        let tint = color(0x4a3f33).extend(0.88);
        for i in 0..20 {
            batch.triangle([middle, edge(i), edge(i + 1)], tint);
        }
    }

    fn hill(
        self,
        deposit: &Deposit,
        origin: Vec2,
        height: &impl Fn(Vec2) -> f32,
        batch: &mut Geometry,
    ) {
        let kind = deposit.kind;
        let quarry = kind == 0;
        let front = self.face(kind);
        let depth = ((deposit.at - front).dot(self.inward) + 4.2).max(5.0);
        let across = self.inward.perp();
        let (width, rise) = if quarry { (5.2, 3.7) } else { (4.6, 4.3) };
        let mut rows = if quarry {
            vec![
                (0.0, -1.0),
                (0.0, 1.0 / 3.0),
                (1.0, 1.0 / 3.0),
                (1.0, 2.0 / 3.0),
                (2.0, 2.0 / 3.0),
                (2.0, 1.0),
                (2.8, 1.0),
            ]
        } else {
            vec![(0.0, -1.0), (0.0, 0.92), (0.7, 0.96), (1.4, 1.0)]
        };
        let top = rows.last().unwrap().0;
        rows.extend((1..=5).map(|k| {
            let fraction = k as f32 / 5.0;
            (
                top + (depth - top) * fraction,
                0.5 + 0.5 * (fraction * std::f32::consts::PI).cos(),
            )
        }));
        let seed = deposit.index * 31;
        let noise = |n: usize| random((seed + n) as f64) - 0.5;
        let row_count = rows.len();
        const CELLS: usize = 14;
        const STRIDE: usize = CELLS + 1;
        let vertices: Vec<_> = rows
            .into_iter()
            .enumerate()
            .flat_map(|(row, (u0, share))| {
                (0..=CELLS).map(move |col| {
                    let edge = col as f32 / CELLS as f32 * 2.0 - 1.0;
                    let v = edge * width;
                    let back = if quarry { 0.7 } else { 1.1 } * edge * edge;
                    let mut u = back + u0 * (depth - back) / depth;
                    let mut across_at = v;
                    let trim = row == row_count - 1 || col == 0 || col == CELLS;
                    let inner = row > 1 && !trim;
                    if inner {
                        across_at += noise(row * 17 + col) * 0.5;
                        if row > if quarry { 6 } else { 3 } {
                            u += noise(row * 5 + col * 3) * 0.6;
                        }
                    }
                    let at = front + self.inward * u + across * across_at;
                    let ragged = if trim {
                        -0.35
                    } else if inner {
                        noise(row * 7 + col * 11) * 0.5
                    } else {
                        0.0
                    };
                    let hill = if share < 0.0 {
                        -0.35
                    } else {
                        (rise * share * (1.0 - edge * edge).max(0.0).powf(0.7) + ragged).max(-0.35)
                    };
                    in_scene(at, height(at) + hill, origin)
                })
            })
            .collect();

        let (rock, cut) = match kind {
            0 => (0x9b978f, 0xc4baa2),
            3 => (0x8a857d, 0x8a8378),
            _ => (0x746c65, 0x766c63),
        };
        let (rock, cut, turf) = (color(rock), color(cut), color(0x5d7436));
        let ore = color(if kind == 3 { 0xc9a02c } else { 0x8e4a2b });
        let mut face = 0;
        for row in 0..row_count - 1 {
            for col in 0..CELLS {
                let a = row * STRIDE + col;
                for winding in [[a, a + 1, a + STRIDE], [a + 1, a + STRIDE + 1, a + STRIDE]] {
                    let [a, b, c] = winding.map(|i| vertices[i]);
                    let normal = (b - a).cross(c - a).normalize_or_zero();
                    let n = random(seed as f64 + f64::from(face) * 0.37);
                    face += 3;
                    let above = (a.y + b.y + c.y) / 3.0 - height(a.xz() + origin);
                    let tint = if normal.y < 0.55 {
                        cut.lerp(ore, if !quarry && n < 0.16 { 0.75 } else { 0.0 })
                    } else if quarry && normal.y > 0.9 && above < rise * 0.9 {
                        color(0xa8a090)
                    } else if normal.y > 0.8 && above > 0.6 {
                        turf.lerp(rock, n * 0.35)
                    } else {
                        rock.lerp(turf, n * 0.3)
                    };
                    batch.triangle([a, b, c], (tint * (0.92 + n * 0.16)).extend(1.0));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deposit_art_follows_dormancy_depletion_and_removal() {
        let flat = [
            0., 0., 0., 50., 100., 2., 40., 0., 0., 100., 3., 80., 0., 100., 100., 1., 120., 0.,
            0., 0.,
        ];
        let layout = DepositLayout::from_rows(&flat, &[0, 1, 0, 0], &[], 0);
        let deposits = &layout.tiles[&(0, 0)];
        assert_eq!(deposits.len(), 3);
        assert_eq!(deposits[0].scale, 0.775);
        assert_eq!(deposits[1].scale, 0.45);
        let batches = meshes_for(deposits, &Shapes::new(), Vec2::ZERO, &|_| Some(1.0));
        assert!(batches[IRON].positions.is_empty());
        assert_eq!(batches[GOLD].positions.len(), 6 * 3 * 8 * 3);
        let submerged = meshes_for(deposits, &Shapes::new(), Vec2::ZERO, &|_| Some(0.25));
        assert!(submerged.iter().all(|batch| batch.positions.is_empty()));
    }

    #[test]
    fn worked_deposit_has_a_terrain_following_face_and_clear_door() {
        let layout = DepositLayout::from_rows(
            &[0., 0., -5., 100., 100.],
            &[0],
            &[6., 1., 0., 0., 0., 3., 0., 0., 0., 0.],
            0,
        );
        let deposit = layout.tiles[&(0, -1)][0];
        let work = deposit.work.unwrap();
        assert!(work.buries(0, Vec2::new(0.0, -2.0), 1.0));
        assert!(!work.buries(0, Vec2::new(0.0, -8.0), 1.0));
        let mut face = Geometry::default();
        work.hill(&deposit, Vec2::ZERO, &|at| 3.0 + at.y * 0.1, &mut face);
        assert!(face.positions.iter().any(|point| point[1] > 4.0));
        assert!(face.normals.iter().any(|normal| normal[1] > 0.9));
        assert!(face.normals.iter().any(|normal| normal[2] > 0.9));
    }
}
