//! The other villages and the royal city, standing where they are in the player's own world, so
//! that the view can fly to them (web/src/main.ts `villages`, `setupRoyal`).
//!
//! Their land, walls, roads and bridges are made on another thread from a copy of their world, and
//! made again only when these change, one village at a time. Everything is raised a little each frame.

use std::sync::Arc;

use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

use super::*;
use crate::terrain::land::{self, Land, LandChanges, Owner};
use crate::{
    blocks::{Address, Blocks, Drawn, FarModels, Kit, Reach, Turn},
    building_lod::{LighterFarOff, Unseen, kept},
    building_surfaces::{BuildingMaterial, Weathered},
    grass::Cleared,
    mesh_memory::weight,
};

/// Past this the haze hides a place altogether (its share of the light is under a hundredth).
const SIGHT: f32 = 1350.0;
/// For all villages together. Each building is some twenty parts, and putting up hundreds at once made the game stutter.
/// Under the loading screen there can be a few more.
const BUILDINGS_A_FRAME: usize = 3;
const BUILDINGS_A_FRAME_COVERED: usize = 6;
/// How much of the roads and the land goes to the graphics card in a frame, in bytes. More made the game stutter.
const BYTES_A_FRAME: usize = 2 * 1024 * 1024;
/// What a part of a wall counts for: it goes there later, and only in the shape that is seen (building_lod.rs).
const WALL: usize = BYTES_A_FRAME / 12;
/// How often a place is looked at for new buildings, and for new land and walls, in seconds.
const LOOK: f64 = 1.0;
const SURVEY: f64 = 2.5;
/// Past this from its edge a village is far off: there it is looked at less often, for nobody sees one house more at once.
const NEAR: f32 = 140.0;
const LOOK_FAR: f64 = 4.0;
const SURVEY_FAR: f64 = 20.0;

pub(crate) struct LandsPlugin;

impl Plugin for LandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LandChanges>()
            .init_resource::<Lands>()
            .init_resource::<OtherClearings>()
            .init_resource::<FarModels>()
            .add_systems(
                Update,
                (survey, raise, look_at_buildings, raise_blocks, raise_buildings, land::uncover)
                    .chain()
                    .before(update_building_detail)
                    .after(walls::update),
            )
            .add_systems(Update, hide_far_places);
    }
}

/// Where the other villages keep the woods and the grass away.
#[derive(Resource, Default)]
pub(crate) struct OtherClearings {
    pub version: u32,
    /// Where the woods are different in this version from the one before.
    pub changed: Cleared,
    pub trees: Vec<Arc<Clearance>>,
    pub grass: Vec<Arc<Clearance>>,
}

impl OtherClearings {
    pub(crate) fn bars_grass(&self, point: Vec2) -> bool {
        self.grass.iter().any(|masks| masks.blocked(point))
    }
}

#[derive(Resource, Default)]
pub(crate) struct Lands {
    /// The neighbours and the thieves' den share the land between them; the royal city and that of the Church have their own.
    groups: [Group; 3],
}

const NEIGHBOURS: usize = 0;
const CITY: usize = 1;
const HOLY: usize = 2;

#[derive(Default)]
struct Group {
    shapes: Vec<Shape>,
    /// The village to look at next.
    turn: usize,
    job: Option<Task<Option<Prepared>>>,
    arriving: Option<Prepared>,
    cells: BTreeMap<(i32, i32), (u64, Entity)>,
    places: Vec<Place>,
    next: f64,
}

/// All that decides the look of a place's land, walls and roads.
#[derive(PartialEq)]
struct Shape {
    /// Where it stands: another village may take the place of a fallen one.
    origin: (i32, i32),
    buildings: u32,
    map: u32,
    roads: (u64, u32, u32, u32),
    walls: walls::Layout,
}

impl Shape {
    fn of(world: &World) -> Self {
        Self {
            origin: (world.origin_x(), world.origin_y()),
            buildings: world.building_count(),
            map: world.map_version(),
            roads: world.road_render_revision(),
            walls: walls::Layout::from_world(world),
        }
    }
}

