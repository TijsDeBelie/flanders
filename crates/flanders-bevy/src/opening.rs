//! From starting the game to standing in a village.
//!
//! A game started to play opens on the title screen (title.rs) with no village behind it. Everything a village needs is
//! made ready in the background meanwhile: the check of the asset pack, the models and photo textures, and the village
//! the player most likely goes on with. A choice then shows the loading screen, and the cover lifts once the village is
//! complete, so nothing pops into place.
//!
//! The title screen and the game are one app. The game's own systems are held back until there is a village: `hold`
//! gives each of them the condition that `WorldScene` exists, and gives the engine's start-up systems the opposite one.
//! When a village arrives the start-up schedules run a second time, and then only the game's part of them does anything.
//! Views, captures and replays start with their world in place and never come here.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread::JoinHandle,
    time::Instant,
};

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState, RenderAssetUsages},
    ecs::{
        schedule::{BoxedCondition, ConditionWithAccess, InternedScheduleLabel, ScheduleLabel, Schedules, SystemKey},
        system::IntoSystem,
    },
    gltf::{GltfLoaderSettings, GltfMaterial, GltfMesh},
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        render_resource::PipelineCache,
    },
    tasks::{Task, block_on, futures_lite::future::poll_once},
};

use crate::{
    asset_pack,
    graphics::Quality,
    lobby::{self, Lobby},
    pbr_textures::{AssetDirectory, PhotoSets},
    renderer_options::{Group, RendererOptions},
    save_library,
    scene::{self, Graphics, WorldScene},
    session::Session,
    storage,
    together::StartRoom,
};

/// The village a game opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Village {
    Saved(PathBuf),
    New,
}

/// How this start of the game was asked for.
#[derive(Clone)]
pub(crate) struct Launch {
    /// The save to go on with, or where a first village will be kept.
    pub save: PathBuf,
    /// Whether there is a village in it.
    pub saved: bool,
    /// Straight to the loading screen: the village was chosen before (in the game's own menus).
    pub skip_title: bool,
    /// The room to go into with it.
    pub room: StartRoom,
    pub rivals: bool,
    /// Use the asset pack; without it the plain stand-in shapes are drawn.
    pub art: bool,
    pub update_assets: bool,
    pub assets: PathBuf,
    pub started: Instant,
}

/// A village ready to be played.
struct Package {
    session: Session,
    scene: WorldScene,
    /// The room it was founded in, when we are there already.
    lobby: Option<Lobby>,
}

/// Carries a finished village from the thread that opened it to the main one.
struct Handover(Result<Package, String>);

// SAFETY: a village has caches that count their users without atomics (`Rc`), so it may not be used from two threads at
// once. It never is: the thread that made it hands over everything it made and ends, and `Opening` only takes the
// village out with `JoinHandle::join`, after that thread (and what it kept for itself) is gone.
unsafe impl Send for Handover {}

struct Job {
    village: Village,
    /// The room a new village is founded for.
    room: StartRoom,
    work: JoinHandle<Handover>,
    since: Instant,
    /// What it is busy with, when that takes a while.
    doing: lobby::Progress,
}

impl Job {
    fn start(village: Village, room: &StartRoom, launch: &Launch) -> Self {
        let (wanted, rivals, art) = (village.clone(), launch.rivals, launch.art);
        // A saved village knows its room itself.
        let room = if village == Village::New { room.clone() } else { StartRoom::None };
        let doing = lobby::Progress::default();
        let (into, tell) = (room.clone(), doing.clone());
        let work = std::thread::spawn(move || Handover(open(&wanted, &into, rivals, art, &tell)));
        Self { village, room, work, since: Instant::now(), doing }
    }

    fn is_for(&self, village: &Village, room: &StartRoom) -> bool {
        self.village == *village && (*village != Village::New || self.room == *room)
    }

    /// Lets go of a village nobody chose, on a thread that waits for it: see `Handover`.
    fn discard(self) {
        std::thread::spawn(move || drop(self.work.join()));
    }
}

