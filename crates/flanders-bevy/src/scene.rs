use std::collections::{BTreeMap, VecDeque};

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState},
    gltf::Gltf,
    prelude::*,
};
use game_core::{GATE_HALF, World, footprint_of};

use crate::{
    grass::Clearance,
    ground_material::{self, GroundMaterial, GroundSurface},
    session::Session,
    terrain::{Ground, RADIUS, refresh_foundations, update_lod},
    water::{self, WaterMaterial},
};

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, render_world).add_systems(
            Update,
            (
                refresh_foundations,
                update_lod,
                spawn_authored_buildings,
                sync_live_buildings,
                sync_connected_structures,
            )
                .chain(),
        );
    }
}

#[derive(Resource)]
pub struct Graphics {
    pub software: bool,
}

#[derive(Resource)]
pub struct WorldScene {
    ground: Ground,
    distant_ground: Option<Ground>,
    forest: Option<crate::forest::PendingForest>,
    clearance: Clearance,
    centre_height: f32,
    royal: bool,
    structures: Vec<Structure>,
    buildings: Vec<BuildingArt>,
    reference: Option<String>,
    use_models: bool,
}

pub const MODEL_LIBRARY: &str = "flanders-models.glb";

#[derive(Resource)]
pub(crate) struct PendingModels(Handle<Gltf>);

#[derive(Resource)]
pub(crate) struct ModelLibrary(pub Handle<Gltf>);

#[derive(Clone, PartialEq)]
struct BuildingArt {
    kind: u8,
    tier: u8,
    options: u32,
    variant: u8,
    damaged: bool,
    position: Vec3,
    yaw: f32,
}

impl BuildingArt {
    fn from_world(world: &World, flat: &[f32], origin: Vec2) -> Vec<Self> {
        let mut buildings = Vec::new();
        let options = world.options_flat();
        let health = world.building_health();
        for (index, b) in flat.chunks_exact(10).enumerate() {
            let (kind, tier) = (b[0] as u8, b[1] as u8);
            if matches!(kind, 2 | 21 | 22 | 24 | 32 | 33 | 34 | 37 | 38) {
                continue;
            }
            let [hp, max, burning] = health[3 * index..3 * index + 3] else {
                unreachable!("the health array has three values per building");
            };
            let variant = ((f64::from(b[2]) * 7.3 + f64::from(b[3]) * 13.1)
                .abs()
                .floor() as u64
                % 4) as u8;
            let at = Vec2::new(b[2], b[3]) - origin;
            buildings.push(Self {
                kind,
                tier,
                options: options[index],
                variant,
                damaged: burning > 0.0 || (max > 0.0 && hp < max * 0.4),
                position: Vec3::new(at.x, b[5], at.y),
                yaw: b[4] * std::f32::consts::FRAC_PI_4,
            });
        }
        buildings
    }

    fn select<'a>(&self, models: &'a Gltf) -> Option<&'a Handle<WorldAsset>> {
        let damage = u8::from(self.damaged);
        for (options, variant, damaged) in [
            (self.options, self.variant, damage),
            (self.options, self.variant, 0),
            (self.options, 0, 0),
            (0, self.variant, 0),
            (0, 0, 0),
        ] {
            let name = format!(
                "building-{}-{}-{options}-{variant}-{damaged}",
                self.kind, self.tier
            );
            if let Some(model) = models.named_scenes.get(name.as_str()) {
                return Some(model);
            }
        }
        None
    }

    fn spawn(
        &self,
        commands: &mut Commands,
        palette: &ScenePalette,
        models: Option<&Gltf>,
    ) -> Entity {
        let transform = Transform::from_translation(self.position)
            .with_rotation(Quat::from_rotation_y(self.yaw));
        if let Some(model) = models.and_then(|models| self.select(models)) {
            return commands
                .spawn((WorldAssetRoot(model.clone()), transform))
                .id();
        }
        let height = match self.kind {
            3 => 5.0 + f32::from(self.tier) * 2.0,
            15 | 17 | 26 => 5.0 + f32::from(self.tier) * 3.0,
            1 | 23 | 30 | 31 | 38 | 44 => 0.45,
            _ => 2.4 + f32::from(self.tier) * 0.9,
        };
        let width = footprint_of(self.kind, self.tier) * 1.45;
        let surface = if self.tier >= 2 {
            Surface::Stone
        } else {
            Surface::Timber
        };
        commands
            .spawn((transform, Visibility::default()))
            .with_children(|parts| {
                parts.spawn((
                    Mesh3d(palette.unit_box.clone()),
                    MeshMaterial3d(palette.surfaces[surface as usize].clone()),
                    Transform::from_xyz(0.0, (height - 0.22) * 0.5, 0.0).with_scale(Vec3::new(
                        width,
                        height + 0.22,
                        width,
                    )),
                ));
                if matches!(self.kind, 0 | 3) {
                    parts.spawn((
                        Mesh3d(palette.unit_box.clone()),
                        MeshMaterial3d(palette.surfaces[Surface::Tile as usize].clone()),
                        Transform::from_xyz(0.0, height + 0.325, 0.0).with_scale(Vec3::new(
                            width * 1.13,
                            0.65,
                            width * 1.13,
                        )),
                    ));
                }
            })
            .id()
    }
}