struct Place {
    root: Entity,
    /// Its hall, seen from the player's.
    hall: Vec2,
    /// How far from the hall it reaches.
    reach: f32,
    shown: bool,
    near: bool,
    /// When its land, walls and roads were last made again.
    surveyed: f64,
    /// What stands beside its roads (`Roadside::furnished`).
    lanterns: Vec<Vec3>,
    trees: Vec<Vec2>,
    joined: BTreeSet<usize>,
    built: Vec<Entity>,
    rising: Vec<Entity>,
    buildings: Vec<BuildingArt>,
    /// For each of them the block it is part of when it is far off.
    addresses: Vec<Option<Address>>,
    blocks: Blocks,
    /// Something is not drawn yet as it should be.
    stale: bool,
    views: BuildingViews,
    next: f64,
}

struct Prepared {
    shapes: Vec<Shape>,
    land: Land,
    horizon: Option<Box<Ground>>,
    /// None for a place that stays as it is.
    places: Vec<Option<PreparedPlace>>,
    announced: bool,
}

struct PreparedPlace {
    hall: Vec2,
    reach: f32,
    joined: BTreeSet<usize>,
    walls: Vec<walls::WallPart>,
    roads: Vec<Mesh>,
    bridges: Vec<Structure>,
    furniture: crate::roadside::Furniture,
    trees: Option<Clearance>,
    grass: Option<Clearance>,
}

/// The worlds of a group, in the order of its places.
fn worlds(session: &Session, group: usize) -> Vec<&World> {
    match group {
        CITY => session.royal_city().into_iter().collect(),
        HOLY => session.holy_city().into_iter().chain(session.harbour_city()).collect(),
        // (the thieves' den and the mercenaries' fortress lie on the old land too; they are always the first)
        _ => session.thieves_den().into_iter().chain(session.fortress()).chain(session.rivals().iter().map(|rival| &*rival.world)).collect(),
    }
}

fn prepare(
    owners: &[Owner],
    changed: &[bool],
    mut ground: Ground,
    drawn: &[IVec2],
    first: bool,
) -> Option<Prepared> {
    let origin = ground.origin();
    let land = land::survey(owners, changed, ground.lattice(), origin, drawn);
    let horizon = owners
        .iter()
        .find(|owner| owner.alone && first)
        .map(|city| Box::new(Ground::beyond(&city.world, origin, ground.lattice())));
    if let Some(horizon) = &horizon {
        ground.continue_on(horizon);
    }
    ground.lay(&land);
    let places = owners
        .iter()
        .zip(changed)
        .map(|(owner, changed)| {
            if !changed {
                return None;
            }
            let world = &owner.world;
            let geometry = walls::Layout::from_world(world).geometry(world, origin);
            let (walls, joined) = geometry.parts();
            let hall = owner.centre() - origin;
            let reach = world
                .buildings_flat()
                .chunks_exact(10)
                .map(|b| (Vec2::new(b[2], b[3]) - origin).distance(hall))
                .fold(40.0, f32::max);
            Some(PreparedPlace {
                hall,
                reach,
                joined,
                walls,
                roads: roads::finished_meshes(world, &ground),
                bridges: connected_structures(world, origin),
                furniture: crate::roadside::Furniture::of(world, &ground),
                trees: Some(Clearance::of_neighbour(world, true)),
                grass: Some(Clearance::of_neighbour(world, false)),
            })
        })
        .collect();
    Some(Prepared {
        shapes: owners.iter().map(|owner| Shape::of(&owner.world)).collect(),
        land,
        horizon,
        places,
        announced: false,
    })
}