fn open(
    village: &Village,
    room: &StartRoom,
    rivals: bool,
    art: bool,
    doing: &lobby::Progress,
) -> Result<Package, String> {
    let started = Instant::now();
    let mut lobby = None;
    let (world, save) = match (village, room) {
        (Village::Saved(path), _) => (storage::load_checkpoint(path)?.0, Some(path.clone())),
        // The others are there already: a place for this village has to be found first.
        (Village::New, StartRoom::Join(code)) => {
            let invite = crate::net::Invite::decode(code)?;
            let seed = crate::together::seed_of(&invite.world).ok_or("That is not a Flanders invite.")?;
            let name = crate::together::player_name(&crate::settings::Prefs::load().name);
            let found =
                lobby::enter(lobby::link(), &crate::net::own_id(), &name, invite, seed, lobby::PATIENCE, doing)?;
            let site = lobby::sites(seed).iter().position(|&site| site == found.site);
            let world = crate::found_at(seed, site.ok_or("There is no such place on this land.")?)?;
            lobby = Some(found);
            (world, None)
        }
        (Village::New, _) => (crate::found_village()?, None),
    };
    let mut scene = WorldScene::from_world(&world, None, false, art);
    scene.extend_horizon(&world);
    let mut session = Session::new(world, save);
    // The paths of the armies are kept per thread, so the main one gets its own copy, made alongside.
    session.prepare_navigation();
    if room.world().is_some() {
        // (the game asks for it in its first frame, and here nobody waits for it)
        lobby::rules(session.world().map_seed());
    }
    match room.world().filter(|_| *village == Village::New) {
        Some(room) => session.enter_room(&room, &crate::net::own_id()),
        None if rivals => session.start_campaign(),
        None => {}
    }
    info!("Opened {village:?} in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
    Ok(Package { session, scene, lobby })
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) enum Stage {
    Title,
    /// A village was chosen and is being opened.
    Loading,
    /// It stands behind the cover: models, textures and shaders are being finished.
    Raising,
    /// The cover lifts.
    Revealing,
    #[default]
    Done,
}

/// The asset pack's state.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pack {
    Checking,
    Downloading { received: u64, total: Option<u64> },
    Ready,
    Failed(String),
}

#[derive(Resource, Default)]
pub(crate) struct Opening {
    stage: Stage,
    launch: Option<Launch>,
    jobs: Vec<Job>,
    chosen: Option<Village>,
    /// Where a newly founded village is kept.
    slot: Option<PathBuf>,
    room: StartRoom,
    /// Why the title is back after a village was chosen.
    notice: Option<String>,
    pack: Option<Pack>,
    pack_job: Option<JoinHandle<Result<(), String>>>,
    received: Arc<Mutex<Option<(u64, Option<u64>)>>>,
    since: Option<Instant>,
    /// Whether the title's painting is in view. Reading the game's art waits for it: the first picture comes first.
    picture: bool,
    shaders: usize,
    /// Frames in a row in which nothing was left to do.
    calm: u32,
    progress: f32,
    message: &'static str,
}

/// The village that goes into a room: the one founded for it before, or else a new one. Never one that
/// grew up alone, because everybody in a room starts from nothing.
pub(crate) fn village_for(room: &StartRoom) -> Option<Village> {
    let world = room.world()?;
    Some(save_library::village_of_room(&world).map_or(Village::New, Village::Saved))
}