#[derive(Resource, Default)]
struct BuildingViews {
    // Building indices shift after demolition. Keep views attached to their site and type.
    by_location: BTreeMap<(u8, u32, u32), VecDeque<(BuildingArt, Entity)>>,
    revision: Option<u64>,
}

impl BuildingViews {
    fn update(
        &mut self,
        buildings: impl IntoIterator<Item = BuildingArt>,
        commands: &mut Commands,
        palette: &ScenePalette,
        models: Option<&Gltf>,
    ) {
        let mut previous = std::mem::take(&mut self.by_location);
        for building in buildings {
            let key = (
                building.kind,
                building.position.x.to_bits(),
                building.position.z.to_bits(),
            );
            let old = previous.get_mut(&key).and_then(VecDeque::pop_front);
            let entity = match old {
                Some((before, entity)) if before == building => entity,
                Some((_, entity)) => {
                    commands.entity(entity).despawn();
                    building.spawn(commands, palette, models)
                }
                None => building.spawn(commands, palette, models),
            };
            self.by_location
                .entry(key)
                .or_default()
                .push_back((building, entity));
        }
        for (_, entity) in previous.into_values().flatten() {
            commands.entity(entity).despawn();
        }
    }
}

#[derive(PartialEq)]
struct Structure {
    position: Vec3,
    size: Vec3,
    yaw: f32,
    pitch: f32,
    material: Surface,
}

impl Structure {
    fn new(at: Vec2, height: f32, size: Vec3, yaw: f32, material: Surface) -> Self {
        Self {
            position: Vec3::new(at.x, height + size.y * 0.5, at.y),
            size,
            yaw,
            pitch: 0.0,
            material,
        }
    }

    fn bundle(&self, palette: &ScenePalette) -> impl Bundle {
        (
            Mesh3d(palette.unit_box.clone()),
            MeshMaterial3d(palette.surfaces[self.material as usize].clone()),
            Transform::from_translation(self.position)
                .with_rotation(Quat::from_rotation_y(self.yaw) * Quat::from_rotation_z(self.pitch))
                .with_scale(self.size),
        )
    }

    fn spawn(&self, commands: &mut Commands, palette: &ScenePalette) -> Entity {
        commands.spawn(self.bundle(palette)).id()
    }
}

#[derive(Resource)]
struct StructureViews {
    structures: Vec<Structure>,
    entities: Vec<Entity>,
    revision: Option<u64>,
    state: Option<StructureState>,
}

#[derive(PartialEq)]
struct StructureState {
    buildings: u32,
    terrain: u32,
    map: u32,
    gates: Vec<u32>,
    bridges: Vec<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    Stone,
    Timber,
    Tile,
    Road,
    Defenders,
    Attackers,
}

const BRIDGE_WIDTH: [f32; 4] = [2.4, 2.8, 3.4, 4.2];

fn bridge_coordinates(span: &[f32], at: Vec2) -> Vec2 {
    let delta = at - Vec2::new(span[1], span[2]);
    let axis = Vec2::from_angle(span[3]);
    Vec2::new(delta.dot(axis), delta.dot(axis.perp()))
}