/// Has the land of a place drawn again when it has changed.
fn survey(
    session: Option<NonSend<Session>>,
    scene: Res<WorldScene>,
    time: Res<Time<Real>>,
    mut lands: ResMut<Lands>,
) {
    let Some(session) = session.filter(|session| session.is_village()) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    for (index, group) in lands.groups.iter_mut().enumerate() {
        if let Some(job) = &mut group.job {
            if let Some(done) = block_on(poll_once(job)) {
                group.job = None;
                group.arriving = done;
            }
            continue;
        }
        let first = group.places.is_empty();
        if group.arriving.is_some() || now < group.next {
            continue;
        }
        let worlds = worlds(&session, index);
        let moved = worlds
            .iter()
            .zip(&group.shapes)
            .any(|(world, shape)| (world.origin_x(), world.origin_y()) != shape.origin);
        let more = worlds.len() != group.shapes.len();
        let all = first || moved || more;
        group.next = now + SURVEY / if all { 1.0 } else { worlds.len().max(1) as f64 };
        if worlds.is_empty() {
            continue;
        }
        let mut changed = vec![all; worlds.len()];
        if !all {
            // one village a look
            let turn = group.turn % worlds.len();
            group.turn = turn + 1;
            let place = &group.places[turn];
            let rest = if place.near { SURVEY } else { SURVEY_FAR };
            if !place.shown || now < place.surveyed + rest || Shape::of(worlds[turn]) == group.shapes[turn] {
                continue;
            }
            changed[turn] = true;
        }
        for (place, _) in group.places.iter_mut().zip(&changed).filter(|(_, changed)| **changed) {
            place.surveyed = now;
        }
        let copy = |world: &&World| Owner { world: (*world).clone(), alone: index != NEIGHBOURS };
        let owners: Vec<_> = worlds.iter().map(copy).collect();
        let ground = scene.ground().sketch();
        let drawn: Vec<IVec2> = group.cells.keys().map(|&(x, z)| IVec2::new(x, z)).collect();
        group.job = Some(
            AsyncComputeTaskPool::get()
                .spawn(async move { prepare(&owners, &changed, ground, &drawn, first) }),
        );
    }
}