impl Opening {
    pub(crate) fn new(launch: Launch) -> Self {
        // Asked for a room: that is the choice made, too.
        let mut chosen = launch.skip_title || launch.room != StartRoom::None;
        let mut first = if launch.saved { Village::Saved(launch.save.clone()) } else { Village::New };
        let mut slot = (!launch.saved).then(|| launch.save.clone());
        let mut notice = None;
        let mut room = launch.room.clone();
        match village_for(&room) {
            Some(village) => {
                first = village;
                if first == Village::New && slot.is_none() {
                    match save_library::new_slot() {
                        Ok(path) => slot = Some(path),
                        Err(error) => (chosen, notice) = (false, Some(error)),
                    }
                }
            }
            None if room != StartRoom::None => {
                (chosen, notice) = (false, Some("That is not a Flanders invite.".into()));
            }
            // A village of a room goes back into it, also when it starts again on the same ground.
            None => room = save_library::room_of(&launch.save).map_or(StartRoom::None, StartRoom::Again),
        }
        let mut opening = Self {
            stage: if chosen { Stage::Loading } else { Stage::Title },
            slot,
            notice,
            chosen: chosen.then(|| first.clone()),
            room: if chosen { room } else { StartRoom::None },
            since: Some(Instant::now()),
            pack: Some(if launch.art { Pack::Checking } else { Pack::Ready }),
            launch: Some(launch),
            ..default()
        };
        opening.fetch_pack();
        // Most games go on with the last village: it is ready by the time the player has read the menu.
        let room = opening.room.clone();
        opening.prepare(first, &room);
        opening
    }

    /// Whether the title or the loading screen is over the game.
    pub(crate) fn covers(&self) -> bool {
        self.stage != Stage::Done
    }

    pub(crate) fn picture(&self) -> bool {
        self.picture
    }

    pub(crate) fn show_picture(&mut self) {
        self.picture = true;
        if let Some(launch) = &self.launch {
            info!("The title is there {:.0} ms after the start", launch.started.elapsed().as_secs_f64() * 1000.0);
        }
    }

    /// Shaders still being compiled.
    pub(crate) fn shaders(&self) -> usize {
        self.shaders
    }

    #[cfg(test)]
    pub(crate) fn for_tests(saved: bool) -> Self {
        Self { stage: Stage::Title, launch: Some(test_launch(saved)), ..default() }
    }

    pub(crate) fn stage(&self) -> Stage {
        self.stage
    }

    pub(crate) fn launch(&self) -> Option<&Launch> {
        self.launch.as_ref()
    }

    pub(crate) fn pack(&self) -> Option<&Pack> {
        self.pack.as_ref()
    }

    pub(crate) fn chosen(&self) -> Option<&Village> {
        self.chosen.as_ref()
    }

    /// How far the loading is, from 0 to 1, and what it is doing.
    pub(crate) fn progress(&self) -> (f32, &'static str) {
        (self.progress, self.message)
    }

    pub(crate) fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    fn fetch_pack(&mut self) {
        let Some(launch) = self.launch.clone().filter(|launch| launch.art) else { return };
        let received = self.received.clone();
        self.pack = Some(Pack::Checking);
        self.pack_job = Some(std::thread::spawn(move || {
            asset_pack::ensure(&launch.assets, launch.update_assets, &mut |bytes, total| {
                asset_pack::print_progress(bytes, total);
                if let Ok(mut received) = received.lock() {
                    *received = Some((bytes, total));
                }
            })?;
            if launch.assets.join(scene::MODEL_LIBRARY).is_file() {
                Ok(())
            } else {
                Err("The game's models are missing.".into())
            }
        }));
    }

    pub(crate) fn retry_pack(&mut self) {
        if matches!(self.pack, Some(Pack::Failed(_))) {
            self.fetch_pack();
        }
    }

    /// Starts opening a village in the background, unless that is going on already.
    fn prepare(&mut self, village: Village, room: &StartRoom) {
        let Some(launch) = &self.launch else { return };
        if !self.jobs.iter().any(|job| job.is_for(&village, room)) {
            self.jobs.push(Job::start(village, room, launch));
        }
    }

    /// The village the player chose, as it is being opened.
    fn job(&self) -> Option<usize> {
        let village = self.chosen.as_ref()?;
        self.jobs.iter().position(|job| job.is_for(village, &self.room))
    }

