use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState},
    gltf::{Gltf, GltfMaterial},
    prelude::*,
};
use game_core::{World, footprint_of};

#[path = "lands.rs"]
pub(crate) mod lands;

use crate::{
    graphics::Quality,
    grass::Clearance,
    ground_material::{self, GroundMaterial},
    roads::{self, PreparedRoads, RoadMaterial},
    session::Session,
    terrain::{FARTHEST, Ground, RADIUS, preview_pad, refresh_foundations, update_lod},
    walls::{self, WallViews},
    water::{self, WaterMaterial},
};

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<crate::terrain::GroundHeightChange>()
            .add_systems(Startup, render_world)
            .add_systems(
                Update,
                (
                    refresh_foundations,
                    update_lod,
                    preview_pad,
                    crate::terrain::cast_shadows,
                    add_code_models,
                    load_native_buildings,
                    spawn_authored_buildings,
                    walls::update,
                    sync_live_buildings,
                    update_building_detail,
                    make_way,
                    sync_connected_structures,
                    roads::update_roads,
                )
                    .chain(),
            );
    }
}

#[derive(Resource)]
pub struct Graphics {
    pub software: bool,
    pub full_building_detail: bool,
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
    fortifications: Option<(walls::Layout, walls::WallGeometry)>,
    roads: Option<PreparedRoads>,
    deposits: Option<crate::deposits::DepositLayout>,
    ships: Option<crate::ships::PendingShips>,
    harbor: Option<crate::harbor::HarborLayout>,
    buildings: Vec<BuildingArt>,
    reference: Option<String>,
    use_models: bool,
}

pub const MODEL_LIBRARY: &str = "flanders-models.glb";
pub(crate) const NATIVE_BUILDINGS: &str = "flanders-buildings.glb";

#[derive(Resource)]
pub(crate) struct PendingModels(Handle<Gltf>);

#[derive(Resource)]
pub(crate) struct PendingNativeBuildings(Handle<Gltf>);

#[derive(Resource)]
pub(crate) struct ModelLibrary(pub Handle<Gltf>);

#[derive(Resource)]
pub(crate) struct NativeBuildingLibrary(pub Handle<Gltf>);

#[derive(Clone, Copy, Default)]
struct BuildingLibraries<'a> {
    browser: Option<&'a Gltf>,
    native: Option<&'a Gltf>,
    quality: Quality,
}

#[derive(Clone, PartialEq)]
struct BuildingArt {
    kind: u8,
    tier: u8,
    options: u32,
    variant: u8,
    damaged: bool,
    damage_stage: u8,
    burning: bool,
    charred: bool,
    age: u8,
    occupied: bool,
    stores: u8,
    work: Option<crate::building_work::WorkArt>,
    simple_scaffold: bool,
    icy_eaves: bool,
    joined: bool,
    position: Vec3,
    yaw: f32,
    /// How far the floor of a house at the water is above it.
    clearance: f32,
}

#[derive(Component)]
struct BuildingDetail {
    /// Where the building is. (What was bought for it hangs from it, so its own place tells nothing.)
    at: Vec3,
    full: Handle<WorldAsset>,
    reduced: Handle<WorldAsset>,
    native: Option<NativeBuildingArt>,
    switch_distance: f32,
}

struct NativeBuildingArt {
    dense: Handle<WorldAsset>,
    medium: Handle<WorldAsset>,
}

impl NativeBuildingArt {
    /// Both levels of one model.
    fn named(models: &Gltf, name: &str) -> Option<Self> {
        let level = |level: u8| models.named_scenes.get(format!("{name}-kit-{level}").as_str()).cloned();
        Some(Self { dense: level(0)?, medium: level(1)? })
    }
}

impl BuildingDetail {
    fn use_reduced(&self, distance_squared: f32, was_reduced: bool) -> bool {
        let boundary = self.switch_distance + if was_reduced { -12.0 } else { 12.0 };
        distance_squared > boundary * boundary
    }

    fn select(
        &self,
        quality: Quality,
        distance_squared: f32,
        full_detail: bool,
        current: &Handle<WorldAsset>,
    ) -> &Handle<WorldAsset> {
        // The native buildings have designs of their own, so the browser's far-away versions would
        // change a building's looks as the camera draws back: these stay as they are.
        if let Some(NativeBuildingArt { dense, medium }) = &self.native
            && quality != Quality::Low
        {
            let near: f32 = if quality == Quality::Ultra {
                135.0
            } else {
                92.0
            };
            let boundary = near + if *current == *dense { 9.0 } else { -9.0 };
            return if quality != Quality::Medium
                && (full_detail || distance_squared < boundary * boundary)
            {
                dense
            } else {
                medium
            };
        }
        if !full_detail && self.use_reduced(distance_squared, *current == self.reduced) {
            &self.reduced
        } else {
            &self.full
        }
    }
}

fn update_building_detail(
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    quality: Res<Quality>,
    camera: Single<&Transform, With<Camera3d>>,
    mut models: Query<(&BuildingDetail, &mut WorldAssetRoot)>,
    refined: Query<(), Changed<BuildingDetail>>,
    mut previous: Local<Option<Vec3>>,
) {
    if !quality.is_changed()
        && !options.is_changed()
        && refined.is_empty()
        && previous.is_some_and(|at| at.distance_squared(camera.translation) < 4.0)
    {
        return;
    }
    *previous = Some(camera.translation);
    for (detail, mut root) in &mut models {
        let distance = detail.at.distance_squared(camera.translation);
        let next = detail.select(
            options.resolve(
                *quality,
                &graphics,
                crate::renderer_options::Group::Textures,
            ),
            distance,
            graphics.full_building_detail,
            &root.0,
        );
        if root.0 != *next {
            root.0 = next.clone();
        }
    }
}

/// The extras a building shows, by option bit.
#[derive(Component)]
struct Extras(u32);

/// Hides the parts of a building that an extra takes the place of, such as the roof of a tower under its spire: the
/// models have them as `native-until:BIT`.
fn make_way(
    mut commands: Commands,
    named: Query<(Entity, &Name), Added<Name>>,
    parents: Query<&ChildOf>,
    buildings: Query<&Extras>,
) {
    for (entity, name) in &named {
        let Some(bit) = name.as_str().strip_prefix("native-until:").and_then(|bit| bit.parse::<u8>().ok()) else {
            continue;
        };
        let shown = parents.iter_ancestors(entity).find_map(|parent| buildings.get(parent).ok());
        if shown.is_some_and(|extras| extras.0 & (1 << bit) != 0) {
            commands.entity(entity).insert(Visibility::Hidden);
        }
    }
}