/// Brings in what the other thread has made, a little each frame.
fn raise(
    mut commands: Commands,
    mut lands: ResMut<Lands>,
    mut changes: ResMut<LandChanges>,
    mut clearings: ResMut<OtherClearings>,
    mut meshes: ResMut<Assets<Mesh>>,
    (walls, roads, water, palette): (
        Option<Res<WallViews>>,
        Option<Res<roads::RoadViews>>,
        Option<Res<crate::terrain::WaterTiles>>,
        Option<Res<ScenePalette>>,
    ),
    grounds: Query<&MeshMaterial3d<GroundMaterial>, Without<crate::paint_map::Rehearsal>>,
    (art, mut roadside): (
        Res<crate::roadside::RoadsideArt>,
        ResMut<crate::roadside::Roadside>,
    ),
    unseen: Query<(), With<Unseen>>,
) {
    if !art.ready() {
        return;
    }
    let (Some(walls), Some(roads), Some(water), Some(palette)) = (walls, roads, water, palette)
    else {
        return;
    };
    let Some(ground) = grounds.iter().next() else {
        return;
    };
    let mut room = BYTES_A_FRAME;
    for (index, group) in lands.groups.iter_mut().enumerate() {
        let Some(next) = &mut group.arriving else {
            continue;
        };
        if !next.announced {
            next.announced = true;
            if index == NEIGHBOURS {
                changes.adopted.append(&mut next.land.adopted);
                changes.channels = Some(std::mem::take(&mut next.land.channels));
                changes.pads = std::mem::take(&mut next.land.pads);
                changes.centres = std::mem::take(&mut next.land.centres);
            }
            if let Some(horizon) = next.horizon.take() {
                changes.horizons.push(horizon);
            }
            for (place, made) in next.places.iter().enumerate() {
                let Some(made) = made else { continue };
                if let Some(old) = group.places.get_mut(place) {
                    (old.hall, old.reach) = (made.hall, made.reach);
                } else {
                    group.places.push(Place {
                        root: commands
                            .spawn((Transform::IDENTITY, Visibility::Inherited))
                            .id(),
                        hall: made.hall,
                        reach: made.reach,
                        shown: true,
                        near: false,
                        surveyed: 0.0,
                        lanterns: Vec::new(),
                        trees: Vec::new(),
                        joined: BTreeSet::new(),
                        built: Vec::new(),
                        rising: Vec::new(),
                        buildings: Vec::new(),
                        addresses: Vec::new(),
                        blocks: Blocks::default(),
                        stale: false,
                        views: BuildingViews::default(),
                        next: 0.0,
                    });
                }
            }
        }
        while room > 0
            && let Some(cell) = next.land.cells.pop()
        {
            let key = (cell.key.x, cell.key.y);
            if group.cells.get(&key).is_some_and(|(stamp, _)| *stamp == cell.stamp) {
                continue;
            }
            room = room.saturating_sub(cell.weight());
            changes.add_cell(&cell);
            let stamp = cell.stamp;
            let entity = cell.spawn(&mut commands, &mut meshes, &ground.0, water.material_ref());
            if let Some((_, old)) = group.cells.insert(key, (stamp, entity)) {
                commands.entity(old).despawn();
            }
        }
        let mut waiting = !next.land.cells.is_empty();
        for (place, made) in group.places.iter_mut().zip(&mut next.places) {
            let Some(made) = made else { continue };
            // (what stands together comes together: building_lod.rs)
            let mut tile = None;
            while let Some(walls::WallPart { style, tile: next, at, mesh }) =
                made.walls.pop_if(|part| room > 0 || tile == Some(part.tile))
            {
                room = room.saturating_sub(WALL);
                tile = Some(next);
                let part = commands
                    .spawn((
                        Mesh3d(meshes.add(kept(mesh))),
                        MeshMaterial3d(walls.masonry(style)),
                        Transform::from_xyz(at.x, 0.0, at.y),
                        LighterFarOff(next),
                        Unseen,
                        ChildOf(place.root),
                    ))
                    .id();
                place.rising.push(part);
            }
            while room > 0
                && let Some(mesh) = made.roads.pop()
            {
                room = room.saturating_sub(weight(&mesh));
                let part = commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(roads.material()),
                        bevy::light::NotShadowCaster,
                        Transform::IDENTITY,
                        ChildOf(place.root),
                    ))
                    .id();
                place.rising.push(part);
            }
            while room > 0
                && let Some(mesh) = made.furniture.meshes.pop()
            {
                room = room.saturating_sub(weight(&mesh.0));
                if let Some(part) = art.show(mesh, &mut commands, &mut meshes) {
                    commands.entity(part).insert(ChildOf(place.root));
                    place.rising.push(part);
                }
            }
            waiting |= !made.walls.is_empty()
                || !made.roads.is_empty()
                || !made.furniture.meshes.is_empty()
                || place.rising.iter().any(|part| unseen.contains(*part));
        }
        if waiting {
            continue;
        }
        // all has come: the old walls and roads make way
        let mut done = group.arriving.take().expect("it was being raised");
        for (place, made) in group.places.iter_mut().zip(&mut done.places) {
            let Some(made) = made else { continue };
            (place.lanterns, place.trees) =
                (std::mem::take(&mut made.furniture.lanterns), std::mem::take(&mut made.furniture.trees));
            for part in place.built.drain(..) {
                commands.entity(part).despawn();
            }
            place.built = std::mem::take(&mut place.rising);
            for part in spawn_structures(&made.bridges, &mut commands, &palette, &mut meshes) {
                commands.entity(part).insert(ChildOf(place.root));
                place.built.push(part);
            }
            place.joined = std::mem::take(&mut made.joined);
            place.next = 0.0;
        }
        let lanterns = group.places.iter().flat_map(|place| place.lanterns.iter().copied()).collect();
        let trees = group.places.iter().flat_map(|place| place.trees.iter().copied()).collect();
        roadside.furnished(index, lanterns, trees);
        if index == NEIGHBOURS {
            // (the woods and the grass are made again only when something changed for them)
            let masks = clearings.bypass_change_detection();
            let (mut woods, mut meadows) = (Cleared::default(), Cleared::default());
            for (at, made) in done.places.iter_mut().enumerate() {
                let Some(made) = made else { continue };
                woods.add(put(&mut masks.trees, at, made.trees.take()));
                meadows.add(put(&mut masks.grass, at, made.grass.take()));
            }
            if !(woods.none() && meadows.none()) {
                clearings.version += 1;
                clearings.changed = woods;
            }
        }
        group.shapes = done.shapes;
    }
}

/// Puts what a village keeps clear in its place, and tells where that is different from before.
fn put(masks: &mut Vec<Arc<Clearance>>, at: usize, next: Option<Clearance>) -> Cleared {
    let Some(next) = next else { return Cleared::default() };
    let Some(old) = masks.get_mut(at) else {
        let changed = next.since(&Clearance::default());
        masks.push(Arc::new(next));
        return changed;
    };
    let changed = next.since(old);
    *old = Arc::new(next);
    changed
}

/// The models the buildings are made from.
#[derive(bevy::ecs::system::SystemParam)]
struct Models<'w> {
    pending: Option<Res<'w, PendingModels>>,
    pending_native: Option<Res<'w, PendingNativeBuildings>>,
    assets: Res<'w, Assets<Gltf>>,
    library: Option<Res<'w, ModelLibrary>>,
    native: Option<Res<'w, NativeBuildingLibrary>>,
    quality: Res<'w, Quality>,
    graphics: Res<'w, Graphics>,
    options: Res<'w, crate::renderer_options::RendererOptions>,
}