    /// The player's choice: from here on the loading screen is up.
    pub(crate) fn enter(&mut self, village: Village, room: StartRoom) -> Result<(), String> {
        if self.stage != Stage::Title {
            return Ok(());
        }
        if village == Village::New && self.slot.is_none() {
            self.slot = Some(save_library::new_slot()?);
        }
        self.room = match (&village, room) {
            (Village::Saved(path), StartRoom::None) => {
                save_library::room_of(path).map_or(StartRoom::None, StartRoom::Again)
            }
            (_, room) => room,
        };
        let room = self.room.clone();
        self.prepare(village.clone(), &room);
        self.chosen = Some(village);
        self.stage = Stage::Loading;
        self.since = Some(Instant::now());
        self.progress = 0.0;
        self.message = "Opening the village";
        Ok(())
    }

    fn back_to_title(&mut self, why: String) {
        warn!("{why}");
        self.notice = Some(why);
        self.stage = Stage::Title;
        self.chosen = None;
    }
}

/// The models of the pack while the title screen is up, once they are complete.
#[derive(Resource, Default)]
pub(crate) struct EarlyModels {
    pub models: Option<Handle<Gltf>>,
    pub buildings: Option<Handle<Gltf>>,
    loading: Vec<Reading>,
    native_asked: bool,
    /// Held so that they are not read twice.
    others: Vec<UntypedHandle>,
}

/// A file of models on its way: read, then its textures filtered, each on a thread of its own.
#[derive(Default)]
struct Reading {
    path: &'static str,
    handle: Handle<Gltf>,
    begun: bool,
    over: bool,
    textures: Vec<Task<(AssetId<Image>, Image)>>,
    collected: bool,
    meshes: Vec<Handle<Mesh>>,
}

impl EarlyModels {
    fn load(&mut self, server: &AssetServer, path: &'static str) {
        // Nothing goes to the graphics card by itself: the textures do once they have their mipmaps, and the meshes a
        // few at a time (see `preload`), or once they are shown (see `mesh_memory`).
        let handle: Handle<Gltf> = server
            .load_builder()
            .with_settings(|settings: &mut GltfLoaderSettings| {
                settings.load_materials = RenderAssetUsages::MAIN_WORLD;
                settings.load_meshes = RenderAssetUsages::MAIN_WORLD;
            })
            .load(path);
        self.others.push(handle.clone().untyped());
        self.loading.push(Reading { path, handle, ..default() });
    }

    /// Whether this file is not ready for use yet; the village waits for it.
    pub(crate) fn reads(&self, path: &str) -> bool {
        self.loading.iter().any(|state| state.path == path)
    }
}

/// Shaders still being compiled, counted where the renderer runs.
#[derive(Resource, Clone, Default)]
struct Compiling(Arc<AtomicUsize>);

pub(crate) struct OpeningPlugin;

impl Plugin for OpeningPlugin {
    fn build(&self, app: &mut App) {
        let compiling = Compiling::default();
        app.init_resource::<EarlyModels>()
            .insert_resource(compiling.clone())
            .add_systems(Update, (count_shaders, follow_pack, preload, measure).chain().run_if(covered))
            .add_systems(Last, advance.run_if(covered));
        app.sub_app_mut(RenderApp)
            .insert_resource(compiling)
            .add_systems(Render, count_pipelines.in_set(RenderSystems::Cleanup));
    }
}

pub(crate) fn covered(opening: Res<Opening>) -> bool {
    opening.covers()
}

fn count_pipelines(cache: Res<PipelineCache>, compiling: Res<Compiling>) {
    compiling.0.store(cache.waiting_pipelines().count(), Ordering::Relaxed);
}

fn count_shaders(mut opening: ResMut<Opening>, compiling: Res<Compiling>) {
    opening.shaders = compiling.0.load(Ordering::Relaxed);
}

/// The systems of the engine and of what the title screen needs, told apart from the game's by `hold`.
pub(crate) struct Present(HashSet<(InternedScheduleLabel, SystemKey)>);

fn systems(app: &App) -> impl Iterator<Item = (InternedScheduleLabel, SystemKey)> + '_ {
    app.world().resource::<Schedules>().iter().flat_map(|(_, schedule)| {
        let label = schedule.label();
        schedule.graph().systems.iter().map(move |(key, _, _)| (label, key))
    })
}

pub(crate) fn present(app: &App) -> Present {
    Present(systems(app).collect())
}

