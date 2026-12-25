//! The other villages and the royal city, standing where they are in the player's own world, so
//! that the view can fly to them (web/src/main.ts `villages`, `setupRoyal`).
//!
//! Their land, walls, roads and bridges are made on another thread from a copy of their world, and
//! made again only when these change. Everything is raised a little each frame.

use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

use super::*;
use crate::terrain::land::{self, Land, LandChanges, Owner};
use crate::{
    building_lod::{LighterFarOff, Unseen, kept},
    mesh_memory::weight,
};

/// Past this the haze hides a place altogether (its share of the light is under a hundredth).
const SIGHT: f32 = 1350.0;
/// For all villages together. Each building is some twenty parts, and putting up hundreds at once made the game stutter.
const BUILDINGS_A_FRAME: usize = 5;
/// How much of the roads and the land goes to the graphics card in a frame, in bytes. More made the game stutter.
const BYTES_A_FRAME: usize = 2 * 1024 * 1024;
/// What a part of a wall counts for: it goes there later, and only in the shape that is seen (building_lod.rs).
const WALL: usize = BYTES_A_FRAME / 12;
/// How often a place is looked at for new buildings, and for new land and walls, in seconds.
const LOOK: f64 = 1.0;
const SURVEY: f64 = 2.5;

pub(crate) struct LandsPlugin;

impl Plugin for LandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LandChanges>()
            .init_resource::<Lands>()
            .init_resource::<OtherClearings>()
            .add_systems(
                Update,
                (survey, raise, raise_buildings, land::uncover)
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
    pub trees: Vec<Clearance>,
    pub grass: Vec<Clearance>,
}

impl OtherClearings {
    pub(crate) fn bars_tree(&self, point: Vec2) -> bool {
        self.trees.iter().any(|masks| masks.blocked(point))
    }

    pub(crate) fn bars_grass(&self, point: Vec2) -> bool {
        self.grass.iter().any(|masks| masks.blocked(point))
    }
}

#[derive(Resource, Default)]
pub(crate) struct Lands {
    /// The neighbours share the land between them; the royal city has its own.
    groups: [Group; 2],
}

const NEIGHBOURS: usize = 0;
const CITY: usize = 1;

#[derive(Default)]
struct Group {
    shapes: Vec<Shape>,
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
    joined: BTreeSet<usize>,
    built: Vec<Entity>,
    rising: Vec<Entity>,
    buildings: Vec<BuildingArt>,
    raised: usize,
    stale: bool,
    views: BuildingViews,
    next: f64,
}

struct Prepared {
    shapes: Vec<Shape>,
    land: Land,
    horizon: Option<Box<Ground>>,
    places: Vec<PreparedPlace>,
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
    if group == NEIGHBOURS {
        session.rivals().iter().map(|rival| &rival.world).collect()
    } else {
        session.royal_city().into_iter().collect()
    }
}