/// The extra that looks different beside another one, by kind and option bit: the banner of a tower with a spire. Such
/// a look is a model of its own (tools/assets/src/render/extras.ts `DEPENDS`).
const BESIDE: (u8, u8, u8) = (3, 0, 2);

impl BuildingArt {
    fn from_world(
        world: &World,
        flat: &[f32],
        origin: Vec2,
        joined_towers: Option<&BTreeSet<usize>>,
    ) -> Vec<Self> {
        let mut buildings = Vec::new();
        let options = world.options_flat();
        let health = world.building_health();
        let births = world.birth_flat();
        let stocks = world.stocks();
        for (index, b) in flat.chunks_exact(10).enumerate() {
            let (raw_kind, tier) = (b[0] as u8, b[1] as u8);
            let kind = if raw_kind == game_core::SITE {
                world.planned_kind(index as u32).unwrap_or(raw_kind)
            } else {
                raw_kind
            };
            if matches!(kind, 2 | 21 | 22 | 24 | 32 | 33 | 34 | 37 | 38) || (kind == 15 && world.is_great_place()) {
                continue; // (cathedral.rs, great_harbour.rs, thieves_den.rs and mercenary_fort.rs draw what stands there)
            }
            let [hp, max, burning] = health[3 * index..3 * index + 3] else {
                unreachable!("the health array has three values per building");
            };
            let variant = ((f64::from(b[2]) * 7.3 + f64::from(b[3]) * 13.1)
                .abs()
                .floor() as u64
                % 4) as u8;
            let at = Vec2::new(b[2], b[3]) - origin;
            let damage_stage = if max > 0.0 {
                [0.75, 0.50, 0.25]
                    .into_iter()
                    .filter(|share| hp < max * share)
                    .count() as u8
            } else {
                0
            };
            let work = match world.construction_status(index as u32).as_slice() {
                &[_, tier, done, total, _] => {
                    Some(crate::building_work::WorkArt::new(tier, done, total))
                }
                _ => None,
            };
            buildings.push(Self {
                kind,
                tier,
                options: options[index],
                variant,
                damaged: burning > 0.0 || (max > 0.0 && hp < max * 0.4),
                damage_stage,
                burning: burning > 0.0,
                charred: burning > 0.0,
                age: ((world.tick().saturating_sub(u64::from(births[index]))) / 1200).min(3) as u8,
                occupied: b[8] + b[9] > 0.0,
                stores: if matches!(kind, 15 | 25 | 28 | 35) {
                    ((stocks[0] + stocks[1]) / 28).clamp(0, 4) as u8
                } else {
                    0
                },
                work,
                simple_scaffold: false,
                icy_eaves: kind == 0 && crate::atmosphere::snow(world.tick()) > 0.4,
                joined: raw_kind != game_core::SITE
                    && joined_towers.is_some_and(|towers| towers.contains(&index)),
                position: Vec3::new(at.x, b[5], at.y),
                yaw: b[4] * std::f32::consts::FRAC_PI_4,
                clearance: crate::moving_parts::clearance(world, kind, [b[2], b[3], b[5]], b[4] as u8),
            });
        }
        buildings
    }

    fn select(&self, models: &Gltf) -> Option<(Handle<WorldAsset>, Option<Handle<WorldAsset>>)> {
        let damage = u8::from(self.damaged);
        let variants = [
            (self.options, self.variant, damage),
            (self.options, self.variant, 0),
            (self.options, 0, 0),
            (0, self.variant, 0),
            (0, 0, 0),
        ];
        let styles: &[_] = if self.joined { &["-wall", ""] } else { &[""] };
        for style in styles {
            for (options, variant, damaged) in variants {
                let name = format!(
                    "building-{}-{}-{options}-{variant}-{damaged}{style}",
                    self.kind, self.tier
                );
                if let Some(model) = models.named_scenes.get(name.as_str()) {
                    let reduced = models
                        .named_scenes
                        .get(format!("{name}-lod").as_str())
                        .cloned();
                    return Some((model.clone(), reduced));
                }
            }
        }
        None
    }

    fn select_native(&self, models: &Gltf) -> Option<NativeBuildingArt> {
        let damage = u8::from(self.damaged);
        let style = if self.joined { "-wall" } else { "" };
        // (the building is whole in the models: its material shows the damage)
        [(self.options, damage), (self.options, 0), (0, damage), (0, 0)]
            .into_iter()
            .flat_map(|(options, damage)| [(options, damage, self.variant), (options, damage, 0)])
            .find_map(|(options, damage, variant)| {
                NativeBuildingArt::named(
                    models,
                    &format!("building-{}-{}-{options}-{variant}-{damage}{style}", self.kind, self.tier),
                )
            })
    }

    /// What was bought for the building and has a model of its own, by option bit: it hangs on the plain building. (An
    /// older asset pack has none, but whole buildings for a few choices.)
    fn extras(&self, libraries: BuildingLibraries) -> Vec<(u8, Handle<WorldAsset>, BuildingDetail)> {
        self.extra_names()
            .filter_map(|(bit, names)| {
                names.into_iter().find_map(|name| {
                    let scene = |name: &str| libraries.browser.and_then(|models| models.named_scenes.get(name)).cloned();
                    let native = libraries.native.and_then(|models| NativeBuildingArt::named(models, &name));
                    let full = scene(&name).or_else(|| native.as_ref().map(|kit| kit.medium.clone()))?;
                    let reduced = scene(&format!("{name}-lod")).unwrap_or_else(|| full.clone());
                    Some((bit, full.clone(), self.detail(full, reduced, native)))
                })
            })
            .collect()
    }

    /// The models of what was bought, by option bit: the first of each that there is.
    fn extra_names(&self) -> impl Iterator<Item = (u8, Vec<String>)> {
        let (kind, options) = (self.kind, self.options);
        let bought = move |bit: u8| options & (1 << bit) != 0;
        let of = format!("extra-{kind}-{}", self.tier);
        (0..8).filter(move |bit| bought(*bit)).map(move |bit| {
            let (whose, which, other) = BESIDE;
            let alone = format!("{of}-{bit}");
            let beside = ((kind, bit) == (whose, which) && bought(other)).then(|| format!("{alone}+{other}"));
            (bit, beside.into_iter().chain([alone]).collect())
        })
    }

    fn detail(
        &self,
        full: Handle<WorldAsset>,
        reduced: Handle<WorldAsset>,
        native: Option<NativeBuildingArt>,
    ) -> BuildingDetail {
        BuildingDetail {
            at: self.position,
            full,
            reduced,
            native,
            switch_distance: (160.0 + footprint_of(self.kind, self.tier) * 5.0).min(310.0),
        }
    }

    /// Whether the building shows a model at all: a site is a scaffold, a ruin a heap.
    fn stands(&self) -> bool {
        !self.work.is_some_and(|work| !work.shows_building()) && self.damage_stage != 3
    }