pub(crate) fn bridge_hit(span: &[f32], ray: Ray3d, origin: Vec2) -> Option<f32> {
    let length = span[4];
    if !(0.1..=RADIUS * 2.0).contains(&length) {
        return None;
    }
    let direction = *ray.direction;
    let local = bridge_coordinates(span, ray.origin.xz() + origin);
    let axis = Vec2::from_angle(span[3]);
    let u = direction.xz().dot(axis);
    let v = direction.xz().dot(axis.perp());
    let width = BRIDGE_WIDTH[(span[5] as usize).min(3)];
    let segments = (length * 0.5).ceil() as usize;
    let step = length / segments as f32;
    (0..segments)
        .filter_map(|i| {
            let start = -length * 0.5 + i as f32 * step;
            let a = bridge_deck(span, start);
            let b = bridge_deck(span, start + step);
            let slope = (b - a) / step;
            let denominator = direction.y - slope * u;
            let distance = (a + slope * (local.x - start) - ray.origin.y) / denominator;
            let along = local.x + u * distance;
            let across = local.y + v * distance;
            (distance.is_finite()
                && distance >= 0.0
                && along >= start - 0.001
                && along <= start + step + 0.001
                && across.abs() <= width * 0.5 + 0.3)
                .then_some(distance)
        })
        .min_by(f32::total_cmp)
}

fn bridge_deck(span: &[f32], distance: f32) -> f32 {
    let along = (distance + span[4] * 0.5) / span[4];
    let tier = (span[5] as usize).min(3);
    span[7]
        + (span[8] - span[7]) * along
        + 0.55
        + (std::f32::consts::PI * along).sin() * [0.0, 0.0, 0.45, 0.7][tier]
}

fn troop_ground(world: &World, bridges: &[f32], at: Vec2, elevation: f32) -> f32 {
    let ground = world.height_at(at.x, at.y) + elevation;
    bridges
        .chunks_exact(10)
        .filter_map(|span| {
            let local = bridge_coordinates(span, at);
            let width = BRIDGE_WIDTH[(span[5] as usize).min(3)];
            (span[4] > 0.0 && local.x.abs() <= span[4] * 0.5 && local.y.abs() <= width * 0.5)
                .then(|| bridge_deck(span, local.x))
        })
        .fold(ground, f32::max)
}

fn connected_structures(world: &World, origin: Vec2) -> Vec<Structure> {
    connected_structures_with_bridges(world, origin, &world.bridge_spans_flat())
}

fn connected_structures_with_bridges(
    world: &World,
    origin: Vec2,
    bridges: &[f32],
) -> Vec<Structure> {
    let mut structures = Vec::new();
    let mut add_box = |at, height, size, yaw, material| {
        structures.push(Structure::new(at - origin, height, size, yaw, material));
    };
    let walls = world.wall_geometry();
    let shut = world.gates_shut_flat();
    for run in walls.0 {
        let (a, b) = (Vec2::new(run.ax, run.ay), Vec2::new(run.bx, run.by));
        let direction = b - a;
        if direction.length_squared() < 0.02 {
            continue;
        }
        let centre = (a + b) * 0.5;
        let top = world.height_at(centre.x, centre.y) + 5.5;
        let base = world.height_at(a.x, a.y).min(world.height_at(b.x, b.y)) - 0.5;
        let kind = if run.r < 1.0 {
            Surface::Timber
        } else {
            Surface::Stone
        };
        add_box(
            centre,
            base,
            Vec3::new(direction.length(), top - base, 2.0 * run.r),
            -direction.y.atan2(direction.x),
            kind,
        );
    }
    for gate in walls.1 {
        let at = Vec2::new(gate.x, gate.y);
        let axis = Vec2::new(gate.ux, gate.uy);
        let yaw = -axis.y.atan2(axis.x);
        let pad = world.height_at(at.x, at.y);
        for side in [-1.0, 1.0] {
            let pillar = at + axis * (side * GATE_HALF);
            add_box(
                pillar,
                pad - 0.3,
                Vec3::new(2.4, 8.3, 2.8),
                yaw,
                Surface::Stone,
            );
        }
        add_box(
            at,
            pad + 5.0,
            Vec3::new(2.0 * GATE_HALF, 2.4, 2.75),
            yaw,
            Surface::Stone,
        );
        if shut.contains(&(gate.b as u32)) {
            add_box(
                at,
                pad,
                Vec3::new(2.0 * GATE_HALF - 2.2, 5.0, 0.35),
                yaw,
                Surface::Timber,
            );
        }
    }
    for r in world.roads_flat().chunks_exact(6) {
        let a = Vec2::new(r[0], r[1]);
        let b = Vec2::new(r[2], r[3]);
        let direction = b - a;
        let centre = (a + b) * 0.5;
        if direction.length_squared() < 0.01 || (centre - origin).abs().max_element() > RADIUS {
            continue;
        }
        let height = world.height_at(centre.x, centre.y);
        add_box(
            centre,
            height - 0.16,
            Vec3::new(direction.length() + 0.2, 0.3, 2.4),
            -direction.y.atan2(direction.x),
            Surface::Road,
        );
    }
    for bridge in bridges.chunks_exact(10) {
        let centre = Vec2::new(bridge[1], bridge[2]);
        if (centre - origin).abs().max_element() <= RADIUS {
            append_bridge(world, origin, bridge, &mut structures);
        }
    }
    structures
}