fn prepare(
    copies: &[(Vec<u8>, bool)],
    mut ground: Ground,
    drawn: &[IVec2],
    first: bool,
) -> Option<Prepared> {
    let owners: Option<Vec<Owner>> = copies.iter().map(Owner::restore).collect();
    let owners = owners?;
    let origin = ground.origin();
    let land = land::survey(&owners, ground.lattice(), origin, drawn);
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
        .map(|owner| {
            let world = &owner.world;
            let geometry = walls::Layout::from_world(world).geometry(world, origin);
            let (walls, joined) = geometry.parts();
            let hall = owner.centre() - origin;
            let reach = world
                .buildings_flat()
                .chunks_exact(10)
                .map(|b| (Vec2::new(b[2], b[3]) - origin).distance(hall))
                .fold(40.0, f32::max);
            PreparedPlace {
                hall,
                reach,
                joined,
                walls,
                roads: roads::finished_meshes(world, &ground),
                bridges: connected_structures(world, origin),
                furniture: crate::roadside::Furniture::of(world, &ground),
                trees: Some(Clearance::of_neighbour(world, true)),
                grass: Some(Clearance::of_neighbour(world, false)),
            }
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
        if !(first || moved || more || group.places.iter().any(|place| place.shown)) {
            continue;
        }
        group.next = now + SURVEY;
        if worlds.is_empty()
            || worlds.len() == group.shapes.len()
                && worlds.iter().zip(&group.shapes).all(|(world, shape)| Shape::of(world) == *shape)
        {
            continue;
        }
        let copies: Vec<_> = worlds
            .iter()
            .map(|world| (world.snapshot(), index == CITY))
            .collect();
        let ground = scene.ground().sketch();
        let drawn: Vec<IVec2> = group.cells.keys().map(|&(x, z)| IVec2::new(x, z)).collect();
        group.job = Some(
            AsyncComputeTaskPool::get()
                .spawn(async move { prepare(&copies, ground, &drawn, first) }),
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
                changes.horizon = Some(horizon);
            }
            for (place, made) in next.places.iter_mut().enumerate() {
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
                        joined: BTreeSet::new(),
                        built: Vec::new(),
                        rising: Vec::new(),
                        buildings: Vec::new(),
                        raised: 0,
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
        let (mut lanterns, mut trees) = (Vec::new(), Vec::new());
        for made in &mut done.places {
            lanterns.append(&mut made.furniture.lanterns);
            trees.append(&mut made.furniture.trees);
        }
        roadside.furnished(index, lanterns, trees);
        if index == NEIGHBOURS {
            clearings.version += 1;
            clearings.trees = done.places.iter_mut().filter_map(|made| made.trees.take()).collect();
            clearings.grass = done.places.iter_mut().filter_map(|made| made.grass.take()).collect();
        }
        group.shapes = done.shapes;
    }
}

/// Keeps the houses of the other villages as they are in their own worlds.
fn raise_buildings(
    mut commands: Commands,
    session: Option<NonSend<Session>>,
    pending: Option<Res<PendingModels>>,
    assets: Res<Assets<Gltf>>,
    (library, native): (Option<Res<ModelLibrary>>, Option<Res<NativeBuildingLibrary>>),
    (scene, palette, time): (Res<WorldScene>, Option<Res<ScenePalette>>, Res<Time<Real>>),
    (quality, graphics, options): (
        Res<Quality>,
        Res<Graphics>,
        Res<crate::renderer_options::RendererOptions>,
    ),
    mut lands: ResMut<Lands>,
) {
    let (Some(session), Some(palette)) = (session, palette) else {
        return;
    };
    if pending.is_some() {
        return;
    }
    let libraries = BuildingLibraries {
        quality: options.resolve(
            *quality,
            &graphics,
            crate::renderer_options::Group::Textures,
        ),
        browser: library.as_ref().and_then(|library| assets.get(&library.0)),
        native: native.as_ref().and_then(|library| assets.get(&library.0)),
    };
    let restyle = quality.is_changed()
        || options.is_changed()
        || native.as_ref().is_some_and(|library| library.is_added());
    let now = time.elapsed_secs_f64();
    let mut looked = false;
    let mut room = BUILDINGS_A_FRAME;
    for (index, group) in lands.groups.iter_mut().enumerate() {
        if group.shapes.is_empty() {
            continue;
        }
        let worlds = worlds(&session, index);
        for (place, world) in group.places.iter_mut().zip(worlds) {
            place.stale |= restyle;
            // one place a frame, and none that nobody can see
            if place.shown && !looked && now >= place.next {
                looked = true;
                place.next = now + LOOK;
                let next = BuildingArt::from_world(
                    world,
                    &world.buildings_flat(),
                    scene.ground().origin(),
                    Some(&place.joined),
                );
                if next != place.buildings {
                    place.buildings = next;
                    place.stale = true;
                }
            }
            let more = place.buildings.len().saturating_sub(place.raised).min(room);
            if !place.stale && more == 0 {
                continue;
            }
            room -= more;
            place.stale = false;
            place.raised = (place.raised + more).min(place.buildings.len());
            place.views.parent = Some(place.root);
            place.views.update(
                place.buildings[..place.raised].iter().cloned(),
                &mut commands,
                &palette,
                libraries,
            );
        }
    }
}

fn hide_far_places(
    camera: Single<&Transform, With<Camera3d>>,
    mut lands: ResMut<Lands>,
    mut roots: Query<&mut Visibility>,
) {
    let eye = camera.translation.xz();
    for place in lands.bypass_change_detection().groups.iter_mut().flat_map(|group| &mut group.places) {
        place.shown = eye.distance(place.hall) - place.reach < SIGHT;
        if let Ok(mut visibility) = roots.get_mut(place.root) {
            visibility.set_if_neq(if place.shown {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}
