use std::collections::BTreeMap;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::VisibilityRange,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::render_resource::PrimitiveTopology,
};
use game_core::World;

use crate::{
    atmosphere::SceneMotion,
    barriers::{Barriers, Standing},
    building_surfaces::{self, BuildingMaterial},
    scene::WorldScene,
    session::Session,
    terrain::{Ground, GroundHeightChange},
};

const TILE: f32 = 128.0;
/// From how far off the middle of a tile its rocks have a lighter shape, and how close two corners are to become one in it,
/// in metres. On foot the land is in view up to the horizon: the rocks out there were a third of all triangles.
const FAR: [(f32, f32); 2] = [(190.0, 0.45), (450.0, 1.2)];
/// The rocks of a tile are there in full while the camera is this near to its middle, and gone again when it is farther off
/// than the other, in metres. (They show up to `FAR` from their own middle, which is somewhere in the tile.) All rocks of
/// the land in full were a quarter of all shapes on the graphics card.
const NEAR: (f32, f32) = (310.0, 350.0);
const STONE: usize = 0;
const CLAY: usize = 1;
const WET_CLAY: usize = 2;
const IRON: usize = 3;
const GOLD: usize = 4;
const TRACK: usize = 5;
const SURFACES: usize = 6;
const ROCK_COLORS: [u32; 4] = [0xa5a29b, 0xb9663a, 0x6d6560, 0x7c7770];
const WORKED: f32 = 0.72;
/// No rock, hill or track of a deposit lies farther from its middle than this.
const REACH: f32 = 30.0;
type Tile = (i32, i32);

pub(crate) struct DepositPlugin;

impl Plugin for DepositPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (refresh.after(crate::terrain::refresh_foundations), approach).chain());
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

    /// What of the deposits stands in the way of somebody on foot.
    fn stands(&self, origin: Vec2) -> Barriers {
        let mut solid = Barriers::default();
        self.tiles.values().flatten().for_each(|deposit| deposit.stands(origin, &mut solid));
        solid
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
            near: BTreeMap::new(),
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

/// The rocks and mine hills that belong to the land of this village, seen from `origin`.
pub(crate) fn solid(world: &World, origin: Vec2) -> Barriers {
    DepositLayout::from_world(world).stands(origin)
}

/// What a tile has of stone and of clay.
type Rocks = [Option<Entity>; WET_CLAY];

#[derive(Resource)]
struct DepositViews {
    layout: DepositLayout,
    meshes: BTreeMap<Tile, [Option<Entity>; SURFACES]>,
    /// The rocks in full.
    near: BTreeMap<Tile, Rocks>,
    palette: Palette,
    shapes: Shapes,
    revision: Option<u64>,
}

fn refresh(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    views: Option<ResMut<DepositViews>>,
    scene: Res<WorldScene>,
    mut standing: ResMut<Standing>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut changes: MessageReader<GroundHeightChange>,
) {
    let (Some(session), Some(mut views)) = (session, views) else {
        return;
    };
    let edits: Vec<(Vec2, Vec2)> = changes.read().map(|edit| (edit.lower, edit.upper)).collect();
    let revision = session.revision();
    if views.revision == Some(revision) && edits.is_empty() {
        return;
    }
    let first = views.revision.replace(revision).is_none();
    let world = session.world();
    let next = DepositLayout::from_world(world);
    if first || next != views.layout {
        standing.rocks = next.stands(scene.ground().origin());
        standing.changes += 1;
    }
    if next == views.layout && edits.is_empty() {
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
        near: full,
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
        // Rocks and worked hills can extend into the next tile.
        let near = |&(lower, upper): &(Vec2, Vec2)| {
            deposits.iter().any(|deposit| {
                let (at, reach) = (deposit.at, Vec2::splat(REACH));
                lower.cmple(at + reach).all() && upper.cmpge(at - reach).all()
            })
        };
        let changed_height = edits.is_empty() && terrain_changed || edits.iter().any(near);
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
        if let Some(rocks) = full.get_mut(&tile) {
            take_away(rocks, &mut commands);
            *rocks = palette.full(meshes_for(deposits, shapes, origin, &height), &mut commands, &mut meshes);
        }
    }
}

fn take_away(rocks: &mut Rocks, commands: &mut Commands) {
    for rock in rocks.iter_mut().filter_map(Option::take) {
        commands.entity(rock).despawn();
    }
}

/// Makes the rocks near the camera in full, the nearest tile first, and lets go of those left behind.
fn approach(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    views: Option<ResMut<DepositViews>>,
    opening: Option<Res<crate::opening::Opening>>,
    scene: Res<WorldScene>,
    cameras: Query<&Transform, With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (Some(mut views), Ok(camera)) = (views, cameras.single()) else {
        return;
    };
    let ground = scene.ground();
    let origin = ground.origin();
    let height = |point: Vec2| {
        let world = || session.as_ref().map(|session| session.world().height_at(point.x, point.y));
        ground.height(point - origin).or_else(world)
    };
    let eye = camera.translation;
    let DepositViews { layout, near, palette, shapes, .. } = &mut *views;
    near.retain(|tile, rocks| {
        let stays = layout.tiles.contains_key(tile) && away(*tile, origin, eye) < NEAR.1;
        if !stays {
            take_away(rocks, &mut commands);
        }
        stays
    });
    let a_frame = if opening.is_some_and(|opening| opening.covers()) { 8 } else { 1 };
    for _ in 0..a_frame {
        let next = layout
            .tiles
            .iter()
            .filter(|(tile, _)| !near.contains_key(tile))
            .map(|(tile, deposits)| (away(*tile, origin, eye), tile, deposits))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, &tile, deposits)) = next.filter(|(away, ..)| *away < NEAR.0) else { break };
        near.insert(tile, palette.full(meshes_for(deposits, shapes, origin, &height), &mut commands, &mut meshes));
    }
}

