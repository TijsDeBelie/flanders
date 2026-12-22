mod asset_pack;
mod atmosphere;
mod audio;
mod barks;
mod music;
mod backup;
mod battle_controls;
mod birds;
mod building_surfaces;
mod building_textures;
mod building_work;
mod camera;
mod campaign;
mod castle_editor;
mod character_art;
mod close_camera;
mod colour_grade;
mod companies;
mod confirm;
mod construction;
mod crops;
mod deposits;
mod door_motion;
mod effects;
mod figure;
mod flag;
mod forest;
mod ghost;
mod goals;
mod gpu_effects;
mod graphics;
mod grass;
mod ground_material;
mod harbor;
mod help;
mod intro;
mod journal;
mod key_bindings;
mod landmarks;
mod map_layers;
mod march_file;
mod menu;
mod minimap;
mod net;
mod news;
mod night;
mod orders;
mod pbr_textures;
mod peer;
mod pen;
mod perf;
mod photo;
mod physics_cloth;
mod physics_motion;
mod physics_ragdoll;
mod projectiles;
mod raid_alert;
mod rain;
mod render_scale;
mod replay_viewer;
mod region_map;
mod renderer_options;
mod roads;
mod royal_siege;
mod ruins;
mod contact;
mod gpu_profile;
mod props;
mod scatter;
mod scene;
mod save_library;
mod selection_box;
mod session;
mod simclock;
mod window_size;
mod settings;
mod ships;
mod showcase;
mod sky;
mod steward;
mod storage;
mod storm;
mod terrain;
mod test_hall;
mod texture_compression;
mod together;
mod travellers;
mod ui_fonts;
mod ultra_render;
mod update;
mod village_report;
mod villager_names;
mod villagers;
mod walls;
mod water;
mod wildlife;
mod window_brand;

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use bevy::{asset::AssetPlugin, prelude::*, window::PresentMode};
use game_core::{World, village_sites};

const DEFAULT_SEED: u64 = 1337;

#[derive(Default)]
struct Options {
    play: bool,
    seed: Option<u64>,
    village: Option<usize>,
    snapshot: Option<PathBuf>,
    backup: Option<PathBuf>,
    backup_key: Option<String>,
    layout: Option<PathBuf>,
    orders: Option<PathBuf>,
    record_orders: Option<PathBuf>,
    watch_replay: Option<PathBuf>,
    view_village: Option<String>,
    test_hall: bool,
    reference: Option<String>,
    write_snapshot: Option<PathBuf>,
    save: Option<PathBuf>,
    advance: u32,
    benchmark_frames: Option<usize>,
    profile_gpu: bool,
    benchmark_warmup: Option<usize>,
    benchmark_still: bool,
    benchmark_focus: Option<Vec2>,
    capture: Option<PathBuf>,
    siege: bool,
    software: bool,
    full_building_detail: bool,
    placeholder_art: bool,
    inspect: bool,
    live: bool,
    update_assets: bool,
    walk: bool,
    trace_replay: bool,
    quality: Option<graphics::Quality>,
    no_camera_smoothing: bool,
    zoom: Option<f32>,
    yaw: Option<f32>,
    pitch: Option<f32>,
    no_rivals: bool,
    mute: bool,
    panel: Option<construction::StartPanel>,
    ghost: Option<u8>,
    room: together::StartRoom,
}