impl Models<'_> {
    /// None until they have all come: distant villages can wait for the detailed ones.
    fn libraries(&self) -> Option<BuildingLibraries<'_>> {
        (self.pending.is_none() && self.pending_native.is_none()).then(|| BuildingLibraries {
            quality: self.options.resolve(*self.quality, &self.graphics, crate::renderer_options::Group::Textures),
            browser: self.library.as_ref().and_then(|library| self.assets.get(&library.0)),
            native: self.native.as_ref().and_then(|library| self.assets.get(&library.0)),
        })
    }

    /// Other models, or other shapes of them, than before.
    fn changed(&self) -> bool {
        self.quality.is_changed()
            || self.options.is_changed()
            || self.graphics.is_changed()
            || self.native.as_ref().is_some_and(|library| library.is_added())
    }
}

/// Keeps the houses of the other villages as they are in their own worlds.
fn look_at_buildings(
    session: Option<NonSend<Session>>,
    models: Models,
    (scene, palette, time): (Res<WorldScene>, Option<Res<ScenePalette>>, Res<Time<Real>>),
    mut lands: ResMut<Lands>,
    mut far: ResMut<FarModels>,
    (assets, standard): (Res<Assets<WorldAsset>>, Res<Assets<StandardMaterial>>),
    (mut surfaces, mut weathered): (ResMut<Assets<BuildingMaterial>>, ResMut<Weathered>),
    motion: Res<crate::atmosphere::SceneMotion>,
    (mut simple, mut restyle): (Local<Option<bool>>, Local<bool>),
) {
    *restyle |= models.changed();
    let (Some(session), Some(palette), Some(libraries)) = (session, palette, models.libraries()) else {
        return;
    };
    let restyle = std::mem::take(&mut *restyle);
    // (Low has shapes of its own)
    let low = *models.quality == Quality::Low;
    if simple.replace(low).is_some_and(|before| before != low) {
        *far = FarModels::default();
    }
    let now = time.elapsed_secs_f64();
    let mut looked = false;
    for (index, group) in lands.groups.iter_mut().enumerate() {
        if group.shapes.is_empty() {
            continue;
        }
        let worlds = worlds(&session, index);
        for (place, world) in group.places.iter_mut().zip(worlds) {
            let mut again = restyle;
            // one place a frame, and none that nobody can see
            if place.shown && !looked && now >= place.next {
                looked = true;
                place.next = now + if place.near { LOOK } else { LOOK_FAR };
                let mut next = BuildingArt::from_world(
                    world,
                    &world.buildings_flat(),
                    scene.ground().origin(),
                    Some(&place.joined),
                );
                if !place.near {
                    // how far along a building site is cannot be seen from here, and each step is a new scaffold
                    for (new, old) in next.iter_mut().zip(&place.buildings) {
                        if (new.kind, new.tier, new.position) == (old.kind, old.tier, old.position)
                            && new.work.is_some()
                            && old.work.is_some()
                        {
                            new.work = old.work;
                        }
                    }
                }
                if next != place.buildings {
                    place.buildings = next;
                    again = true;
                }
            }
            if !again {
                continue;
            }
            place.stale = true;
            let mut kit = Kit {
                models: &assets,
                standard: &standard,
                surfaces: &mut surfaces,
                weathered: &mut weathered,
                origin: scene.ground().origin(),
                motion: &motion,
            };
            let houses = place
                .buildings
                .iter()
                .map(|building| building.far(&palette, libraries).filter(|house| far.fit(house, &mut kit)))
                .collect();
            place.addresses = place.blocks.sort(houses, place.hall, place.reach);
        }
    }
}

