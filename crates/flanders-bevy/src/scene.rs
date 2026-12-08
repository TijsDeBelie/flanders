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
            if matches!(kind, 2 | 21 | 22 | 24 | 32 | 33 | 34 | 37) {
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
        let exact = format!(
            "building-{}-{}-{}-{}-{}",
            self.kind,
            self.tier,
            self.options,
            self.variant,
            u8::from(self.damaged),
        );
        models.named_scenes.get(exact.as_str()).or_else(|| {
            let default = format!("building-{}-{}-0-0-0", self.kind, self.tier);
            models.named_scenes.get(default.as_str())
        })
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
    material: Surface,
}

impl Structure {
    fn new(at: Vec2, height: f32, size: Vec3, yaw: f32, material: Surface) -> Self {
        Self {
            position: Vec3::new(at.x, height + size.y * 0.5, at.y),
            size,
            yaw,
            material,
        }
    }

    fn bundle(&self, palette: &ScenePalette) -> impl Bundle {
        (
            Mesh3d(palette.unit_box.clone()),
            MeshMaterial3d(palette.surfaces[self.material as usize].clone()),
            Transform::from_translation(self.position)
                .with_rotation(Quat::from_rotation_y(self.yaw))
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
    state: Option<(u32, u32, u32, Vec<u32>)>,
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

fn connected_structures(world: &World, origin: Vec2) -> Vec<Structure> {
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
    structures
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
    world
        .battle_units_flat()
        .chunks_exact(14)
        .map(|u| {
            (u[6] != 0.0).then(|| TroopPose {
                position: Vec3::new(
                    u[2],
                    world.height_at(u[2], u[3]) + u[9] + TROOP_SIZE.y * 0.5,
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
    let mut poses = battle_poses(world);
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
                        world.height_at(at.x, at.y) + TROOP_SIZE.y * 0.5,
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
    let state = (
        world.building_count(),
        world.terrain_version(),
        world.map_version(),
        world.gates_shut_flat(),
    );
    if views.state.as_ref() == Some(&state) {
        return;
    }
    views.state = Some(state);
    let next = connected_structures(world, scene.ground.origin());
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