impl Options {
    fn parse(arguments: Vec<String>) -> Result<Option<Self>, String> {
        let mut options = Self {
            play: arguments.is_empty(),
            ..Self::default()
        };
        let mut args = arguments.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => return Ok(None),
                "--play" => options.play = true,
                "--test-hall" => options.test_hall = true,
                "--watch-replay" => {
                    options.watch_replay = Some(args.next().ok_or("--watch-replay needs a path")?.into());
                }
                "--view-village" => {
                    options.view_village = Some(args.next().ok_or("--view-village needs a name")?);
                }
                "--seed" => {
                    let seed = args.next().ok_or("--seed needs a number")?;
                    options.seed = Some(seed.parse().map_err(|_| "invalid seed")?);
                }
                "--village" => {
                    let site = args.next().ok_or("--village needs a site index")?;
                    options.village = Some(site.parse().map_err(|_| "invalid site index")?);
                }
                "--snapshot" => {
                    options.snapshot = Some(args.next().ok_or("--snapshot needs a path")?.into());
                }
                "--import-backup" => {
                    options.backup =
                        Some(args.next().ok_or("--import-backup needs a path")?.into());
                }
                "--backup-key" => {
                    options.backup_key =
                        Some(args.next().ok_or("--backup-key needs a storage key")?);
                }
                "--layout" => {
                    options.layout = Some(args.next().ok_or("--layout needs a JSON path")?.into());
                }
                "--orders" => {
                    options.orders = Some(args.next().ok_or("--orders needs a path")?.into());
                }
                "--record-orders" => {
                    options.record_orders =
                        Some(args.next().ok_or("--record-orders needs a path")?.into());
                }
                "--reference" => {
                    options.reference = Some(args.next().ok_or("--reference needs an asset path")?);
                }
                "--write-snapshot" => {
                    options.write_snapshot =
                        Some(args.next().ok_or("--write-snapshot needs a path")?.into());
                }
                "--save" => {
                    options.save = Some(args.next().ok_or("--save needs a path")?.into());
                }
                "--siege" => options.siege = true,
                "--software" => options.software = true,
                "--full-building-detail" => options.full_building_detail = true,
                "--placeholder-art" => options.placeholder_art = true,
                "--live" => options.live = true,
                "--update-assets" => options.update_assets = true,
                "--walk" => options.walk = true,
                "--trace-replay" => options.trace_replay = true,
                "--graphics" => {
                    let name = args
                        .next()
                        .ok_or("--graphics needs low, medium, high or ultra")?;
                    options.quality = Some(
                        graphics::Quality::parse(&name)
                            .ok_or("--graphics needs low, medium, high or ultra")?,
                    );
                }
                "--no-camera-smoothing" => options.no_camera_smoothing = true,
                "--no-rivals" => options.no_rivals = true,
                "--mute" => options.mute = true,
                "--room" => options.room = together::StartRoom::Host,
                "--join" => {
                    options.room = together::StartRoom::Join(
                        args.next().ok_or("--join needs an invite code")?,
                    );
                }
                "--ghost" => {
                    let kind = args.next().ok_or("--ghost needs a building kind")?;
                    options.ghost =
                        Some(kind.parse().map_err(|_| "--ghost needs a building kind")?);
                }
                "--panel" => {
                    let name = args.next().ok_or("--panel needs a panel name")?;
                    options.panel =
                        Some(construction::StartPanel::parse(&name).ok_or(
                            "--panel needs build, realm, army, neighbours, village, stock, settings, winter, workers, map, reach, deposits, flow, reserves, menu or together",
                        )?);
                }
                "--zoom" => {
                    let distance = args.next().ok_or("--zoom needs a camera distance")?;
                    options.zoom = Some(
                        distance
                            .parse::<f32>()
                            .ok()
                            .filter(|d| (18.0..=1150.0).contains(d))
                            .ok_or("--zoom needs a distance from 18 to 1150")?,
                    );
                }
                "--yaw" => {
                    let degrees = args.next().ok_or("--yaw needs an angle in degrees")?;
                    options.yaw = Some(
                        degrees
                            .parse::<f32>()
                            .ok()
                            .filter(|d| d.is_finite())
                            .ok_or("--yaw needs an angle in degrees")?
                            .to_radians(),
                    );
                }
                "--pitch" => {
                    let degrees = args.next().ok_or("--pitch needs an angle in degrees")?;
                    options.pitch = Some(
                        degrees
                            .parse::<f32>()
                            .ok()
                            .filter(|d| (2.0..=83.0).contains(d))
                            .ok_or("--pitch needs an angle from 2 to 83 degrees")?
                            .to_radians(),
                    );
                }
                "--advance" => {
                    let ticks = args.next().ok_or("--advance needs a tick count")?;
                    options.advance = ticks
                        .parse::<u32>()
                        .ok()
                        .filter(|&n| n <= 10_000)
                        .ok_or("invalid tick count")?;
                }
                "--profile-gpu" => options.profile_gpu = true,
                "--benchmark" => {
                    let frames = args.next().ok_or("--benchmark needs a frame count")?;
                    options.benchmark_frames = Some(
                        frames
                            .parse::<usize>()
                            .ok()
                            .filter(|n| (1..=100_000).contains(n))
                            .ok_or("invalid benchmark frame count")?,
                    );
                }
                "--warmup" => {
                    let frames = args.next().ok_or("--warmup needs a frame count")?;
                    options.benchmark_warmup = Some(
                        frames
                            .parse::<usize>()
                            .ok()
                            .filter(|&n| n <= 10_000)
                            .ok_or("invalid warmup frame count")?,
                    );
                }
                "--capture" => {
                    let path = PathBuf::from(args.next().ok_or("--capture needs a PNG path")?);
                    if path.extension().and_then(|ext| ext.to_str()) != Some("png") {
                        return Err("--capture needs a .png output path".into());
                    }
                    options.capture = Some(path);
                }
                "--still" => options.benchmark_still = true,
                "--focus-offset" => {
                    let mut coordinate = || {
                        args.next()
                            .and_then(|value| value.parse::<f32>().ok())
                            .filter(|value| value.is_finite() && value.abs() <= 480.0)
                            .ok_or("--focus-offset needs X and Z in the range -480 to 480")
                    };
                    options.benchmark_focus = Some(Vec2::new(coordinate()?, coordinate()?));
                }
                "--inspect" => options.inspect = true,
                _ => return Err(format!("unknown option {arg}")),
            }
        }
        // Options that only tune the game (graphics, sound, camera, rooms, captures) still
        // start the local village; only choosing a world or a developer view does not.
        let chooses_a_view = options.seed.is_some()
            || options.village.is_some()
            || options.snapshot.is_some()
            || options.backup.is_some()
            || options.layout.is_some()
            || options.siege
            || options.live
            || options.inspect
            || options.reference.is_some()
            || options.write_snapshot.is_some()
            || options.orders.is_some()
            || options.record_orders.is_some()
            || options.watch_replay.is_some()
            || options.test_hall
            || options.save.is_some()
            || options.advance > 0
            || options.trace_replay
            || options.benchmark_frames.is_some();
        if !chooses_a_view {
            options.play = true;
        }
        if options.view_village.is_some()
            && (options.watch_replay.is_none() || options.panel.is_some() || options.ghost.is_some())
        {
            return Err("--view-village requires a replay snapshot and its own display.".into());
        }
        if options.test_hall && (options.play || options.seed.is_some() || options.village.is_some()
            || options.snapshot.is_some() || options.backup.is_some() || options.layout.is_some()
            || options.siege || options.live || options.save.is_some() || options.reference.is_some()
            || options.watch_replay.is_some() || options.orders.is_some() || options.advance > 0
            || !matches!(options.room, together::StartRoom::None))
        {
            return Err("--test-hall already selects a read-only display.".into());
        }
        if options.watch_replay.is_some() {
            if options.play || options.seed.is_some() || options.village.is_some()
                || options.snapshot.is_some() || options.backup.is_some() || options.layout.is_some()
                || options.siege || options.reference.is_some() || options.save.is_some()
                || options.orders.is_some() || options.record_orders.is_some() || options.advance > 0
                || !matches!(options.room, together::StartRoom::None)
            {
                return Err("--watch-replay already selects a read-only village".into());
            }
            options.live = !options.inspect;
            options.no_rivals = true;
        }
        if options.play {
            options.select_local_campaign()?;
        }
        if options.snapshot.is_some()
            && (options.seed.is_some()
                || options.siege
                || options.village.is_some()
                || options.layout.is_some())
        {
            return Err("choose a generated city or an existing snapshot".into());
        }
        if options.siege && options.village.is_some() {
            return Err("--siege needs the Royal City".into());
        }
        if options.layout.is_some() && options.village.is_some() {
            return Err("--layout needs the Royal City".into());
        }
        if options.backup.is_some()
            && (options.snapshot.is_some()
                || options.seed.is_some()
                || options.siege
                || options.village.is_some()
                || options.layout.is_some())
        {
            return Err("--import-backup already selects the village source".into());
        }
        if options.backup.is_none() && options.backup_key.is_some() {
            return Err("--backup-key needs --import-backup".into());
        }
        if options.live && (options.reference.is_some() || options.inspect) {
            return Err("live mode requires an interactive scene built from the world".into());
        }
        if options.save.is_some() && !options.live {
            return Err("--save needs --live".into());
        }
        if options.record_orders.is_some() && !options.live {
            return Err("--record-orders needs --live".into());
        }
        if let (Some(journal), Some(snapshot)) = (&options.record_orders, &options.save)
            && [snapshot.clone(), storage::previous_checkpoint(snapshot)]
                .iter()
                .any(|slot| {
                    journal == slot
                        || output_slot(journal).is_some_and(|path| output_slot(slot) == Some(path))
                })
        {
            return Err("The order journal and snapshot need different paths".into());
        }
        if options.benchmark_frames.is_none()
            && (options.capture.is_some()
                || options.benchmark_warmup.is_some()
                || options.benchmark_still)
        {
            return Err("--capture, --warmup and --still need --benchmark".into());
        }
        if options.benchmark_focus.is_some() && !options.benchmark_still {
            return Err("--focus-offset needs --still".into());
        }
        Ok(Some(options))
    }

    fn select_local_campaign(&mut self) -> Result<(), String> {
        if self.seed.is_some()
            || self.village.is_some()
            || self.snapshot.is_some()
            || self.layout.is_some()
            || self.backup.is_some()
            || self.siege
            || self.benchmark_frames.is_some()
            || self.reference.is_some()
        {
            return Err("--play uses the saved local village or starts a new one".into());
        }
        let path = self
            .save
            .take()
            .or_else(storage::default_campaign_path)
            .ok_or("Could not locate the native data directory. Supply --save PATH.")?;
        if path.try_exists().map_err(|error| error.to_string())?
            || storage::previous_checkpoint(&path)
                .try_exists()
                .map_err(|error| error.to_string())?
        {
            self.snapshot = Some(path.clone());
        } else {
            let sites = village_sites(DEFAULT_SEED);
            self.village = sites
                .chunks_exact(2)
                .enumerate()
                .min_by(|(_, a), (_, b)| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])))
                .map(|(index, _)| index);
        }
        if !self.inspect {
            self.live = true;
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("{}: {error}", parent.display()))?;
            }
            self.save = Some(path);
        }
        Ok(())
    }

    fn load_world(&self) -> Result<(World, Vec<u8>), String> {
        if let Some(path) = self.backup.as_deref() {
            let world = backup::restore(path, self.backup_key.as_deref())?;
            let bytes = world.snapshot();
            return Ok((world, bytes));
        }
        if let Some(path) = &self.snapshot {
            return storage::load_checkpoint(path);
        }
        let seed = self.seed.unwrap_or(DEFAULT_SEED);
        let mut world = if self.test_hall {
            World::new(seed, 0, 0)
        } else if let Some(path) = self.layout.as_deref() {
            let file =
                fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
            let layout: [i32; 9] = serde_json::from_reader(file)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            World::preview_royal_castle(seed, &layout)
                .ok_or_else(|| format!("invalid Crown castle layout {}", path.display()))?
        } else if let Some(index) = self.village {
            let (x, y) = village_origin(seed, index)?;
            if self.play && settings::Prefs::load().classic_campaign {
                World::new_legacy(seed, x, y)
            } else {
                let mut world = World::new(seed, x, y);
                if self.play {
                    world.enable_build_time();
                }
                world
            }
        } else {
            World::royal_city(seed)
        };
        if self.siege {
            if world.royal_assault(&[100, 60, 55, 50, 12, 16], 1, 0) != 0 {
                return Err("could not start the reference siege".into());
            }
            for _ in 0..8 {
                world.royal_step();
            }
        }
        let bytes = world.snapshot();
        Ok((world, bytes))
    }
}