/// How far the eye is from the middle of a tile. (No ground is higher than sixty metres.)
fn away((x, z): Tile, origin: Vec2, eye: Vec3) -> f32 {
    let middle = (Vec2::new(x as f32, z as f32) + 0.5) * TILE - origin;
    Vec2::new(middle.distance(eye.xz()), (eye.y - 60.0).max(0.0)).length()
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
            let mut show = |mesh| Mesh3d(meshes.add(crate::mesh_memory::compact(mesh)));
            if surface < WET_CLAY {
                // (in full they are made when somebody comes near)
                let ends = [FAR[1].0, 100_000.0];
                let further = FAR.into_iter().zip(ends).filter_map(|((from, reach), to)| {
                    let mesh = crate::building_lod::coarser(&mesh, reach)?;
                    Some((show(mesh), MeshMaterial3d(self.rock(surface)), between(from, to), NotShadowCaster))
                });
                let further: Vec<_> = further.collect();
                if let Some(existing) = entity.take() {
                    commands.entity(existing).despawn();
                }
                let mut tile = commands.spawn((Transform::IDENTITY, Visibility::Inherited));
                tile.with_children(|tile| {
                    for shape in further {
                        tile.spawn(shape);
                    }
                });
                *entity = Some(tile.id());
                continue;
            }
            let mesh = show(mesh);
            if let Some(existing) = *entity {
                commands.entity(existing).insert(mesh);
                continue;
            }
            let material = MeshMaterial3d(self.details[surface - WET_CLAY].clone());
            *entity = Some(commands.spawn((mesh, material, Transform::IDENTITY, NotShadowCaster, NotShadowReceiver)).id());
        }
    }

    fn rock(&self, surface: usize) -> Handle<BuildingMaterial> {
        if surface == STONE { self.rock.clone() } else { self.clay.clone() }
    }

    /// The rocks of a tile as they are nearby.
    fn full(&self, batches: [Geometry; SURFACES], commands: &mut Commands, meshes: &mut Assets<Mesh>) -> Rocks {
        let mut batches = batches.into_iter();
        std::array::from_fn(|surface| {
            let mesh = batches.next()?.mesh()?;
            let shape = Mesh3d(meshes.add(crate::mesh_memory::compact(mesh)));
            let rock = MeshMaterial3d(self.rock(surface));
            Some(commands.spawn((shape, rock, between(0.0, FAR[0].0), Transform::IDENTITY)).id())
        })
    }
}