fn append_bridge(world: &World, origin: Vec2, span: &[f32], structures: &mut Vec<Structure>) {
    let centre = Vec2::new(span[1], span[2]);
    let axis = Vec2::from_angle(span[3]);
    let across = axis.perp();
    let length = span[4];
    if !(0.1..=RADIUS * 2.0).contains(&length) {
        return;
    }
    let tier = (span[5] as usize).min(3);
    let options = span[6] as u32;
    let (a, b) = (span[7], span[8]);
    let width = BRIDGE_WIDTH[tier];
    let stone = tier >= 2;
    let material = if stone {
        Surface::Stone
    } else {
        Surface::Timber
    };
    let half = length * 0.5;
    let deck = |s| bridge_deck(span, s);
    let mut add = |s, t, y, size: Vec3, pitch, surface| {
        let at = centre + axis * s + across * t - origin;
        let mut item = Structure::new(at, y - size.y * 0.5, size, -span[3], surface);
        item.pitch = pitch;
        structures.push(item);
    };
    let step = if stone { 1.0 } else { 0.5 };
    let mut s = -half + step * 0.5;
    while s < half {
        let thickness = if stone { 0.4 } else { 0.14 };
        add(
            s,
            0.0,
            deck(s) - thickness * 0.5,
            Vec3::new(step * 0.96, thickness, width),
            0.0,
            material,
        );
        if stone {
            add(
                s,
                0.0,
                deck(s) - 0.7,
                Vec3::new(step, 0.6, width - 0.5),
                0.0,
                material,
            );
        }
        s += step;
    }
    for side in [-1.0, 1.0] {
        let t = side * (width * 0.5 - 0.1);
        if stone {
            let mut s = -half + 0.5;
            while s < half {
                add(
                    s,
                    side * (width * 0.5 + 0.1),
                    deck(s) + 0.4,
                    Vec3::new(1.0, 0.8, 0.36),
                    0.0,
                    material,
                );
                s += 1.0;
            }
        } else {
            let mut s = -half + 0.2;
            while s <= half + 0.01 {
                add(
                    s,
                    t,
                    deck(s) + 0.55,
                    Vec3::new(0.2, 1.1, 0.2),
                    0.0,
                    material,
                );
                if s + 1.2 < half {
                    add(
                        s + 1.2,
                        t,
                        deck(s + 1.2) + 0.95,
                        Vec3::new(2.4, 0.12, 0.12),
                        0.0,
                        material,
                    );
                }
                s += 2.4;
            }
        }
    }
    let water = length - 3.2;
    if water > 7.0 {
        let sections = (water / [5.5, 6.5, 8.5, 11.0][tier]).ceil() as usize;
        for i in 1..sections {
            let s = -half + 1.6 + i as f32 * water / sections as f32;
            let at = centre + axis * s;
            let top = deck(s);
            let bed = world.height_at(at.x, at.y) - 0.3;
            let height = (top - bed).max(0.1);
            let mid = bed + height * 0.5;
            if stone {
                let pier = if tier == 3 { 2.2 } else { 1.6 };
                add(
                    s,
                    0.0,
                    mid,
                    Vec3::new(pier, height, width - 0.6),
                    0.0,
                    material,
                );
                for side in [-1.0, 1.0] {
                    add(
                        s + side * (pier * 0.5 + 0.3),
                        0.0,
                        mid,
                        Vec3::new(0.8, height, width - 1.2),
                        0.0,
                        material,
                    );
                }
            } else {
                let post = [0.32, 0.4][tier];
                for side in [-1.0, 1.0] {
                    let t = side * (width * 0.5 - [0.3, 0.2][tier]);
                    add(s, t, mid, Vec3::new(post, height, post), 0.0, material);
                    if tier == 1 {
                        add(
                            s + side * 0.5,
                            t,
                            mid,
                            Vec3::new(0.14, height * 1.04, 0.14),
                            side * 0.1,
                            material,
                        );
                    }
                }
                add(
                    s,
                    0.0,
                    top - 0.45,
                    Vec3::new(post, 0.24, width),
                    0.0,
                    material,
                );
            }
        }
    }
    for (end, bank) in [(-1.0, a), (1.0, b)] {
        let s = end * (half - 0.5);
        let h = deck(s);
        add(
            s,
            0.0,
            (bank + h - 0.1) * 0.5 - 0.3,
            Vec3::new(1.0, (h - bank + 0.6).max(0.3), width + 0.2),
            0.0,
            material,
        );
        let s = end * (half - 0.3);
        let top = deck(s);
        if options & 1 != 0 {
            for side in [-1.0, 1.0] {
                let t = side * width * 0.5;
                add(
                    s,
                    t,
                    top + 1.0,
                    Vec3::new(0.14, 2.0, 0.14),
                    0.0,
                    Surface::Timber,
                );
                add(s, t, top + 2.1, Vec3::splat(0.3), 0.0, Surface::Tile);
            }
        }
        if options & 2 != 0 {
            add(
                s,
                0.0,
                top + 1.2,
                Vec3::new(0.1, 2.4, 0.1),
                0.0,
                Surface::Timber,
            );
            add(
                s + end * 0.4,
                0.0,
                top + 2.1,
                Vec3::new(0.8, 0.5, 0.05),
                0.0,
                Surface::Attackers,
            );
        }
    }
}