const START_UP: [fn() -> InternedScheduleLabel; 3] =
    [|| PreStartup.intern(), || Startup.intern(), || PostStartup.intern()];

fn condition<M>(system: impl IntoSystem<(), bool, M, System: ReadOnlySystem>) -> ConditionWithAccess {
    let condition: BoxedCondition = Box::new(IntoSystem::into_system(system));
    ConditionWithAccess::new(condition)
}

/// Lets every system added since `present` wait for a village.
pub(crate) fn hold(app: &mut App, present: &Present) {
    let start_up = START_UP.map(|label| label());
    let all: Vec<_> = systems(app).collect();
    let mut schedules = app.world_mut().resource_mut::<Schedules>();
    for (label, key) in all {
        let engine = present.0.contains(&(label, key));
        let condition = match (engine, start_up.contains(&label)) {
            (false, _) => condition(resource_exists::<WorldScene>),
            (true, true) => condition(not(resource_exists::<WorldScene>)),
            (true, false) => continue,
        };
        if let Some(conditions) = schedules
            .get_mut(label)
            .and_then(|schedule| schedule.graph_mut().systems.get_conditions_mut(key))
        {
            conditions.push(condition);
        }
    }
}

fn follow_pack(mut commands: Commands, mut opening: ResMut<Opening>) {
    if !opening.picture {
        return;
    }
    if opening.pack_job.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(job) = opening.pack_job.take()
    {
        let result = job.join().unwrap_or_else(|_| Err("Fetching the game's art stopped unexpectedly.".into()));
        opening.pack = Some(match result {
            Ok(()) => Pack::Ready,
            Err(error) => {
                warn!("{error}");
                Pack::Failed(error)
            }
        });
        if opening.pack == Some(Pack::Ready)
            && let Some(launch) = &opening.launch
        {
            commands.insert_resource(AssetDirectory(launch.assets.clone()));
        }
    } else if opening.pack_job.is_some() {
        let received = opening.received.lock().ok().and_then(|received| *received);
        if let Some((received, total)) = received {
            let now = Some(Pack::Downloading { received, total });
            if opening.pack != now {
                opening.pack = now;
            }
        }
    }
}

/// Reads the pack's models while the player is still choosing.
fn preload(
    opening: Res<Opening>,
    directory: Option<Res<AssetDirectory>>,
    server: Res<AssetServer>,
    files: Res<Assets<Gltf>>,
    materials: Res<Assets<GltfMaterial>>,
    (parts, mut meshes, mut images): (Res<Assets<GltfMesh>>, ResMut<Assets<Mesh>>, ResMut<Assets<Image>>),
    mut early: ResMut<EarlyModels>,
    (quality, graphics, options): (Res<Quality>, Res<Graphics>, Res<RendererOptions>),
) {
    let Some(directory) = directory.filter(|_| opening.pack == Some(Pack::Ready)) else { return };
    let early = &mut *early;
    if opening.stage != Stage::Revealing && early.others.is_empty() {
        early.load(&server, scene::MODEL_LIBRARY);
        for path in ["vegetation/trees.glb", crate::character_art::PERSON_PACK] {
            if directory.0.join(path).is_file() {
                early.others.push(server.load::<Gltf>(path).untyped());
            }
        }
    }
    if !early.native_asked
        && matches!(opening.stage, Stage::Title | Stage::Loading)
        && options.resolve(*quality, &graphics, Group::Textures) != Quality::Low
        && directory.0.join(scene::NATIVE_BUILDINGS).is_file()
    {
        early.native_asked = true;
        early.load(&server, scene::NATIVE_BUILDINGS);
    }
    for state in &mut early.loading {
        let handle = state.handle.clone();
        match (server.load_state(&handle), server.recursive_dependency_load_state(&handle)) {
            (LoadState::Failed(_), _) | (_, RecursiveDependencyLoadState::Failed(_)) => state.over = true,
            (LoadState::Loaded, RecursiveDependencyLoadState::Loaded) => {
                if !state.begun
                    && let Some(file) = files.get(&handle)
                {
                    state.begun = true;
                    state.textures = crate::building_textures::prepare_beside(file, &materials, &mut images, u32::MAX);
                }
                // Few at a time: each goes to the graphics card in the same frame.
                let mut taken = 0;
                state.textures.retain_mut(|task| {
                    if taken == 12 {
                        return true;
                    }
                    let Some((id, image)) = block_on(poll_once(task)) else { return true };
                    taken += 1;
                    if let Err(error) = images.insert(id, image) {
                        warn!("A model texture was lost: {error}");
                    }
                    false
                });
                if state.begun && state.textures.is_empty() && !state.collected {
                    state.collected = true;
                    if state.path != scene::NATIVE_BUILDINGS
                        && let Some(file) = files.get(&handle)
                    {
                        let parts = file.meshes.iter().filter_map(|mesh| parts.get(mesh));
                        state.meshes = parts.flat_map(|mesh| &mesh.primitives).map(|part| part.mesh.clone()).collect();
                    }
                }
                let mut bytes = 0;
                for _ in 0..MESHES {
                    if bytes > MESH_BYTES {
                        break;
                    }
                    let Some(part) = state.meshes.pop() else { break };
                    if let Some(mut mesh) = meshes.get_mut(&part) {
                        mesh.asset_usage = RenderAssetUsages::default();
                        bytes += mesh.get_vertex_buffer_size() + mesh.get_index_buffer_bytes().map_or(0, <[u8]>::len);
                    }
                }
                state.over = state.collected && state.meshes.is_empty();
            }
            _ => {}
        }
        if state.over {
            info!("Read {}", state.path);
            if state.path == scene::NATIVE_BUILDINGS {
                early.buildings = Some(handle);
            } else {
                early.models = Some(handle);
            }
        }
    }
    early.loading.retain(|state| !state.over);
}