    /// The model to start with, and the versions to change between by distance and quality.
    fn models(
        &self,
        libraries: BuildingLibraries,
    ) -> Option<(Handle<WorldAsset>, Option<BuildingDetail>)> {
        let native = libraries
            .native
            .and_then(|models| self.select_native(models));
        let (full, reduced) = libraries
            .browser
            .and_then(|models| self.select(models))
            .or_else(|| native.as_ref().map(|kit| (kit.medium.clone(), None)))?;
        let detail = (reduced.is_some() || native.is_some())
            .then(|| self.detail(full.clone(), reduced.unwrap_or_else(|| full.clone()), native));
        Some((full, detail))
    }

    fn transform(&self) -> Transform {
        Transform::from_translation(self.position).with_rotation(Quat::from_rotation_y(self.yaw))
    }

    fn shell(&self) -> crate::building_surfaces::BuildingShell {
        crate::building_surfaces::BuildingShell::at(self.position.xz())
            .condition(self.damage_stage, self.burning, self.charred, self.age)
            .occupied(self.occupied)
    }

    /// About how high it is without a model, and how wide.
    fn size(&self) -> (f32, f32) {
        let height = match self.kind {
            3 => 5.0 + f32::from(self.tier) * 2.0,
            15 | 17 | 26 => 5.0 + f32::from(self.tier) * 3.0,
            1 | 23 | 30 | 31 | 38 | 44 => 0.45,
            _ => 2.4 + f32::from(self.tier) * 0.9,
        };
        (height, footprint_of(self.kind, self.tier) * 1.45)
    }

    /// A buried plinth: its top sits just under the pad, so it is hidden unless the ground falls away beside the walls,
    /// where it keeps the building from hovering. It never reaches above the surface.
    fn plinth(&self) -> Option<Transform> {
        const DEPTH: f32 = 1.6;
        let (height, width) = self.size();
        let side = (width * 0.86).max(2.0);
        (self.work.is_none() && height > 0.5)
            .then(|| Transform::from_xyz(0.0, -0.03 - DEPTH * 0.5, 0.0).with_scale(Vec3::new(side, DEPTH, side)))
    }

    /// The house as part of a block far off (blocks.rs), or none for what has to stand by itself.
    fn far(&self, palette: &ScenePalette, libraries: BuildingLibraries) -> Option<crate::blocks::FarHouse> {
        use crate::{blocks::PlainBox, building_work::{CRATE, crates_at}};
        if self.work.is_some() || self.damage_stage >= 2 || self.burning || self.kind == crate::door_motion::DRAWBRIDGE {
            return None;
        }
        let far = |full: Handle<WorldAsset>, detail: Option<&BuildingDetail>| match detail {
            Some(BuildingDetail { native: Some(native), .. }) if libraries.quality != Quality::Low => native.medium.clone(),
            Some(detail) => detail.reduced.clone(),
            None => full,
        };
        let (model, detail) = self.models(libraries)?;
        let extras = self.extras(libraries);
        let hung = extras.iter().fold(0, |all, (bit, ..)| all | 1 << bit);
        let models = std::iter::once((far(model, detail.as_ref()), hung))
            .chain(extras.iter().map(|(_, model, detail)| (far(model.clone(), Some(detail)), hung)))
            .collect();
        let stone = palette.surfaces[Surface::Stone as usize].clone();
        let timber = palette.surfaces[Surface::Timber as usize].clone();
        let plinth = self.plinth().map(|place| PlainBox { material: stone, place, shadow: false });
        let goods = crates_at(self.kind, self.tier, self.stores).map(|at| PlainBox {
            material: timber.clone(),
            place: Transform::from_translation(at).with_scale(CRATE),
            shadow: true,
        });
        Some(crate::blocks::FarHouse {
            models,
            place: self.transform(),
            shell: self.shell(),
            kind: self.kind,
            boxes: plinth.into_iter().chain(goods).collect(),
        })
    }