fn village_origin(seed: u64, index: usize) -> Result<(i32, i32), String> {
    let sites = village_sites(seed);
    let site = sites.chunks_exact(2).nth(index).ok_or_else(|| {
        format!(
            "site {index} is outside the {} village sites for seed {seed}",
            sites.len() / 2
        )
    })?;
    let round = |value: f32| (f64::from(value) + 0.5).floor() as i32;
    Ok((round(site[0]), round(site[1])))
}

/// Identity of the reference's source bytes, independent of the runtime that reads them.
fn snapshot_id(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

fn asset_directory() -> Result<PathBuf, String> {
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    if let Some(path) = env::var_os("FLANDERS_ASSETS") {
        return Ok(cwd.join(path));
    }
    if let Ok(exe) = env::current_exe()
        && let Some(parent) = exe.parent()
        && parent.join("assets").is_dir()
    {
        let adjacent = parent.join("assets");
        if adjacent.join(scene::MODEL_LIBRARY).is_file()
            || !cwd.join("assets").join(scene::MODEL_LIBRARY).is_file()
        {
            return Ok(adjacent);
        }
    }
    Ok(cwd.join("assets"))
}

fn run() -> Result<(), String> {
    // An update downloaded last time is installed before anything is loaded.
    if update::install_staged() {
        return Ok(());
    }
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    if let Some(result) = peer::dispatch(&arguments) {
        return result;
    }
    if arguments.first().is_some_and(|argument| argument == "--convert-browser-replay") {
        let (path, key) = match arguments.as_slice() {
            [_, path] => (path, None),
            [_, path, flag, key] if flag == "--backup-key" => (path, Some(key.as_str())),
            _ => return Err("Usage: flanders-bevy --convert-browser-replay PATH [--backup-key KEY]".into()),
        };
        let recording = replay_viewer::convert_browser(Path::new(path), key)?;
        println!("{}", recording.display());
        return Ok(());
    }
    if arguments
        .first()
        .is_some_and(|argument| argument == "--edit-castle")
    {
        return match arguments.as_slice() {
            [_, path] => castle_editor::run(PathBuf::from(path)),
            _ => Err("Usage: flanders-bevy --edit-castle PATH".into()),
        };
    }
    let Some(options) = Options::parse(arguments)? else {
        println!(
            "flanders-bevy [--seed NUMBER] [--siege | --village SITE] | [--snapshot PATH] | [--import-backup PATH [--backup-key KEY]]\n\
             Without a world or view option, or with --play, play the local saved village.\n\
             flanders-bevy --watch-replay PATH\n\
             flanders-bevy --test-hall\n\
             flanders-bevy --convert-browser-replay PATH [--backup-key KEY]\n\
             Options: --layout JSON, --reference ASSET.glb, --write-snapshot PATH, --advance TICKS, --orders PATH, --record-orders PATH, --benchmark FRAMES, --profile-gpu, --warmup FRAMES, --capture PNG, --software, --full-building-detail, --placeholder-art, --update-assets, --walk, --graphics low|medium|high|ultra, --no-camera-smoothing, --zoom DISTANCE, --yaw DEGREES, --pitch DEGREES, --no-rivals, --mute, --ghost KIND, --panel build|realm|army|neighbours|village|stock|settings|winter|workers|map|reach|deposits|flow|reserves|demolish|search|market|ruin|intro|people|figures|showcase|fire|animals|road|photo|villagers|battle|flag|menu|together|courtyard|shaded-lane|ruined-arch|ruin-basin|select:KIND, --room, --join INVITE, --inspect, --trace-replay, --live, --save PATH\n\
             Fixed benchmark shots: --still [--focus-offset X Z]\n\
             flanders-bevy --edit-castle PATH\n\
             Peer replay: --create-peer-key KEY_FILE, --peer-key KEY_FILE\n\
                          --peer-send ADDRESS KEY_FILE REMOTE_PUBLIC SNAPSHOT ORDERS TICKS\n\
                          --peer-receive ADDRESS KEY_FILE REMOTE_PUBLIC SNAPSHOT OUTPUT"
        );
        return Ok(());
    };

    let start = Instant::now();
    let mut tape = options.watch_replay.as_deref().map(replay_viewer::Tape::open).transpose()?;
    if let Some(name) = options.view_village.clone()
        && let Some(tape) = &mut tape
    {
        tape.for_village(name)?;
    }
    let (mut world, mut bytes) = if let Some(tape) = &mut tape {
        let bytes = tape.snapshot(0)?;
        let world = game_core::world_restore(&bytes).ok_or("The replay starts with an invalid village.")?;
        (world, bytes)
    } else {
        options.load_world()?
    };
    if options.advance > 0 || options.trace_replay || options.orders.is_some() {
        let history = options
            .orders
            .as_deref()
            .map(orders::read)
            .transpose()?
            .unwrap_or_default();
        let kind = session::WorldKind::of(&world);
        let end = world
            .tick()
            .checked_add(u64::from(options.advance))
            .ok_or("replay tick overflow")?;
        orders::replay(&mut world, kind, end, history, options.trace_replay)?;
    }
    if options.advance > 0 || options.orders.is_some() {
        bytes = world.snapshot();
    }
    if let Some(path) = options.write_snapshot {
        fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|err| format!("{}: {err}", path.display()))?;
    }
    let loaded = start.elapsed();
    let state_hash = world.state_hash();
    let tick = world.tick();
    let buildings = world.building_count();
    let assets = asset_directory()?;
    let name = format!("flanders-{:016x}.glb", snapshot_id(&bytes));
    let reference = options
        .reference
        .or_else(|| (!options.live && !options.test_hall && assets.join(&name).is_file()).then_some(name.clone()));
    if let Some(path) = &reference {
        if !assets.join(path).is_file() {
            return Err(format!("missing glTF reference {path}"));
        }
        println!("reference={path}");
    }
    let needs_models = (options.live || options.test_hall) && !options.inspect && !options.placeholder_art;
    let mut fetch_error = None;
    if needs_models && let Err(error) = asset_pack::ensure(&assets, options.update_assets) {
        fetch_error = Some(error);
    }
    let use_models = assets.join(scene::MODEL_LIBRARY).is_file();
    if needs_models && !use_models {
        return Err(format!(
            "The original building and tree library is missing at {}.{} Install the packaged assets, or set FLANDERS_ASSETS to the directory containing {}. Use --placeholder-art for geometry debugging.",
            assets.join(scene::MODEL_LIBRARY).display(),
            fetch_error
                .map(|error| format!(" Downloading it failed: {error}"))
                .unwrap_or_default(),
            scene::MODEL_LIBRARY,
        ));
    }
    let mut scene = scene::WorldScene::from_world(&world, reference, !options.live, use_models);
    let hall = options.test_hall.then(test_hall::TestHall::load).transpose()?;
    if let Some(hall) = &hall {
        scene.prepare_test_hall(hall);
    } else if !options.inspect {
        scene.extend_horizon(&world);
    }
    println!(
        "tick={tick} state_hash={state_hash} buildings={buildings} reference_name={name} world_ms={:.1} scene_data_ms={:.1}",
        loaded.as_secs_f64() * 1000.0,
        (start.elapsed() - loaded).as_secs_f64() * 1000.0,
    );
    if options.inspect {
        return Ok(());
    }

    let mut app = App::new();
    // A command aimed at an entity that something else already removed is a bug worth a log line, not a reason to end a
    // player's game (walking into the showcase of the Royal City hit one).
    app.set_error_handler(bevy::ecs::error::warn);
    ultra_render::prepare_app(&mut app);
    if let Some(frames) = options.benchmark_frames {
        app.insert_resource(camera::Benchmark::new(
            frames,
            options.benchmark_warmup.unwrap_or(60),
            options.capture,
            options.benchmark_still,
            options.benchmark_focus.unwrap_or_default(),
        ));
    }
    if options.live {
        let mut session = session::Session::new(world, options.save);
        if tape.is_some() {
            session.enter_replay();
        }
        if options.play {
            session.save_on_close();
        }
        if !options.no_rivals && options.record_orders.is_none() {
            session.start_campaign();
        }
        if let Some(path) = options.record_orders {
            if !session.is_village() {
                return Err("Native order recording requires a village".into());
            }
            session.record_to(journal::Journal::create(&path)?);
        }
        app.insert_non_send(session);
    }
    let reviewing = tape.is_some();
    if let Some(tape) = tape {
        app.insert_resource(tape);
    }
    let showing_hall = hall.is_some();
    if let Some(hall) = hall {
        app.insert_resource(hall);
    }
    if !options.play && !reviewing && !showing_hall {
        app.init_resource::<session::DeveloperWindowTitle>();
    }
    app.insert_resource(scene)
        .insert_resource(scene::Graphics {
            software: options.software,
            full_building_detail: options.full_building_detail,
        })
        .insert_resource(options.quality.unwrap_or_else(graphics::load))
        .insert_resource(camera::CameraSmoothing(!options.no_camera_smoothing))
        .insert_resource(camera::StartZoom {
            distance: options.zoom,
            yaw: options.yaw,
            pitch: options.pitch,
        })
        .insert_resource(audio::StartMuted(options.mute))
        .insert_resource(close_camera::StartWalking(options.walk))
        .insert_resource(pbr_textures::AssetDirectory(assets.clone()))
        .insert_resource(options.panel.unwrap_or_default())
        .insert_resource(ghost::GhostPreview(options.ghost))
        .insert_resource(options.room)
        .insert_resource(intro::ShowIntro(
            options.play && options.benchmark_frames.is_none(),
        ))
        .insert_resource(ClearColor(Color::srgb_u8(185, 205, 224)))
        .insert_resource(atmosphere::noon_ambient())
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: window_brand::TITLE.into(),
                        resolution: (1280, 800).into(),
                        present_mode: if options.benchmark_frames.is_some() {
                            PresentMode::AutoNoVsync
                        } else {
                            PresentMode::AutoVsync
                        },
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins((simclock::SimClockPlugin, window_size::WindowSizePlugin))
        .add_systems(Update, window_brand::apply_icon)
        .add_plugins(renderer_options::RendererOptionsPlugin {
            force_preset: options.quality.is_some(),
        })
        .add_plugins(render_scale::RenderScalePlugin)
        .add_plugins(landmarks::LandmarkPlugin)
        .add_plugins((
            ultra_render::UltraRenderPlugin,
            key_bindings::KeyBindingsPlugin,
            raid_alert::RaidAlertPlugin,
            replay_viewer::ReplayViewerPlugin,
            test_hall::TestHallPlugin,
        ))
        .add_plugins((
            ui_fonts::UiFontsPlugin,
            roads::RoadPlugin,
            building_surfaces::BuildingSurfacesPlugin,
            deposits::DepositPlugin,
            ships::ShipPlugin,
            harbor::HarborPlugin,
            graphics::GraphicsPlugin,
            news::NewsPlugin,
            audio::AudioPlugin,
            music::MusicPlugin,
            goals::GoalsPlugin,
            menu::MenuPlugin,
        ))
        .add_plugins((
            pbr_textures::PbrTexturesPlugin,
            together::TogetherPlugin,
            update::UpdatePlugin,
            ghost::GhostPlugin,
            settings::SettingsPlugin,
            map_layers::MapLayersPlugin,
            confirm::ConfirmPlugin,
            (ruins::RuinsPlugin, physics_motion::MotionPlugin),
            effects::EffectsPlugin,
            birds::BirdsPlugin,
            figure::FigurePlugin,
            villagers::VillagersPlugin,
            (
                wildlife::WildlifePlugin,
                travellers::TravellersPlugin,
                perf::PerfPlugin,
                photo::PhotoPlugin,
                close_camera::CloseCameraPlugin,
                door_motion::DoorMotionPlugin,
                flag::FlagPlugin,
                steward::StewardPlugin,
            ),
            intro::IntroPlugin,
            pen::PenPlugin,
        ))
        .add_plugins((
            ground_material::GroundMaterialPlugin,
            (
                atmosphere::AtmospherePlugin,
                night::NightPlugin,
                storm::StormPlugin,
                gpu_effects::GpuWeatherPlugin,
            ),
            grass::GrassPlugin,
            (forest::ForestPlugin, scatter::ScatterPlugin, props::PropsPlugin, contact::ContactPlugin),
            rain::RainPlugin,
            water::WaterPlugin,
            scene::ScenePlugin,
            camera::OrbitPlugin,
            colour_grade::ColourGradePlugin,
            minimap::MinimapPlugin,
            session::SessionPlugin,
            (
                battle_controls::BattleControlsPlugin,
                companies::CompaniesPlugin,
                selection_box::SelectionBoxPlugin,
            ),
            projectiles::ProjectilePlugin,
            help::HelpPlugin,
            construction::ConstructionPlugin,
        ));
    if options.profile_gpu {
        // After the render plugin, so its sub-app is there to record into.
        app.add_plugins(gpu_profile::GpuProfilePlugin);
    }
    let result = app.run();
    if result.is_error() {
        return Err("the native viewer exited with an error".into());
    }
    Ok(())
}

fn output_slot(path: &Path) -> Option<PathBuf> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Some(fs::canonicalize(parent).ok()?.join(path.file_name()?))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