/// Puts up the houses that are far off as blocks, and takes a block down when all its houses stand separately.
fn raise_blocks(
    mut commands: Commands,
    models: Models,
    camera: Single<(&Transform, &Projection), With<Camera3d>>,
    mut lands: ResMut<Lands>,
    mut far: ResMut<FarModels>,
    mut meshes: ResMut<Assets<Mesh>>,
    children: Query<&Children>,
    parts: Query<Has<Unseen>, With<MeshMaterial3d<BuildingMaterial>>>,
    (mut lens, mut told): (Local<f32>, Local<bool>),
    time: Res<Time<Real>>,
) {
    let (eye, shrinking) = (camera.0.translation, crate::camera::shrinking(camera.1));
    let other_lens = (std::mem::replace(&mut *lens, shrinking) - shrinking).abs() > 0.001;
    far.work(*models.quality, &meshes);
    let lands = lands.bypass_change_detection();
    let places = || lands.groups.iter().flat_map(|group| &group.places);
    let mut turn = Turn::of(places().map(|place| &place.blocks));
    // Whether a building stands there with all that belongs to it.
    let stands = |building: Entity| {
        let mut parts = children.iter_descendants(building).filter_map(|part| parts.get(part).ok()).peekable();
        parts.peek().is_some() && parts.all(|unseen| !unseen)
    };
    for place in lands.groups.iter_mut().flat_map(|group| &mut group.places) {
        if other_lens || models.changed() {
            place.blocks.look_again();
        }
        let reach = Reach::of(*models.quality, place.reach).filter(|_| !models.graphics.full_building_detail);
        place.stale |= place.blocks.choose(eye, shrinking, reach.as_ref());
        let (buildings, addresses, views) = (&place.buildings, &place.addresses, &place.views);
        let separate = |cell| {
            let of_cell = |address: &Option<Address>| address.is_some_and(|address| address.cell == cell);
            let mut houses = buildings.iter().zip(addresses).filter(|(_, address)| of_cell(address));
            houses.all(|(building, _)| views.standing(building).is_some_and(&stands))
        };
        place.stale |= place.blocks.step(place.root, &mut turn, (&mut commands, &mut meshes), &far, separate);
    }
    let places = || lands.groups.iter().flat_map(|group| &group.places);
    let blocks: usize = places().map(|place| place.blocks.count()).sum();
    let looked = |place: &Place| !place.shown || !place.buildings.is_empty() && !place.blocks.awaited();
    if !*told && blocks > 0 && places().all(looked) {
        *told = true;
        info!("The villages in the distance are there, in {blocks} blocks, {:.1} s after the start", time.elapsed_secs());
    }
}

/// Puts up the buildings that stand by themselves, a few in a frame.
fn raise_buildings(
    mut commands: Commands,
    models: Models,
    palette: Option<Res<ScenePalette>>,
    opening: Option<Res<crate::opening::Opening>>,
    mut lands: ResMut<Lands>,
) {
    let (Some(palette), Some(libraries)) = (palette, models.libraries()) else {
        return;
    };
    let covered = opening.is_some_and(|opening| opening.covers());
    let mut room = if covered { BUILDINGS_A_FRAME_COVERED } else { BUILDINGS_A_FRAME };
    let mut leaving = room;
    for place in lands.groups.iter_mut().flat_map(|group| &mut group.places) {
        if !place.stale {
            continue;
        }
        place.stale = false;
        let mut separate = Vec::new();
        for (building, address) in place.buildings.iter().zip(&place.addresses) {
            let there = place.views.standing(building).is_some();
            let drawn = address.as_ref().map_or(Drawn::Separate, |address| place.blocks.drawn(address));
            let (draw, later) = match drawn {
                // (what stands there stays until the block has come)
                Drawn::Awaited => (there, false),
                Drawn::InBlock if there && leaving == 0 => (true, true),
                Drawn::InBlock => {
                    leaving -= usize::from(there);
                    (false, false)
                }
                Drawn::Separate if there => (true, false),
                Drawn::Separate if room == 0 => (false, true),
                Drawn::Separate => {
                    room -= 1;
                    (true, false)
                }
            };
            if draw {
                separate.push(building.clone());
            }
            place.stale |= later;
        }
        place.views.parent = Some(place.root);
        place.views.update(separate, &mut commands, &palette, libraries);
    }
}

fn hide_far_places(
    camera: Single<&Transform, With<Camera3d>>,
    mut lands: ResMut<Lands>,
    mut roots: Query<&mut Visibility>,
) {
    let eye = camera.translation.xz();
    for place in lands.bypass_change_detection().groups.iter_mut().flat_map(|group| &mut group.places) {
        let away = eye.distance(place.hall) - place.reach;
        (place.shown, place.near) = (away < SIGHT, away < NEAR);
        if let Ok(mut visibility) = roots.get_mut(place.root) {
            visibility.set_if_neq(if place.shown {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}