/// Seen from this far to that far.
fn between(from: f32, to: f32) -> VisibilityRange {
    VisibilityRange { start_margin: from..from, end_margin: to..to, use_aabb: true }
}

fn color(rgb: u32) -> Vec3 {
    let c = Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8).to_linear();
    Vec3::new(c.red, c.green, c.blue)
}

fn random(seed: f64) -> f32 {
    let x = (seed * 127.1 + 311.7).sin() * 43_758.5453;
    (x - x.floor()) as f32
}

/// The points of one boulder, about one across from its middle.
type Boulder = Vec<Vec3>;

struct Shapes {
    rocks: [Boulder; 12],
    rubble: [Boulder; 6],
    ore: [Vec3; 6],
    faces: Vec<[usize; 3]>,
    rubble_faces: Vec<[usize; 3]>,
}

/// A ball of triangles: an icosahedron with every edge cut in `cuts`.
fn ball(cuts: u32) -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let mesh = Sphere::new(1.0).mesh().ico(cuts - 1).expect("a small ball");
    let points: Vec<Vec3> = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .and_then(|values| values.as_float3())
        .expect("a ball has points")
        .iter()
        .map(|&point| Vec3::from_array(point))
        .collect();
    // (the ball has a seam where its texture ends; for a stone the two sides are one point)
    let first = |at: Vec3| points.iter().position(|p| p.distance_squared(at) < 1e-6);
    let same: Vec<usize> = points.iter().map(|&p| first(p).unwrap_or(0)).collect();
    let corners: Vec<usize> = mesh
        .indices()
        .map(|indices| indices.iter().map(|index| same[index]).collect())
        .unwrap_or_default();
    let faces = corners.as_chunks::<3>().0.to_vec();
    (points, faces)
}

/// A weathered boulder: a ball with flat sides broken off, their edges only a little worn.
fn boulder(ball: &[Vec3], variant: usize) -> Boulder {
    let noise = |n: usize| random((9001 + variant * 137 + n * 11) as f64);
    let sides: [(Vec3, f32); 10] = std::array::from_fn(|side| {
        // (spread over the ball, then pushed about, so that no big part is left round)
        let up = 1.0 - (side as f32 + 0.5) / 10.0 * 2.0;
        let turn = side as f32 * 2.399 + noise(side) * 1.1;
        let flat = Vec2::from_angle(turn) * (1.0 - up * up).max(0.0).sqrt();
        let lean = Vec3::new(noise(side + 20), noise(side + 40), noise(side + 60)) - 0.5;
        let normal = (Vec3::new(flat.x, up, flat.y) + lean * 0.7).normalize();
        (normal, 0.58 + noise(side + 80) * 0.36)
    });
    ball.iter()
        .map(|&point| {
            // The nearest side cuts the point off; near an edge two sides share the work.
            const WORN: f32 = 46.0;
            let near: f32 = sides
                .iter()
                .map(|&(normal, away)| (WORN * point.dot(normal).max(0.0) / away).exp())
                .sum();
            let out = (WORN / near.ln()).min(1.3) * 1.1;
            let pitted = 1.0 + ((point * 11.0 + variant as f32).sin().element_sum()) * 0.02;
            point * Vec3::new(1.0, 0.75, 1.0) * out * pitted
        })
        .collect()
}