    fn spawn(
        &self,
        commands: &mut Commands,
        palette: &ScenePalette,
        libraries: BuildingLibraries,
    ) -> Entity {
        let (transform, shell) = (self.transform(), self.shell());
        let (height, width) = self.size();
        let build_parts = |parts: &mut ChildSpawnerCommands| {
            if let Some(work) = self.work {
                work.draw(parts, palette, width, height.max(2.1), self.simple_scaffold);
            } else {
                crate::building_work::stores(parts, palette, self.kind, self.tier, self.stores);
            }
            if self.damage_stage >= 2 {
                crate::building_work::damage(parts, palette, width, self.damage_stage);
            }
            if let Some(plinth) = self.plinth() {
                parts.spawn((
                    Mesh3d(palette.unit_box.clone()),
                    MeshMaterial3d(palette.surfaces[Surface::Stone as usize].clone()),
                    plinth,
                    bevy::light::NotShadowCaster,
                ));
            }
            if self.icy_eaves && self.work.is_none() && self.damage_stage < 3 {
                crate::building_work::icicles(parts, palette, self.tier);
            }
        };
        if !self.stands() {
            return commands
                .spawn((transform, Visibility::default(), shell))
                .with_children(build_parts)
                .id();
        }
        if let Some((model, detail)) = self.models(libraries) {
            let site = crate::moving_parts::Site {
                kind: self.kind,
                at: self.position.xz(),
                yaw: self.yaw,
                floor: self.position.y,
                clearance: self.clearance,
            };
            let mut building = commands.spawn((WorldAssetRoot(model), shell, transform, site));
            if self.kind == crate::door_motion::DRAWBRIDGE {
                building.insert(crate::door_motion::DrawbridgeRoot(self.position.xz()));
            }
            building.with_children(build_parts);
            if let Some(detail) = detail {
                building.insert(detail);
            }
            let extras = self.extras(libraries);
            if !extras.is_empty() {
                building.insert(Extras(extras.iter().fold(0, |all, (bit, ..)| all | 1 << bit)));
                building.with_children(|parts| {
                    for (_, model, detail) in extras {
                        // (with a shell of its own, so that its lighter shapes are made without the building's)
                        parts.spawn((WorldAssetRoot(model), shell, Transform::default(), detail));
                    }
                });
            }
            return building.id();
        }
        let surface = if self.tier >= 2 {
            Surface::Stone
        } else {
            Surface::Timber
        };
        commands
            .spawn((transform, Visibility::default(), shell))
            .with_children(|parts| {
                build_parts(parts);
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
    /// Whether the detailed models had arrived. They load well after the browser's, so most
    /// buildings are standing by then and need them added.
    detailed: bool,
    revision: Option<u64>,
    /// What the buildings of another village hang from.
    parent: Option<Entity>,
}

impl BuildingViews {
    fn key(building: &BuildingArt) -> (u8, u32, u32) {
        (building.kind, building.position.x.to_bits(), building.position.z.to_bits())
    }

    /// What stands in the place of this building now.
    fn standing(&self, building: &BuildingArt) -> Option<Entity> {
        self.by_location.get(&Self::key(building))?.front().map(|(_, entity)| *entity)
    }

    fn update(
        &mut self,
        buildings: impl IntoIterator<Item = BuildingArt>,
        commands: &mut Commands,
        palette: &ScenePalette,
        libraries: BuildingLibraries,
    ) {
        let mut previous = std::mem::take(&mut self.by_location);
        let refine = libraries.native.is_some() && !self.detailed;
        self.detailed = libraries.native.is_some();
        let parent = self.parent;
        let raise = |building: &BuildingArt, commands: &mut Commands| {
            let entity = building.spawn(commands, palette, libraries);
            if let Some(parent) = parent {
                commands.entity(entity).insert(ChildOf(parent));
            }
            entity
        };
        for mut building in buildings {
            building.simple_scaffold = building.work.is_some() && libraries.quality == Quality::Low;
            building.icy_eaves &= libraries.quality == Quality::Ultra;
            let key = Self::key(&building);
            let old = previous.get_mut(&key).and_then(VecDeque::pop_front);
            if let Some((before, _)) = &old {
                building.charred |= before.charred && building.damage_stage > 0;
            }
            let entity = match old {
                // (what hangs on a building is hung again when its detailed models are there)
                Some((before, entity)) if before == building && !(refine && building.options != 0) => {
                    if refine
                        && building.stands()
                        && let Some((_, Some(detail))) = building.models(libraries)
                    {
                        commands.entity(entity).insert(detail);
                    }
                    entity
                }
                Some((_, entity)) => {
                    commands.entity(entity).despawn();
                    raise(&building, commands)
                }
                None => raise(&building, commands),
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

    fn is_masonry(&self) -> bool {
        matches!(self.material, Surface::Stone | Surface::Timber)
    }

    /// Where it stands, without its size.
    fn place(&self) -> Transform {
        Transform::from_translation(self.position)
            .with_rotation(Quat::from_rotation_y(self.yaw) * Quat::from_rotation_z(self.pitch))
    }
}

/// The bridges among these as one shape of wood and one of stone, and everything else by itself.
fn spawn_structures(
    structures: &[Structure],
    commands: &mut Commands,
    palette: &ScenePalette,
    meshes: &mut Assets<Mesh>,
) -> Vec<Entity> {
    use crate::joinery::{Joinery, SAWN, STONE};
    let mut spawned: Vec<Entity> = structures
        .iter()
        .filter(|part| !part.is_masonry())
        .map(|part| commands.spawn(part.bundle(palette)).id())
        .collect();
    let (mut wood, mut stone) = (Joinery::default(), Joinery::default());
    for part in structures {
        match part.material {
            Surface::Timber => wood.board(part.place(), part.size, SAWN),
            Surface::Stone => stone.block(part.place(), part.size, STONE),
            _ => {}
        }
    }
    for (index, shape) in [wood, stone].into_iter().enumerate() {
        if shape.is_empty() {
            continue;
        }
        let mut shape = commands.spawn(Mesh3d(meshes.add(shape.mesh())));
        match &palette.masonry {
            Some(masonry) => shape.insert(MeshMaterial3d(masonry[index].clone())),
            None => shape.insert(MeshMaterial3d(palette.surfaces[1 - index].clone())),
        };
        spawned.push(shape.insert((Transform::default(), Visibility::default())).id());
    }
    spawned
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
    bridges: Vec<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    Stone,
    Timber,
    Tile,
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

/// Every bridge there is to draw and to walk over: the player's, and those that armies in the
/// field have built or are building, in the rows of `World::bridge_spans_flat` (a soldiers' bridge
/// belongs to no building, so its index is negative).
pub(crate) fn spans(world: &World) -> Vec<f32> {
    let mut spans = world.bridge_spans_flat();
    let ground = |at: Vec2| world.height_at(at.x, at.y);
    let water = |at: Vec2| world.walk_water_level(at.x, at.y);
    let mut add = |a: Vec2, b: Vec2, done: f32| {
        if let Some(row) = span_across(a, b, ground, water, done) {
            spans.push(-1.0 - (spans.len() / 10) as f32);
            spans.extend(row);
        }
    };
    for b in world.bridges_flat().chunks_exact(4) {
        add(Vec2::new(b[0], b[1]), Vec2::new(b[2], b[3]), 1.0);
    }
    for army in world.det_flat().chunks_exact(17).filter(|army| army[8] == 3.0) {
        if let [ax, ay, _, bx, by, ..] = world.det_path(army[0] as u32)[..] {
            add(Vec2::new(ax, ay), Vec2::new(bx, by), army[11]);
        }
    }
    spans
}

/// A bridge that soldiers lay along the line from `a` to `b` (web/src/render/soldierspans.ts):
/// from the last dry ground before the water to the first beyond it, as far as it is `done`, and
/// growing from the near bank. What follows the index in a row of `World::bridge_spans_flat`.
fn span_across(
    a: Vec2,
    b: Vec2,
    ground: impl Fn(Vec2) -> f32,
    water: impl Fn(Vec2) -> f32,
    done: f32,
) -> Option<[f32; 9]> {
    const SHORE: f32 = 0.2;
    /// No water that soldiers bridge is anywhere near as wide.
    const LONGEST: f32 = 200.0;
    let line = b - a;
    let length = line.length();
    let way = line.try_normalize().filter(|_| (0.5..=LONGEST).contains(&length))?;
    let (mut from, mut to) = (0.0, length);
    let wet = |s: &f32| ground(a + way * s) < water(a + way * s) + SHORE;
    let steps = || (0..=((length + 16.0) * 2.0) as usize).map(|i| i as f32 * 0.5 - 8.0);
    if let (Some(first), Some(last)) = (steps().find(wet), steps().filter(wet).last()) {
        (from, to) = (first - 0.8, last + 0.8); // a little onto each bank
    }
    let done = done.clamp(0.05, 1.0);
    let (near, far) = (ground(a + way * from), ground(a + way * to));
    let built = ((to - from) * done).max(1.5);
    let centre = a + way * (from + built * 0.5);
    let end = near + (far - near) * done;
    Some([centre.x, centre.y, way.to_angle(), built, 0.0, 0.0, near, end, 0.0])
}

/// Whether `at` is over the deck of a bridge.
pub(crate) fn on_bridge(bridges: &[f32], at: Vec2) -> bool {
    bridges.chunks_exact(10).any(|span| {
        let local = bridge_coordinates(span, at);
        span[4] > 0.0
            && local.x.abs() <= span[4] * 0.5
            && local.y.abs() <= BRIDGE_WIDTH[(span[5] as usize).min(3)] * 0.5
    })
}

/// The ground (or bridge deck) a person walks on at `at`.
pub(crate) fn walk_ground(world: &World, bridges: &[f32], at: Vec2) -> f32 {
    troop_ground(world, bridges, at, 0.0)
}

/// The height a walker's feet stand at: the ground as it is drawn (the mesh the player sees, which interpolates the height grid), so a first-person
/// eye never floats above or sinks into the visible surface, with bridge decks on top.
pub(crate) fn drawn_walk_ground(
    drawn: &crate::terrain::Ground,
    world: &World,
    bridges: &[f32],
    at: Vec2,
) -> f32 {
    let base = drawn
        .height_afar(at - drawn.origin())
        .unwrap_or_else(|| world.height_at(at.x, at.y));
    over_bridges(base, bridges, at)
}

fn troop_ground(world: &World, bridges: &[f32], at: Vec2, elevation: f32) -> f32 {
    over_bridges(world.height_at(at.x, at.y) + elevation, bridges, at)
}

fn over_bridges(ground: f32, bridges: &[f32], at: Vec2) -> f32 {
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
    connected_structures_with_bridges(world, origin, &spans(world))
}

fn connected_structures_with_bridges(
    world: &World,
    origin: Vec2,
    bridges: &[f32],
) -> Vec<Structure> {
    let mut structures = Vec::new();
    for bridge in bridges.chunks_exact(10) {
        let centre = Vec2::new(bridge[1], bridge[2]);
        if (centre - origin).abs().max_element() <= FARTHEST {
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
    let water = (length - 3.2).max(0.0);
    let sections = if water > 7.0 {
        (water / [5.5, 6.5, 8.5, 11.0][tier]).ceil() as usize
    } else {
        1
    };
    let bay = water / sections as f32;
    let soffit = |s: f32| {
        let along = (s + water * 0.5).clamp(0.0, water);
        let arch = if bay > 0.0 {
            (std::f32::consts::PI * (along / bay).fract()).sin()
        } else {
            0.0
        };
        deck(s) - 0.72 - (1.0 - arch) * (bay * 0.24).min(1.7)
    };
    let pitch = |start: f32, end: f32| ((deck(end) - deck(start)) / (end - start)).atan();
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
            let top = deck(s) - 0.398;
            let bottom = soffit(s);
            let depth = top - bottom;
            add(
                s,
                0.0,
                (top + bottom) * 0.5,
                Vec3::new(step, depth, width - 0.42),
                0.0,
                material,
            );
        }
        s += step;
    }
    for side in [-1.0, 1.0] {
        let t = side * (width * 0.5 - 0.1);
        if stone {
            let mut s = -half + 0.25;
            while s < half {
                let rise = soffit(s + 0.25) - soffit(s - 0.25);
                add(
                    s,
                    side * (width * 0.5 - 0.21),
                    soffit(s) + 0.12,
                    Vec3::new(0.495_f32.hypot(rise), 0.32, 0.21),
                    rise.atan2(0.5),
                    material,
                );
                s += 0.5;
            }
            let mut s = -half + 0.5;
            while s < half {
                let parapet = side * (width * 0.5 + 0.1);
                let slope = pitch(s - 0.5, s + 0.5);
                add(
                    s,
                    parapet,
                    deck(s) + 0.335,
                    Vec3::new(0.986, 0.71, 0.36),
                    slope,
                    material,
                );
                add(
                    s,
                    parapet,
                    deck(s) + 0.756,
                    Vec3::new(0.993, 0.14, 0.48),
                    slope,
                    material,
                );
                s += 1.0;
            }
        } else {
            let segments = (length / 4.8).ceil() as usize;
            let beam = length / segments as f32;
            for i in 0..segments {
                let s = -half + (i as f32 + 0.5) * beam;
                let rise = deck(s + beam * 0.5) - deck(s - beam * 0.5);
                add(
                    s,
                    side * width * 0.34,
                    deck(s) - 0.263,
                    Vec3::new(beam.hypot(rise), 0.25, 0.21),
                    rise.atan2(beam),
                    material,
                );
            }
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
                // (the last rail ends at the end of the bridge, not out over the water)
                let end = (s + 2.4).min(half);
                if end - s > 0.4 {
                    add(
                        (s + end) * 0.5,
                        t,
                        deck((s + end) * 0.5) + 0.95,
                        Vec3::new(end - s, 0.12, 0.12),
                        pitch(s, end),
                        material,
                    );
                }
                s += 2.4;
            }
        }
    }
    if sections > 1 {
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
    pub(crate) fn prepare_test_hall(&mut self, hall: &crate::test_hall::TestHall) {
        self.ground.level_test_hall(crate::test_hall::FLOOR);
        self.centre_height = crate::test_hall::FLOOR;
        self.structures.clear();
        self.fortifications = None;
        self.roads = None;
        self.harbor = None;
        self.buildings.clear();
        for (index, family) in hall.families.iter().enumerate() {
            for tier in 0..=family.max_tier {
                let at = crate::test_hall::TestHall::tier_position(index, tier);
                self.buildings.push(BuildingArt {
                    kind: family.id,
                    tier,
                    options: 0,
                    variant: 0,
                    damaged: false,
                    damage_stage: 0,
                    burning: false,
                    charred: false,
                    age: 0,
                    occupied: false,
                    stores: 0,
                    work: None,
                    simple_scaffold: false,
                    icy_eaves: false,
                    joined: false,
                    position: Vec3::new(at.x, crate::test_hall::FLOOR, at.y),
                    yaw: 0.0,
                    clearance: 0.0,
                });
            }
        }
    }

    pub fn from_world(
        world: &World,
        reference: Option<String>,
        freeze_battle: bool,
        use_models: bool,
    ) -> Self {
        let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
        let ground = Ground::new(world, origin);
        let roads = reference
            .is_none()
            .then(|| PreparedRoads::from_world(world, &ground));
        let fortifications = reference.is_none().then(|| {
            let layout = walls::Layout::from_world(world);
            let geometry = layout.geometry(world, origin);
            (layout, geometry)
        });
        let (mut structures, buildings) = if reference.is_none() {
            (
                connected_structures(world, origin),
                BuildingArt::from_world(
                    world,
                    &world.buildings_flat(),
                    origin,
                    fortifications
                        .as_ref()
                        .map(|(_, geometry)| &geometry.joined_towers),
                ),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        if freeze_battle && reference.is_none() {
            for (at, yaw, side) in battle_poses(world) {
                structures.push(Structure::new(at.xz() - origin, at.y, TROOP_SIZE, yaw, side));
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
            fortifications,
            roads,
            deposits: None,
            ships: None,
            harbor: use_models.then(|| crate::harbor::HarborLayout::from_world(world)),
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
        self.ground.continue_on(&distant);
        self.deposits = Some(crate::deposits::DepositLayout::from_world(world));
        if self.use_models {
            self.ships = Some(crate::ships::PendingShips::new(world.map_seed()));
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

const TROOP_SIZE: Vec3 = Vec3::new(0.65, 1.75, 0.5);

/// Where every soldier of a fight stands and which way he faces, for a picture that holds still.
fn battle_poses(world: &World) -> Vec<(Vec3, f32, Surface)> {
    let bridges = spans(world);
    world
        .battle_units_flat()
        .chunks_exact(14)
        .filter(|u| u[6] != 0.0)
        .map(|u| {
            let at = Vec2::new(u[2], u[3]);
            let side = if u[0] == 0.0 { Surface::Defenders } else { Surface::Attackers };
            let feet = troop_ground(world, &bridges, at, u[9]);
            (at.extend(feet).xzy(), std::f32::consts::FRAC_PI_2 - u[8], side)
        })
        .collect()
}

#[derive(Resource)]
pub(crate) struct ScenePalette {
    pub unit_box: Handle<Mesh>,
    pub icicle: Handle<Mesh>,
    pub ice: Handle<StandardMaterial>,
    pub surfaces: [Handle<StandardMaterial>; 5],
    /// Painted wood and stone, the materials of the walls (none in a world without any).
    pub masonry: Option<[Handle<crate::building_surfaces::BuildingMaterial>; 2]>,
}

fn render_world(
    mut commands: Commands,
    mut scene: ResMut<WorldScene>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    quality: Res<Quality>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut building_materials: ResMut<Assets<crate::building_surfaces::BuildingMaterial>>,
    mut ground_materials: ResMut<Assets<GroundMaterial>>,
    mut water_materials: ResMut<Assets<WaterMaterial>>,
    mut road_materials: ResMut<Assets<RoadMaterial>>,
    mut images: ResMut<Assets<Image>>,
    motion: Res<crate::atmosphere::SceneMotion>,
    blank: Res<ground_material::BlankLayers>,
) {
    let terrain = ground_materials.add(ground_material::material(
        &mut images,
        scene.ground.origin(),
        motion.buffer.clone(),
        &blank,
    ));
    scene
        .ground
        .spawn(&mut commands, &mut meshes, terrain.clone());
    let origin = scene.ground.origin();
    let ripples = images.add(water::normal_texture());
    let water = water_materials.add(water::material(origin, ripples, motion.buffer.clone()));
    let channels_in_reference = scene.reference.is_some();
    scene.ground.spawn_water(
        &mut commands,
        &mut meshes,
        water.clone(),
        channels_in_reference,
    );
    if let Some(deposits) = scene.deposits.take() {
        deposits.spawn(
            &scene.ground,
            scene.distant_ground.as_ref(),
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut building_materials,
            &motion,
        );
    }
    if let Some(distant) = scene.distant_ground.take() {
        distant.spawn_distant(
            &scene.ground,
            &mut commands,
            &mut meshes,
            terrain.clone(),
            water,
        );
    }
    if let Some(roads) = scene.roads.take() {
        let views = roads.spawn(
            &scene.ground,
            &mut commands,
            &mut meshes,
            &mut road_materials,
            &mut images,
            motion.buffer.clone(),
        );
        commands.insert_resource(views);
    }

    let mut masonry = None;
    if let Some((layout, geometry)) = scene.fortifications.take() {
        let views = WallViews::spawn(
            layout,
            geometry,
            &mut commands,
            &mut meshes,
            &mut building_materials,
            origin,
            &motion,
        );
        masonry = Some([views.masonry(0), views.masonry(2)]);
        commands.insert_resource(views);
    }
    let palette = [
        Color::srgb(0.53, 0.50, 0.44),
        Color::srgb(0.36, 0.26, 0.18),
        Color::srgb(0.32, 0.19, 0.15),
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
        icicle: meshes.add(Cone::new(0.5, 1.0)),
        ice: materials.add(StandardMaterial {
            base_color: Color::srgb(0.63, 0.83, 0.9),
            perceptual_roughness: 0.21,
            ..default()
        }),
        surfaces: palette,
        masonry,
    };
    let structures = std::mem::take(&mut scene.structures);
    let entities = spawn_structures(&structures, &mut commands, &palette, &mut meshes);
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
        if let Some(harbor) = scene.harbor.take() {
            commands.insert_resource(harbor);
        }
        if let Some(ships) = scene.ships.take() {
            commands.insert_resource(ships);
        }
        if let Some(forest) = scene.forest.take() {
            commands.insert_resource(forest);
        }
        commands.insert_resource(PendingModels(server.load(MODEL_LIBRARY)));
    } else {
        views.update(
            scene.buildings.iter().cloned(),
            &mut commands,
            &palette,
            BuildingLibraries {
                quality: options.resolve(
                    *quality,
                    &graphics,
                    crate::renderer_options::Group::Textures,
                ),
                ..default()
            },
        );
    }
    commands.insert_resource(views);
    commands.insert_resource(palette);
    commands.spawn((
        DirectionalLight {
            color: Color::linear_rgb(1.0, 0.965, 0.9),
            illuminance: crate::atmosphere::NOON_SUN,
            shadow_maps_enabled: !graphics.software,
            ..default()
        },
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::figure::SHADOW_LAYER]),
        Transform::from_xyz(
            0.0,
            52.0_f32.to_radians().sin(),
            -52.0_f32.to_radians().cos(),
        )
        .looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

/// In the models the banner of a castle hangs in the air over the middle of its yard; it belongs on the spire of the
/// chapel behind it.
const ASTRAY: (&str, Vec3) = ("extra-15-3-0", Vec3::new(0.0, 0.0, -16.95));

/// Moves what stands in the wrong place in the models, before any of them is used.
fn put_right(models: &Gltf, scenes: &mut Assets<WorldAsset>) {
    for (_, scene) in models.named_scenes.iter().filter(|(name, _)| name.starts_with(ASTRAY.0)) {
        if let Some(mut scene) = scenes.get_mut(scene) {
            let world = &mut scene.world;
            let mut tops = world.query_filtered::<&mut Transform, Without<ChildOf>>();
            tops.iter_mut(world).for_each(|mut place| place.translation += ASTRAY.1);
        }
    }
}

/// Puts the buildings made in code into each file of models, before anything is taken from it.
fn add_code_models(
    directory: Res<crate::pbr_textures::AssetDirectory>,
    early: Option<Res<crate::opening::EarlyModels>>,
    (models, native): (Option<Res<PendingModels>>, Option<Res<PendingNativeBuildings>>),
    mut files: ResMut<Assets<Gltf>>,
    known: Res<Assets<GltfMaterial>>,
    mut scenes: ResMut<Assets<WorldAsset>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut done: Local<BTreeSet<AssetId<Gltf>>>,
) {
    let early = early.as_ref();
    for (file, path) in [
        (models.map(|file| file.0.id()).or(early.and_then(|early| Some(early.models.as_ref()?.id()))), MODEL_LIBRARY),
        (native.map(|file| file.0.id()).or(early.and_then(|early| Some(early.buildings.as_ref()?.id()))), NATIVE_BUILDINGS),
    ] {
        let Some(file) = file.filter(|file| !done.contains(file)) else { continue };
        let Some(model) = files.get_mut_untracked(file) else { continue };
        done.insert(file);
        let sources = crate::pbr_textures::painted_sources(model, &directory.0.join(path), &known);
        for kit in [&crate::prison::KIT, &crate::cloth_hall::HALL, &crate::cloth_hall::HOUSE] {
            crate::code_models::join(kit, model, &sources, &known, path == NATIVE_BUILDINGS, (&mut scenes, &mut meshes, &mut materials));
        }
    }
}

fn load_native_buildings(
    mut commands: Commands,
    directory: Res<crate::pbr_textures::AssetDirectory>,
    scene: Res<WorldScene>,
    hall: Option<Res<crate::test_hall::TestHall>>,
    server: Res<AssetServer>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
    pending: Option<Res<PendingNativeBuildings>>,
    assets: Res<Assets<Gltf>>,
    materials: Res<Assets<GltfMaterial>>,
    (mut images, mut scenes): (ResMut<Assets<Image>>, ResMut<Assets<WorldAsset>>),
    early: Option<Res<crate::opening::EarlyModels>>,
    mut requested: Local<bool>,
) {
    if let Some(pending) = pending {
        if early.is_some_and(|early| early.reads(NATIVE_BUILDINGS)) {
            return;
        }
        let handle = &pending.0;
        match (
            server.load_state(handle),
            server.recursive_dependency_load_state(handle),
        ) {
            (LoadState::Loaded, RecursiveDependencyLoadState::Loaded) => {
                if let Some(model) = assets.get(handle) {
                    put_right(model, &mut scenes);
                    let textures =
                        crate::building_textures::prepare(model, &materials, &mut images);
                    info!(
                        "Loaded {} native building scenes with {textures} filtered textures",
                        model.named_scenes.len()
                    );
                    commands.insert_resource(NativeBuildingLibrary(handle.clone()));
                }
            }
            (LoadState::Failed(error), _) | (_, RecursiveDependencyLoadState::Failed(error)) => {
                warn!("Could not load {NATIVE_BUILDINGS}: {error}");
            }
            _ => return,
        }
        commands.remove_resource::<PendingNativeBuildings>();
    } else if !*requested
        && scene.use_models
        && (hall.is_some() || options.resolve(
            *quality,
            &graphics,
            crate::renderer_options::Group::Textures,
        ) != Quality::Low)
    {
        *requested = true;
        if directory.0.join(NATIVE_BUILDINGS).is_file() {
            commands.insert_resource(PendingNativeBuildings(crate::mesh_memory::load_waiting(&server, NATIVE_BUILDINGS)));
        }
    }
}

fn spawn_authored_buildings(
    mut commands: Commands,
    pending: Option<Res<PendingModels>>,
    native_library: Option<Res<NativeBuildingLibrary>>,
    browser_library: Option<Res<ModelLibrary>>,
    session: Option<NonSend<Session>>,
    server: Res<AssetServer>,
    assets: Res<Assets<Gltf>>,
    imported_materials: Res<Assets<GltfMaterial>>,
    (mut images, mut scenes): (ResMut<Assets<Image>>, ResMut<Assets<WorldAsset>>),
    scene: Res<WorldScene>,
    palette: Res<ScenePalette>,
    mut views: ResMut<BuildingViews>,
    (quality, graphics, options, early): (
        Res<Quality>,
        Res<Graphics>,
        Res<crate::renderer_options::RendererOptions>,
        Option<Res<crate::opening::EarlyModels>>,
    ),
) {
    let native = native_library
        .as_ref()
        .and_then(|library| assets.get(&library.0));
    let Some(pending) = pending else {
        if session.is_none()
            && native_library
                .as_ref()
                .is_some_and(|library| library.is_added())
        {
            views.update(
                scene.buildings.iter().cloned(),
                &mut commands,
                &palette,
                BuildingLibraries {
                    browser: browser_library
                        .as_ref()
                        .and_then(|library| assets.get(&library.0)),
                    native,
                    quality: options.resolve(
                        *quality,
                        &graphics,
                        crate::renderer_options::Group::Textures,
                    ),
                },
            );
        }
        return;
    };
    if early.is_some_and(|early| early.reads(MODEL_LIBRARY)) {
        return;
    }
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
    if let Some(model) = model {
        put_right(model, &mut scenes);
        let texture_count =
            crate::building_textures::prepare(model, &imported_materials, &mut images);
        info!("Prepared filtered mipmaps for {texture_count} model textures");
        commands.insert_resource(ModelLibrary(pending.0.clone()));
    }
    views.update(
        scene.buildings.iter().cloned(),
        &mut commands,
        &palette,
        BuildingLibraries {
            browser: model,
            native,
            quality: options.resolve(
                *quality,
                &graphics,
                crate::renderer_options::Group::Textures,
            ),
        },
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
    native_library: Option<Res<NativeBuildingLibrary>>,
    walls: Option<Res<WallViews>>,
    scene: Res<WorldScene>,
    palette: Res<ScenePalette>,
    quality: Res<Quality>,
    graphics: Res<Graphics>,
    options: Res<crate::renderer_options::RendererOptions>,
) {
    let Some(session) = session else { return };
    if pending.is_some()
        || (views.revision == Some(session.revision())
            && !quality.is_changed()
            && !options.is_changed()
            && !native_library
                .as_ref()
                .is_some_and(|library| library.is_added()))
    {
        return;
    }
    let world = session.world();
    let buildings = BuildingArt::from_world(
        world,
        &world.buildings_flat(),
        scene.ground.origin(),
        walls.as_deref().map(|views| &views.joined_towers),
    );
    let libraries = BuildingLibraries {
        quality: options.resolve(
            *quality,
            &graphics,
            crate::renderer_options::Group::Textures,
        ),
        browser: library.as_ref().and_then(|library| assets.get(&library.0)),
        native: native_library
            .as_ref()
            .and_then(|library| assets.get(&library.0)),
    };
    views.update(buildings, &mut commands, &palette, libraries);
    views.revision = Some(session.revision());
}

fn sync_connected_structures(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    mut views: ResMut<StructureViews>,
    scene: Res<WorldScene>,
    palette: Res<ScenePalette>,
    mut meshes: ResMut<Assets<Mesh>>,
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
        bridges: spans(world),
    };
    if views.state.as_ref() == Some(&state) {
        return;
    }
    let next = connected_structures_with_bridges(world, scene.ground.origin(), &state.bridges);
    views.state = Some(state);
    if views.structures == next {
        return;
    }
    for entity in std::mem::take(&mut views.entities) {
        commands.entity(entity).despawn();
    }
    views.entities = spawn_structures(&next, &mut commands, &palette, &mut meshes);
    views.structures = next;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_soldiers_bridge_runs_from_bank_to_bank_and_grows_from_the_near_one() {
        // a stream from 10 to 16, between banks of different height
        let ground = |at: Vec2| if (10.0..=16.0).contains(&at.x) { -1.0 } else { 1.0 + at.x * 0.01 };
        let sea = |_: Vec2| 0.0;
        let whole = span_across(Vec2::ZERO, Vec2::X * 30.0, ground, sea, 1.0).unwrap();
        assert!((whole[0] - 13.0).abs() < 1e-3 && (whole[3] - 7.6).abs() < 1e-3, "{whole:?}");
        assert!((whole[6] - 1.092).abs() < 1e-3 && (whole[7] - 1.168).abs() < 1e-3);
        let half = span_across(Vec2::ZERO, Vec2::X * 30.0, ground, sea, 0.5).unwrap();
        assert!((half[0] - half[3] * 0.5 - (whole[0] - whole[3] * 0.5)).abs() < 1e-3, "same bank");
        assert!((half[3] - 3.8).abs() < 1e-3);
        assert!(span_across(Vec2::ZERO, Vec2::X * 0.1, ground, sea, 1.0).is_none());
        // a line without end, as in a damaged save, is no bridge
        assert!(span_across(Vec2::ZERO, Vec2::X * 1e15, ground, sea, 1.0).is_none());
        // over a river that lies high it stays above the water
        let bed = |at: Vec2| 4.0 + (at.x - 9.0).abs();
        let high = span_across(Vec2::ZERO, Vec2::X * 18.0, bed, |_| 7.0, 1.0).unwrap();
        assert!(high[6] > 7.0 && high[7] > 7.0 && high[3] < 9.5, "{high:?}");
    }

    #[test]
    fn what_was_bought_has_a_model_each() {
        let world = World::new(1337, 0, 0);
        let flat = world.buildings_flat();
        let mut hall = BuildingArt::from_world(&world, &flat, Vec2::ZERO, None).swap_remove(0);
        let names = |art: &BuildingArt| art.extra_names().collect::<Vec<_>>();
        assert_eq!((hall.options, names(&hall)), (0, vec![]));
        (hall.kind, hall.tier, hall.options) = (0, 1, 0b1001);
        assert_eq!(names(&hall), [(0, vec!["extra-0-1-0".into()]), (3, vec!["extra-0-1-3".into()])]);
        // A tower's banner flies from the tip of its spire, where a pack has that look.
        (hall.kind, hall.options) = (3, 0b101);
        let banner = vec!["extra-3-1-0+2".into(), "extra-3-1-0".into()];
        assert_eq!(names(&hall), [(0, banner), (2, vec!["extra-3-1-2".into()])]);
        hall.options = 1;
        assert_eq!(names(&hall), [(0, vec!["extra-3-1-0".into()])]);
    }

    #[test]
    fn an_extra_hides_only_what_it_takes_the_place_of() {
        let mut app = App::new();
        app.add_systems(Update, make_way);
        let mut tower = |extras: u32| {
            let root = app.world_mut().spawn(Extras(extras)).id();
            let model = app.world_mut().spawn(ChildOf(root)).id();
            let part = |name: &'static str| (Name::new(name), ChildOf(model), Visibility::Inherited);
            let [roof, door] = ["native-until:2", "native-door-hinge"].map(|name| app.world_mut().spawn(part(name)).id());
            app.update();
            [roof, door].map(|part| *app.world().get::<Visibility>(part).unwrap() == Visibility::Hidden)
        };
        assert_eq!(tower(0b100), [true, false]);
        assert_eq!(tower(0b011), [false, false]);
    }

    #[test]
    fn building_detail_stays_stable_near_the_switch_distance() {
        let detail = BuildingDetail {
            at: Vec3::ZERO,
            full: Handle::default(),
            reduced: Handle::default(),
            native: None,
            switch_distance: 180.0,
        };
        assert!(!detail.use_reduced(180.0_f32.powi(2), false));
        assert!(detail.use_reduced(180.0_f32.powi(2), true));
        assert!(detail.use_reduced(193.0_f32.powi(2), false));
        assert!(!detail.use_reduced(167.0_f32.powi(2), true));
    }

    #[test]
    fn a_native_building_keeps_its_design_at_every_distance() {
        let assets = Assets::<WorldAsset>::default();
        let handle = |_| assets.reserve_handle();
        let (full, reduced, dense, medium) = (handle(1), handle(2), handle(3), handle(4));
        let mut detail = BuildingDetail {
            at: Vec3::ZERO,
            full: full.clone(),
            reduced: reduced.clone(),
            native: Some(NativeBuildingArt {
                dense: dense.clone(),
                medium: medium.clone(),
            }),
            switch_distance: 180.0,
        };
        let shown = |detail: &BuildingDetail, quality, distance: f32| {
            detail
                .select(quality, distance * distance, false, &full)
                .clone()
        };
        assert_eq!(shown(&detail, Quality::Medium, 20.0), medium);
        assert_eq!(shown(&detail, Quality::Medium, 600.0), medium);
        assert_eq!(shown(&detail, Quality::High, 20.0), dense);
        assert_eq!(shown(&detail, Quality::High, 600.0), medium);
        // Low, and a building without native art, use the browser's models.
        assert_eq!(shown(&detail, Quality::Low, 20.0), full);
        assert_eq!(shown(&detail, Quality::Low, 600.0), reduced);
        detail.native = None;
        assert_eq!(shown(&detail, Quality::Medium, 600.0), reduced);
    }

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
                .fortifications
                .as_ref()
                .is_some_and(|(_, walls)| !walls.meshes.is_empty())
        );
        for army in [Surface::Attackers, Surface::Defenders] {
            assert!(scene.structures.iter().any(|b| b.material == army));
        }
        assert_eq!(world.state_hash(), restored.state_hash());
    }
}