impl WorldScene {
    pub fn from_world(
        world: &World,
        reference: Option<String>,
        freeze_battle: bool,
        use_models: bool,
    ) -> Self {
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let ground = Ground::new(world, origin);
        let (mut structures, buildings) = if reference.is_none() {
            (
                connected_structures(world, origin),
                BuildingArt::from_world(world, &world.buildings_flat(), origin),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        if freeze_battle && reference.is_none() {
            for pose in battle_poses(world).into_iter().flatten() {
                structures.push(Structure::new(
                    pose.position.xz() - origin,
                    pose.position.y - TROOP_SIZE.y * 0.5,
                    TROOP_SIZE,
                    pose.yaw,
                    pose.surface,
                ));
            }
        }
        Self {
            ground,
            distant_ground: None,
            forest: None,
            clearance: Clearance::new(world),
            centre_height: world.height_at(origin.x, origin.y),
            royal: !world.royal_status().is_empty(),
            structures,
            buildings,
            reference,
            use_models,
        }
    }

    pub fn centre_height(&self) -> f32 {
        self.centre_height
    }
    pub fn ground(&self) -> &Ground {
        &self.ground
    }
    pub fn extend_horizon(&mut self, world: &World) {
        let distant = self.ground.distant(world);
        if self.use_models {
            self.forest = Some(crate::forest::PendingForest::new(
                world,
                &self.ground,
                &distant,
            ));
        }
        self.distant_ground = Some(distant);
    }
    pub(crate) fn clearance(&self) -> &Clearance {
        &self.clearance
    }
    pub(crate) fn ground_mut(&mut self) -> &mut Ground {
        &mut self.ground
    }
    pub fn is_royal(&self) -> bool {
        self.royal
    }
}

pub(crate) const TROOP_SIZE: Vec3 = Vec3::new(0.65, 1.75, 0.5);

pub(crate) struct TroopPose {
    pub position: Vec3,
    pub yaw: f32,
    pub surface: Surface,
    pub side: u8,
    pub kind: u8,
}

pub(crate) fn battle_poses(world: &World) -> Vec<Option<TroopPose>> {
    battle_poses_with_bridges(world, &world.bridge_spans_flat())
}

fn battle_poses_with_bridges(world: &World, bridges: &[f32]) -> Vec<Option<TroopPose>> {
    world
        .battle_units_flat()
        .chunks_exact(14)
        .map(|u| {
            (u[6] != 0.0).then(|| TroopPose {
                position: Vec3::new(
                    u[2],
                    troop_ground(world, bridges, Vec2::new(u[2], u[3]), u[9]) + TROOP_SIZE.y * 0.5,
                    u[3],
                ),
                yaw: std::f32::consts::FRAC_PI_2 - u[8],
                side: u[0] as u8,
                kind: u[1] as u8,
                surface: if u[0] == 0.0 {
                    Surface::Defenders
                } else {
                    Surface::Attackers
                },
            })
        })
        .collect()
}

pub(crate) fn live_troop_poses(world: &World) -> Vec<Option<TroopPose>> {
    let bridges = world.bridge_spans_flat();
    let mut poses = battle_poses_with_bridges(world, &bridges);
    for (army, ally) in world.det_flat().chunks_exact(17).zip(world.det_ally_flat()) {
        if army[8] == 8.0 || poses.len() >= 900 {
            continue;
        }
        let centre = Vec2::new(army[1], army[2]);
        let heading = army[14];
        let forward = Vec2::from_angle(heading);
        let side = forward.perp();
        let counts = [army[3], army[4], army[5], army[6], army[7], army[16]];
        let total: f32 = counts.iter().sum();
        let fraction = (48.0 / total.max(1.0)).min(1.0);
        let shown = counts.map(|count| {
            if count > 0.0 {
                (count * fraction).round().max(1.0) as usize
            } else {
                0
            }
        });
        let size: usize = shown.iter().sum();
        let mut slot = 0;
        for (kind, count) in shown.into_iter().enumerate() {
            for _ in 0..count {
                let columns = (size - (slot / 6) * 6).min(6);
                let column = (slot % 6) as f32 - (columns - 1) as f32 * 0.5;
                let row = (slot / 6) as f32;
                let at = centre + side * column * 1.65 - forward * row * 1.9;
                poses.push(Some(TroopPose {
                    position: Vec3::new(
                        at.x,
                        troop_ground(world, &bridges, at, 0.0) + TROOP_SIZE.y * 0.5,
                        at.y,
                    ),
                    yaw: std::f32::consts::FRAC_PI_2 - heading,
                    surface: if ally == 0 {
                        Surface::Defenders
                    } else {
                        Surface::Attackers
                    },
                    side: u8::from(ally != 0),
                    kind: kind as u8,
                }));
                slot += 1;
            }
        }
    }
    poses
}

#[derive(Resource)]
pub(crate) struct ScenePalette {
    pub unit_box: Handle<Mesh>,
    pub surfaces: [Handle<StandardMaterial>; 6],
}

fn render_world(
    mut commands: Commands,
    mut scene: ResMut<WorldScene>,
    graphics: Res<Graphics>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut ground_materials: ResMut<Assets<GroundMaterial>>,
    mut water_materials: ResMut<Assets<WaterMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let terrain = ground_materials.add(ground_material::material(
        &mut images,
        scene.ground.origin(),
    ));
    scene
        .ground
        .spawn(&mut commands, &mut meshes, terrain.clone());
    let water = water_materials.add(water::material(scene.ground.origin()));
    let channels_in_reference = scene.reference.is_some();
    scene.ground.spawn_water(
        &mut commands,
        &mut meshes,
        water.clone(),
        channels_in_reference,
    );
    if let Some(distant) = scene.distant_ground.take() {
        distant.spawn_distant(
            &scene.ground,
            &mut commands,
            &mut meshes,
            terrain.clone(),
            water,
        );
    }
    commands.insert_resource(GroundSurface(terrain));
    let palette = [
        Color::srgb(0.53, 0.50, 0.44),
        Color::srgb(0.36, 0.26, 0.18),
        Color::srgb(0.32, 0.19, 0.15),
        Color::srgb(0.39, 0.34, 0.26),
        Color::srgb(0.87, 0.64, 0.22),
        Color::srgb(0.55, 0.13, 0.12),
    ]
    .map(|base_color| {
        materials.add(StandardMaterial {
            base_color,
            perceptual_roughness: 0.92,
            ..default()
        })
    });
    let palette = ScenePalette {
        unit_box: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        surfaces: palette,
    };
    let structures = std::mem::take(&mut scene.structures);
    let entities = structures
        .iter()
        .map(|b| b.spawn(&mut commands, &palette))
        .collect();
    commands.insert_resource(StructureViews {
        structures,
        entities,
        revision: None,
        state: None,
    });
    if let Some(path) = &scene.reference {
        commands.spawn(WorldAssetRoot(server.load(format!("{path}#Scene0"))));
    }
    let mut views = BuildingViews::default();
    if scene.use_models {
        if let Some(forest) = scene.forest.take() {
            commands.insert_resource(forest);
        }
        commands.insert_resource(PendingModels(server.load(MODEL_LIBRARY)));
    } else {
        views.update(
            scene.buildings.iter().cloned(),
            &mut commands,
            &palette,
            None,
        );
    }
    commands.insert_resource(views);
    commands.insert_resource(palette);
    commands.spawn((
        DirectionalLight {
            color: Color::linear_rgb(1.0, 0.965, 0.9),
            illuminance: 14_000.0,
            shadow_maps_enabled: !graphics.software,
            ..default()
        },
        Transform::from_xyz(
            0.0,
            52.0_f32.to_radians().sin(),
            -52.0_f32.to_radians().cos(),
        )
        .looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn spawn_authored_buildings(
    mut commands: Commands,
    pending: Option<Res<PendingModels>>,
    server: Res<AssetServer>,
    assets: Res<Assets<Gltf>>,
    scene: Res<WorldScene>,
    palette: Res<ScenePalette>,
    mut views: ResMut<BuildingViews>,
) {
    let Some(pending) = pending else { return };
    let id = pending.0.id();
    let model = match (
        server.load_state(id),
        server.recursive_dependency_load_state(id),
    ) {
        (LoadState::Loaded, RecursiveDependencyLoadState::Loaded) => assets.get(&pending.0),
        (LoadState::Failed(error), _) | (_, RecursiveDependencyLoadState::Failed(error)) => {
            warn!("Could not load {MODEL_LIBRARY}: {error}");
            None
        }
        _ => return,
    };
    if model.is_some() {
        commands.insert_resource(ModelLibrary(pending.0.clone()));
    }
    views.update(
        scene.buildings.iter().cloned(),
        &mut commands,
        &palette,
        model,
    );
    commands.remove_resource::<PendingModels>();
}

fn sync_live_buildings(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    pending: Option<Res<PendingModels>>,
    mut views: ResMut<BuildingViews>,
    assets: Res<Assets<Gltf>>,
    library: Option<Res<ModelLibrary>>,
    scene: Res<WorldScene>,
    palette: Res<ScenePalette>,
) {
    let Some(session) = session else { return };
    if pending.is_some() || views.revision == Some(session.revision()) {
        return;
    }
    let world = session.world();
    let buildings = BuildingArt::from_world(world, &world.buildings_flat(), scene.ground.origin());
    let models = library.as_ref().and_then(|library| assets.get(&library.0));
    views.update(buildings, &mut commands, &palette, models);
    views.revision = Some(session.revision());
}

fn sync_connected_structures(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut views: ResMut<StructureViews>,
    scene: Res<WorldScene>,
    palette: Res<ScenePalette>,
) {
    let Some(session) = session else { return };
    if views.revision == Some(session.revision()) {
        return;
    }
    views.revision = Some(session.revision());
    let world = session.world();
    let state = StructureState {
        buildings: world.building_count(),
        terrain: world.terrain_version(),
        map: world.map_version(),
        gates: world.gates_shut_flat(),
        bridges: world.bridge_spans_flat(),
    };
    if views.state.as_ref() == Some(&state) {
        return;
    }
    let next = connected_structures_with_bridges(world, scene.ground.origin(), &state.bridges);
    views.state = Some(state);
    if views.structures == next {
        return;
    }
    let keep = next.len().min(views.entities.len());
    for entity in views.entities.drain(keep..) {
        commands.entity(entity).despawn();
    }
    for (i, structure) in next.iter().enumerate() {
        if i >= keep {
            views
                .entities
                .push(structure.spawn(&mut commands, &palette));
        } else if structure != &views.structures[i] {
            commands
                .entity(views.entities[i])
                .insert(structure.bundle(&palette));
        }
    }
    views.structures = next;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridges_follow_both_banks_and_use_a_wider_cambered_stone_deck() {
        let world = World::new(1337, 0, 0);
        let mut span = [1.0, 20.0, 0.0, 0.0, 20.0, 0.0, 0.0, 4.0, 6.0, 5.0];
        let mut wood = Vec::new();
        append_bridge(&world, Vec2::ZERO, &span, &mut wood);
        let deck = |part: &Structure| part.position.y + part.size.y * 0.5;
        assert!((deck(&wood[0]) - 4.575).abs() < 0.0001);
        assert!((deck(&wood[39]) - 6.525).abs() < 0.0001);
        assert_eq!(wood[0].size.z, BRIDGE_WIDTH[0]);
        span[5] = 2.0;
        let mut stone = Vec::new();
        append_bridge(&world, Vec2::ZERO, &span, &mut stone);
        assert_eq!(stone[0].size.z, BRIDGE_WIDTH[2]);
        assert!((deck(&stone[20]) - 6.04861).abs() < 0.0001);
        assert!(stone.iter().all(|part| part.material == Surface::Stone));
        let ray = Ray3d::new(
            Vec3::new(0.0, 20.0, 10.0),
            Dir3::new(Vec3::new(0.0, -14.0, -10.0)).unwrap(),
        );
        assert!(bridge_hit(&span, ray, Vec2::new(20.0, 0.0)).is_some());
        let beside = Ray3d::new(ray.origin, Dir3::NEG_Y);
        assert!(bridge_hit(&span, beside, Vec2::new(20.0, 0.0)).is_none());
    }
    use game_core::world_restore;

    #[test]
    fn closing_a_stone_gate_adds_only_the_leaf_across_its_opening() {
        let origin = Vec2::new(0.0, -300.0);
        let mut world = World::new(24_718_116_680_949, 0, -300);
        world.cheat(3, 0, 0);
        world.cheat(15, 1, 0);
        assert!(world.place(2, 22, 5, 0) >= 0);
        let gate = world.place(22, 15, 5, 0);
        assert!(gate >= 0);
        let gate = gate as u32;
        assert_eq!(world.upgrade(gate), 0);
        assert_eq!(world.upgrade(gate), 0);
        let open = connected_structures(&world, origin);
        assert!(open.iter().all(|piece| piece.material != Surface::Timber));
        assert_eq!(world.gate_set(gate, true), 0);
        let closed = connected_structures(&world, origin);
        assert_eq!(closed.len(), open.len() + 1);
        let leaf = closed
            .iter()
            .find(|piece| piece.material == Surface::Timber)
            .unwrap();
        assert_eq!(leaf.position.xz(), Vec2::new(15.0, 5.0));
        assert!(
            closed
                .iter()
                .filter(|piece| piece.material != Surface::Timber)
                .eq(open.iter())
        );
    }

    #[test]
    fn royal_scene_reads_the_same_world_after_snapshot_restore() {
        let mut world = World::royal_city(1337);
        assert_eq!(world.royal_assault(&[24, 16, 20, 6, 2, 0], 1, 0), 0);
        for _ in 0..8 {
            world.royal_step();
        }
        let restored = world_restore(&world.snapshot()).unwrap();
        let scene = WorldScene::from_world(&restored, None, true, false);
        assert!(scene.is_royal());
        assert!(scene.ground.tile_count() > 1);
        assert!(
            scene
                .structures
                .iter()
                .any(|b| matches!(b.material, Surface::Stone))
        );
        for army in [Surface::Attackers, Surface::Defenders] {
            assert!(scene.structures.iter().any(|b| b.material == army));
        }
        assert_eq!(world.state_hash(), restored.state_hash());
    }
}