impl Shapes {
    fn new() -> Self {
        // (there are thousands of these in a realm)
        let (large, faces) = ball(3);
        let (small, rubble_faces) = ball(1);
        Self {
            rocks: std::array::from_fn(|variant| boulder(&large, variant)),
            rubble: std::array::from_fn(|variant| boulder(&small, variant + 50)),
            ore: [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z],
            faces,
            rubble_faces,
        }
    }
}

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

    /// A stone: rounded where it is worn, sharp where a side broke off, darker towards the ground.
    fn stone(&mut self, points: &[Vec3], faces: &[[usize; 3]], tint: Vec3, floor: f32, high: f32) {
        let mut round = vec![Vec3::ZERO; points.len()];
        for face in faces {
            let [a, b, c] = face.map(|index| points[index]);
            let normal = (b - a).cross(c - a);
            for &index in face {
                round[index] += normal;
            }
        }
        for face in faces {
            let [a, b, c] = face.map(|index| points[index]);
            let flat = (b - a).cross(c - a).normalize_or_zero();
            if flat == Vec3::ZERO {
                continue;
            }
            for &index in face {
                let point = points[index];
                let normal = (round[index].normalize_or(flat) * 0.3 + flat * 0.7).normalize();
                let grain = 0.94 + 0.12 * random(f64::from((point.x * 3.0).floor() + point.z));
                let shade = 0.58 + 0.42 * ((point.y - floor) / (high * 0.6)).clamp(0.0, 1.0);
                self.positions.push(point.to_array());
                self.normals.push(normal.to_array());
                self.colors.push((tint * grain * shade).extend(1.0).to_array());
            }
        }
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

/// A boulder of a deposit, or the pit in the middle of the clay.
struct Lies {
    pit: bool,
    size: f32,
    angle: f32,
    at: Vec2,
    proportions: Vec3,
    surface: usize,
}

impl Deposit {
    fn count(&self) -> usize {
        if self.kind == 1 { 8 } else { 6 }
    }

    /// Where the boulder with this number lies, unless a hill lies over it.
    fn lies(&self, k: usize) -> Option<Lies> {
        let seed = self.index * 5;
        let noise = |n| random(n as f64);
        let clay = self.kind == 1;
        let pit = clay && k == 0;
        let (size, angle, reach, proportions, surface) = if pit {
            (2.3, noise(seed) * TAU_APPROX, 0.0, Vec3::new(2.3, 0.1, 2.3), WET_CLAY)
        } else if clay {
            let size = 0.55 + noise(seed * 3 + k) * 0.5;
            let angle = (k - 1) as f32 / 7.0 * TAU_APPROX + noise(seed + k) * 0.4;
            (size, angle, 2.4 + noise(seed + k * 11) * 0.7, Vec3::new(1.5, 0.5, 1.1) * size, CLAY)
        } else {
            let size = 0.9 + noise(seed * 3 + k) * 1.4;
            let reach = if k == 0 { 0.0 } else { 1.3 + noise(seed + k * 11) * 1.6 };
            (size, noise(seed + k * 7) * TAU_APPROX, reach, Vec3::splat(size), STONE)
        };
        let at = self.at + Vec2::from_angle(angle) * reach * self.scale;
        let buried = self.work.is_some_and(|work| work.buries(self.kind, at, proportions.x * self.scale));
        (!buried).then_some(Lies { pit, size, angle, at, proportions, surface })
    }

    /// What of it stands in the way of somebody on foot.
    fn stands(&self, origin: Vec2, solid: &mut Barriers) {
        for rock in (0..self.count()).filter_map(|k| self.lies(k)) {
            let half = rock.proportions * self.scale;
            // (one steps over a lump that comes no higher than the knee)
            if !rock.pit && half.y > 0.42 {
                solid.round(rock.at - origin, half.x.min(half.z) * 0.82);
            }
        }
        if let Some(work) = self.work.filter(|_| self.kind != 1) {
            let (front, depth) = work.lies(self);
            let half = Vec2::new(work.width(self.kind) * 0.86, depth * 0.4);
            let turn = (-work.inward.x).atan2(-work.inward.y);
            solid.block_of(front + work.inward * (half.y + 0.35) - origin, turn, half);
        }
    }

    fn rocks(
        &self,
        shapes: &Shapes,
        origin: Vec2,
        height: &impl Fn(Vec2) -> f32,
        batches: &mut [Geometry; SURFACES],
    ) {
        let seed = self.index * 5;
        for k in 0..self.count() {
            let noise = |n| random(n as f64);
            let Some(Lies { pit, size, angle, at, proportions, surface }) = self.lies(k) else { continue };
            let dimensions = proportions * self.scale;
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
            let rock: Vec<Vec3> = shapes.rocks[(seed + k) % shapes.rocks.len()]
                .iter()
                .map(|&point| position + orientation * (point * dimensions))
                .collect();
            if pit {
                for face in &shapes.faces {
                    batches[surface].triangle(face.map(|index| rock[index]), tint.extend(1.0));
                }
                continue;
            }
            batches[surface].stone(&rock, &shapes.faces, tint, seat, dimensions.y);
            // Broken pieces lie at the foot of the boulder.
            let away = angle + 1.9 + noise(seed + k * 5) * 1.3;
            let at = at + Vec2::from_angle(away) * dimensions.x * 1.15;
            let bit = (0.16 + noise(seed * 7 + k) * 0.2) * self.scale;
            let buried = self.work.is_some_and(|work| work.buries(self.kind, at, bit));
            if !buried {
                let level = height(at);
                let position = in_scene(at, level + bit * 0.18, origin);
                let piece: Vec<Vec3> = shapes.rubble[(seed + k * 5) % shapes.rubble.len()]
                    .iter()
                    .map(|&point| position + orientation * (point * bit))
                    .collect();
                batches[surface].stone(&piece, &shapes.rubble_faces, tint, level, bit);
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

    fn width(self, kind: usize) -> f32 {
        if kind == 0 { 5.2 } else { 4.6 }
    }

    /// Where the foot of its hill is, and how far back it goes.
    fn lies(self, deposit: &Deposit) -> (Vec2, f32) {
        let front = self.face(deposit.kind);
        (front, ((deposit.at - front).dot(self.inward) + 4.2).max(5.0))
    }

    fn buries(self, kind: usize, rock: Vec2, radius: f32) -> bool {
        if kind == 1 {
            return false;
        }
        let from_face = rock - self.face(kind);
        let width = self.width(kind);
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
        let (front, depth) = self.lies(deposit);
        let across = self.inward.perp();
        let (width, rise) = (self.width(kind), if quarry { 3.7 } else { 4.3 });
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
            0 => (0x8d8a82, 0xa89e88),
            3 => (0x827d75, 0x857e73),
            _ => (0x6f6862, 0x71685f),
        };
        let (rock, cut, turf) = (color(rock), color(cut), color(0x566b35));
        let ore = color(if kind == 3 { 0xc9a02c } else { 0x8e4a2b });
        let faces: Vec<[usize; 3]> = (0..row_count - 1)
            .flat_map(|row| (0..CELLS).map(move |col| row * STRIDE + col))
            .flat_map(|a| [[a, a + 1, a + STRIDE], [a + 1, a + STRIDE + 1, a + STRIDE]])
            .collect();
        let mut leans = vec![Vec3::ZERO; vertices.len()];
        for face in &faces {
            let [a, b, c] = face.map(|i| vertices[i]);
            for &i in face {
                leans[i] += (b - a).cross(c - a);
            }
        }
        let leans: Vec<Vec3> = leans.into_iter().map(|lean| lean.normalize_or(Vec3::Y)).collect();
        // Every large face is cut in smaller ones, which stick out or lie back a little.
        const CUTS: usize = 3;
        for face in faces {
            let corners = face.map(|i| vertices[i]);
            let around = face.map(|i| leans[i]);
            let above = corners.map(|at| at.y - height(at.xz() + origin)).iter().sum::<f32>() / 3.0;
            let mix = |three: [Vec3; 3], [i, j]: [usize; 2]| {
                let (u, v) = (i as f32 / CUTS as f32, j as f32 / CUTS as f32);
                three[0] * (1.0 - u - v) + three[1] * u + three[2] * v
            };
            let point = |at: [usize; 2]| {
                let base = mix(corners, at);
                base + mix(around, at).normalize_or(Vec3::Y) * roughness(base) * 0.6
            };
            let paint = |at: Vec3, normal: Vec3| {
                let smooth = |v: f32, low: f32, high: f32| {
                    let t = ((v - low) / (high - low)).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                };
                let n = roughness(at * 0.7 + 40.0) + 0.5;
                let steep = 1.0 - smooth(normal.y, 0.45, 0.75);
                let layers = 0.9 + 0.1 * (at.y * 4.2 + n * 4.0).sin();
                let vein = if quarry { 0.0 } else { smooth(n, 0.6, 0.68) * steep * 0.75 };
                let worked = quarry && above < rise * 0.9;
                let moss = if worked { 0.0 } else { smooth(normal.y, 0.6, 0.92) * smooth(n, 0.32, 0.6) * 0.85 };
                let stone = (rock.lerp(cut, steep) * layers).lerp(ore, vein);
                stone.lerp(turf, moss) * (0.88 + 0.24 * n)
            };
            for i in 0..CUTS {
                for j in 0..CUTS - i {
                    let up = [[i, j], [i + 1, j], [i, j + 1]];
                    let down = [[i + 1, j], [i + 1, j + 1], [i, j + 1]];
                    for small in [Some(up), (i + j + 1 < CUTS).then_some(down)].into_iter().flatten() {
                        let [a, b, c] = small.map(point);
                        let flat = (b - a).cross(c - a).normalize_or_zero();
                        if flat == Vec3::ZERO {
                            continue;
                        }
                        for (at, place) in [a, b, c].into_iter().zip(small) {
                            let normal = (flat * 0.6 + mix(around, place).normalize_or(flat) * 0.4).normalize_or(flat);
                            batch.positions.push(at.to_array());
                            batch.normals.push(normal.to_array());
                            batch.colors.push(paint(at, normal).extend(1.0).to_array());
                        }
                    }
                }
            }
        }
    }
}

/// How far rough stone sticks out here, from -0.5 to 0.5: the same for two faces that meet.
fn roughness(at: Vec3) -> f32 {
    let noise = |at: Vec3| {
        let cell = at.floor();
        let t = at - cell;
        let t = t * t * (Vec3::splat(3.0) - 2.0 * t);
        let corner = |x: f32, y: f32, z: f32| {
            let corner = cell + Vec3::new(x, y, z);
            random(f64::from(corner.x * 157.0 + corner.y * 311.0 + corner.z * 73.0))
        };
        let along = |y, z| corner(0.0, y, z).lerp(corner(1.0, y, z), t.x);
        let level = |z| along(0.0, z).lerp(along(1.0, z), t.y);
        level(0.0).lerp(level(1.0), t.z) - 0.5
    };
    noise(at * 1.2) * 0.7 + noise(at * 3.4) * 0.3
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
    fn boulders_are_closed_and_face_outwards() {
        let shapes = Shapes::new();
        for rock in &shapes.rocks {
            assert!(rock.iter().all(|point| (0.38..1.6).contains(&point.length())), "{rock:?}");
            for face in &shapes.faces {
                let [a, b, c] = face.map(|index| rock[index]);
                assert!((b - a).cross(c - a).dot(a + b + c) > 0.0);
            }
        }
        // (every edge is shared by two faces, so there is no hole or seam)
        let mut edges = BTreeMap::new();
        for face in &shapes.faces {
            for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                *edges.entry((face[from], face[to])).or_insert(0) += 1;
            }
        }
        assert!(edges.iter().all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1)));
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

    #[test]
    fn rocks_far_off_are_lighter_but_do_not_vanish() {
        let layout = DepositLayout::from_rows(
            &[0., 0., -5., 100., 100.],
            &[0],
            &[6., 1., 0., 0., 0., 3., 0., 0., 0., 0.],
            0,
        );
        let [stone, ..] = meshes_for(&layout.tiles[&(0, -1)], &Shapes::new(), Vec2::ZERO, &|at| Some(3.0 + at.y * 0.1));
        let full = stone.mesh().unwrap();
        let measure = |mesh: &Mesh| {
            let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            let (low, high) = points.iter().map(|at| Vec3::from(*at)).fold((Vec3::MAX, Vec3::MIN), |(low, high), at| (low.min(at), high.max(at)));
            (mesh.indices().map_or(points.len(), |indices| indices.len()) / 3, high - low)
        };
        let (mut before, size) = measure(&full);
        for (from, reach) in FAR {
            let (triangles, now) = measure(&crate::building_lod::coarser(&full, reach).expect("nothing left"));
            println!("{from} m: {triangles} of {before} triangles, {now:.1} of {size:.1}");
            assert!(triangles * 3 < before * 2, "{from} m: {triangles} of {before}");
            assert!((now - size).abs().max_element() < reach * 1.5, "{from} m: {now} for {size}");
            before = triangles;
        }
    }
}