/// How much of the models goes to the graphics card in one frame: all of it at once is a picture that stands still.
const MESH_BYTES: usize = 24 << 20;
const MESHES: usize = 400;

/// What is left to do before the cover can lift, as a share of the whole and in words.
#[allow(clippy::too_many_arguments)]
fn measure(
    mut opening: ResMut<Opening>,
    early: Res<EarlyModels>,
    photos: Res<PhotoSets>,
    (quality, graphics, options): (Res<Quality>, Res<Graphics>, Res<RendererOptions>),
    models: Option<Res<scene::PendingModels>>,
    native: Option<Res<scene::PendingNativeBuildings>>,
    forest: Option<Res<crate::forest::PendingForest>>,
    ships: Option<Res<crate::ships::PendingShips>>,
    room: Option<Res<crate::mesh_memory::MeshRoom>>,
) {
    if !matches!(opening.stage, Stage::Loading | Stage::Raising) {
        return;
    }
    let art = opening.launch.as_ref().is_some_and(|launch| launch.art);
    let raised = opening.stage == Stage::Raising;
    let village = if raised {
        1.0
    } else {
        // Opening one takes two to three seconds; the bar slows down rather than stand still.
        let waited = opening.job().map_or(0.0, |job| opening.jobs[job].since.elapsed().as_secs_f32());
        1.0 - (-waited / 1.6).exp()
    };
    // (finding the others takes as long as it takes)
    let doing = opening
        .job()
        .map(|job| &opening.jobs[job])
        .filter(|job| !raised && !job.work.is_finished())
        .and_then(|job| *job.doing.lock().ok()?);
    let read = if !art || early.models.is_some() || (raised && models.is_none()) { 1.0 } else { 0.0 };
    let textures = options.resolve(*quality, &graphics, Group::Textures);
    // Until the models are read nobody knows which photo textures they need.
    let unknown = art && (opening.pack != Some(Pack::Ready) || (read < 1.0 && textures != Quality::Low));
    let painted = if unknown { 0.0 } else { photos.fraction_prepared(textures) };
    let standing = raised && models.is_none() && native.is_none() && forest.is_none() && ships.is_none();
    let shaders = opening.shaders;
    let calm = standing && painted >= 1.0 && shaders == 0 && room.is_none_or(|room| !room.behind);
    opening.calm = if calm { opening.calm + 1 } else { 0 };
    let last = if standing { 1.0 - (shaders as f32 / 60.0).min(1.0) * 0.8 } else { 0.0 };
    let made = 0.26 * village + 0.14 * read + 0.36 * painted + 0.24 * last;
    let (made, message) = match &opening.pack {
        Some(Pack::Downloading { received, total }) => {
            let share = total.map_or(0.5, |total| *received as f32 / total.max(1) as f32);
            (share * 0.6, "Fetching the game's art")
        }
        Some(Pack::Checking) if !raised && village > 0.95 => (made, "Checking the game's art"),
        _ if doing.is_some() => (made.min(0.6), doing.unwrap_or_default()),
        _ if village < 1.0 => (made, "Waking the village"),
        _ if read < 1.0 || !standing && painted > 0.7 => (made, "Raising houses and walls"),
        _ if painted < 1.0 => (made, "Laying thatch, brick and stone"),
        _ => (made, "Lighting the hearths"),
    };
    opening.progress = opening.progress.max(made.min(0.99));
    opening.message = message;
}

/// Moves from one stage to the next. Runs last in a frame, with the whole world at hand.
fn advance(world: &mut World) {
    let mut opening = world.resource_mut::<Opening>();
    match opening.stage {
        Stage::Title | Stage::Done => {}
        Stage::Loading => {
            if let Some(Pack::Failed(error)) = opening.pack.clone() {
                opening.back_to_title(error);
                return;
            }
            let Some(at) = opening.job() else {
                opening.back_to_title("The village could not be opened.".into());
                return;
            };
            // The menu has made way for the loading screen before the busy moment of setting the village up.
            let settled = opening.since.is_none_or(|since| since.elapsed().as_secs_f32() > 0.45);
            if !settled || opening.pack != Some(Pack::Ready) || !opening.jobs[at].work.is_finished() {
                return;
            }
            let job = opening.jobs.swap_remove(at);
            for other in opening.jobs.drain(..) {
                other.discard();
            }
            let Package { mut session, scene, lobby } = match job.work.join() {
                Ok(Handover(Ok(package))) => package,
                Ok(Handover(Err(error))) => {
                    opening.back_to_title(format!("That village could not be opened. {error}"));
                    return;
                }
                Err(_) => {
                    opening.back_to_title("Something went wrong while opening that village.".into());
                    return;
                }
            };
            if job.village == Village::New
                && let Some(slot) = opening.slot.take()
            {
                if let Err(error) = save_library::set_room(&slot, opening.room.world().as_deref()) {
                    warn!("Could not keep the room with the village: {error}");
                }
                session.keep_at(slot);
            }
            session.save_on_close();
            opening.stage = Stage::Raising;
            opening.calm = 0;
            opening.since = Some(Instant::now());
            let mut room = std::mem::take(&mut opening.room);
            if let Some(lobby) = lobby
                && let Some(mut together) = world.get_resource_mut::<crate::together::Together>()
            {
                together.adopt(lobby);
                room = StartRoom::None;
            }
            if matches!(room, StartRoom::None) {
                lobby::cool_down();
            } else {
                world.insert_resource(room);
            }
            world.insert_resource(scene);
            world.insert_non_send(session);
            let started = Instant::now();
            for label in START_UP {
                world.run_schedule(label());
            }
            info!("Set the village up in {:.0} ms", started.elapsed().as_secs_f64() * 1000.0);
        }
        Stage::Raising => {
            let waited = opening.since.map_or(0.0, |since| since.elapsed().as_secs_f32());
            // Something that never finishes must not keep the player out.
            if opening.calm >= 5 || waited > 60.0 {
                if opening.calm < 5 {
                    warn!("Not everything was ready after {waited:.0} s; showing the village");
                }
                opening.stage = Stage::Revealing;
                opening.progress = 1.0;
                opening.message = "The gate is open";
                opening.since = Some(Instant::now());
                if let Some(launch) = &opening.launch {
                    info!("The village is ready {:.0} ms after the start", launch.started.elapsed().as_secs_f64() * 1e3);
                }
                if let Some(mut session) = world.get_non_send_mut::<Session>() {
                    session.set_running(true);
                }
            }
        }
        Stage::Revealing => {
            if opening.since.is_none_or(|since| since.elapsed().as_secs_f32() > REVEAL_SECONDS) {
                opening.stage = Stage::Done;
                world.remove_resource::<EarlyModels>();
            }
        }
    }
}

/// How long the cover takes to lift.
pub(crate) const REVEAL_SECONDS: f32 = 0.9;

/// How far the cover has lifted, from 0 to 1.
pub(crate) fn lifted(opening: &Opening) -> f32 {
    match opening.stage {
        Stage::Revealing => {
            opening.since.map_or(1.0, |since| (since.elapsed().as_secs_f32() / REVEAL_SECONDS).min(1.0))
        }
        Stage::Done => 1.0,
        _ => 0.0,
    }
}

#[cfg(test)]
fn test_launch(saved: bool) -> Launch {
    Launch {
        save: PathBuf::new(),
        saved,
        skip_title: false,
        room: StartRoom::None,
        rivals: false,
        art: false,
        update_assets: false,
        assets: PathBuf::new(),
        started: Instant::now(),
    }
}

/// Set by the game's menu: once this village is saved and closed, the title screen opens again.
static BACK_TO_TITLE: OnceLock<Option<PathBuf>> = OnceLock::new();

/// `village` is the save to go on with there.
pub(crate) fn return_to_title(village: Option<PathBuf>) {
    let _ = BACK_TO_TITLE.set(village);
}

/// Closes the village for the start screen: main.rs opens that once the village is saved and closed.
pub(crate) fn leave_for_title(session: &crate::session::Session, exit: &mut MessageWriter<AppExit>) {
    return_to_title(session.checkpoint_path().map(std::path::Path::to_path_buf));
    exit.write(AppExit::Success);
}

pub(crate) fn returns_to_title() -> Option<&'static Option<PathBuf>> {
    BACK_TO_TITLE.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Default)]
    struct Ran(Vec<&'static str>);

    fn note(name: &'static str) -> impl Fn(ResMut<Ran>) + Clone {
        move |mut ran: ResMut<Ran>| ran.0.push(name)
    }

    #[test]
    fn the_game_waits_for_a_village_and_the_engine_starts_once() {
        let mut app = App::new();
        app.init_resource::<Ran>()
            .init_schedule(PreStartup)
            .add_systems(Startup, note("engine start"))
            .add_systems(Update, note("engine"));
        let engine = present(&app);
        app.add_systems(PostStartup, note("game start")).add_systems(Update, note("game"));
        hold(&mut app, &engine);
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, ["engine start", "engine", "engine"]);
        app.world_mut().resource_mut::<Ran>().0.clear();
        let village = crate::found_village().unwrap();
        app.insert_resource(WorldScene::from_world(&village, None, false, false));
        for label in START_UP {
            app.world_mut().run_schedule(label());
        }
        assert_eq!(app.world().resource::<Ran>().0, ["game start"]);
        app.world_mut().resource_mut::<Ran>().0.clear();
        app.update();
        let mut ran = app.world().resource::<Ran>().0.clone();
        ran.sort_unstable();
        assert_eq!(ran, ["engine", "game"]);
    }

    #[test]
    fn a_village_opened_on_another_thread_plays_on_here() {
        let job = Job::start(Village::New, &StartRoom::None, &test_launch(false));
        let Ok(Handover(Ok(package))) = job.work.join() else { panic!("no village") };
        let mut here = crate::found_village().unwrap();
        let there = package.session.world();
        assert_eq!(there.state_hash(), here.state_hash());
        // The same steps give the same village as one founded on this thread.
        let mut moved = game_core::world_restore(&there.snapshot()).unwrap();
        for _ in 0..200 {
            here.step();
            moved.step();
        }
        assert_eq!(moved.state_hash(), here.state_hash());
    }
}
