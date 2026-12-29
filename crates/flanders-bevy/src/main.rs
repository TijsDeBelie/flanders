// A window of its own and no command window beside it; see desktop.rs for where the game prints to.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod achievements;
mod afloat;
mod asset_pack;
mod atmosphere;
mod audio;
mod barks;
mod music;
mod backup;
mod barriers;
mod battle_controls;
mod battle_view;
mod beasts;
mod birds;
mod blocks;
mod building_lod;
mod building_pictures;
mod building_shapes;
mod building_surfaces;
mod building_textures;
mod building_work;
mod camera;
mod camp_art;
mod camp_layout;
mod campaign;
mod castle_editor;
mod cathedral;
mod character_art;
mod chat;
mod close_camera;
mod clothes;
mod colour_grade;
mod companies;
mod confirm;
mod construction;
mod costs;
mod card_memory;
mod covered;
mod crops;
mod deposits;
#[cfg(windows)]
mod desktop;
mod discovery;
mod door_motion;
mod dutch;
mod effects;
mod ending;
mod faith_signs;
mod field;
mod field_art;
mod field_pointer;
mod film;
mod fight;
mod figure;
mod foe_arrow;
mod flag;
mod forest;
mod ghost;
mod ground_tools;
mod goals;
mod garrison;
mod gpu_effects;
mod graphics;
mod grass;
mod great_harbour;
mod great_fair;
mod fair_art;
mod great_place;
mod mercenary_fort;
mod thieves_den;
mod hall_label;
mod idle;
mod ground_material;
mod harbor;
mod help;
mod journal;
mod jests;
mod key_bindings;
mod landmarks;
mod lands_people;
mod lobby;
mod map_layers;
mod march_file;
mod masonry;
mod menu;
mod minimap;
mod mirror;
mod moving_parts;
mod landing;
mod joinery;
mod follow_label;
mod net;
mod news;
mod night;
mod mesh_memory;
mod to_window;
mod opening;
mod orders;
mod outside;
mod pbr_textures;
mod peer;
mod peers;
mod paint_map;
mod parishes;
mod pen;
mod perf;
mod photo;
mod picture_format;
mod placement;
mod portraits;
mod physics_cloth;
mod physics_motion;
mod physics_ragdoll;
mod projectiles;
mod raid_alert;
mod reach;
mod refused_picture;
mod rain;
mod mist;
mod map_art;
mod render_scale;
mod release_notes;
mod growth;
mod register;
mod remains;
mod replay_viewer;
mod report;
mod region_map;
mod renderer_options;
mod roads;
mod roadside;
mod royal_siege;
mod ruins;
mod contact;
mod gpu_profile;
mod prison;
mod code_models;
mod cloth_hall;
mod props;
mod scatter;
mod scenery;
mod scene;
mod save_library;
mod selection_box;
mod session;
mod simclock;
mod wall_hover;
mod wardrobe;
mod wall_wear;
mod window_size;
mod settings;
mod shadow_turns;
mod ships;
mod showcase;
mod sky;
mod steward;
mod sound_device;
mod storage;
mod storm;
mod stroke_ghost;
mod terms;
mod terrain;
mod territories;
mod test_hall;
mod texture_compression;
mod title;
mod together;
mod tooltip;
mod tourney;
mod gore;
mod travellers;
mod ui_fonts;
mod tunnels;
mod ultra_render;
mod update;
mod upgrades;
mod village_report;
mod villager_names;
mod villager_routes;
mod villagers;
mod walls;
mod water;
mod wear;
mod wild;
mod wild_art;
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
    /// Start with the clock running, not paused (moving benchmark shots).
    run: bool,
    seed: Option<u64>,
    village: Option<usize>,
    snapshot: Option<PathBuf>,
    backup: Option<PathBuf>,
    backup_key: Option<String>,
    layout: Option<PathBuf>,
    orders: Option<PathBuf>,
    record_orders: Option<PathBuf>,
    watch_replay: Option<PathBuf>,
    test_hall: bool,
    reference: Option<String>,
    write_snapshot: Option<PathBuf>,
    save: Option<PathBuf>,
    advance: u32,
    benchmark_frames: Option<usize>,
    costs: bool,
    /// Tell what the graphics card's memory is used for.
    memory: bool,
    profile_gpu: bool,
    /// The size of the window in logical pixels.
    window: Option<(u32, u32)>,
    /// Draw the world with fewer pixels, in percent of the width and the height, as the game does by itself when it is slow.
    scale: Option<u8>,
    benchmark_warmup: Option<usize>,
    benchmark_still: bool,
    benchmark_focus: Option<Vec2>,
    capture: Option<PathBuf>,
    /// Where to write a piece of film, and the path of the camera (film.rs).
    film: Option<(PathBuf, String)>,
    siege: bool,
    software: bool,
    full_building_detail: bool,
    placeholder_art: bool,
    inspect: bool,
    live: bool,
    update_assets: bool,
    walk: bool,
    ride: Option<close_camera::Ride>,
    aboard: Option<close_camera::Boarding>,
    /// Holds the camera on its way down to who walks, so many seconds after it left.
    glide: Option<f32>,
    /// How far up or down who walks looks.
    look: f32,
    tourney: bool,
    fair: Option<u32>,
    shoot: bool,
    /// Started again after the graphics card gave up.
    came_back: bool,
    /// The game was started again with plainer graphics, as the graphics card had no memory left.
    less_memory: bool,
    /// Stages a plague and unburied dead in the blood and gore mode, for pictures.
    gore: bool,
    /// Lets dead animals fly in before the camera, for pictures.
    carcasses: bool,
    skip_start_screen: bool,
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
    pointer: Option<Vec2>,
    stroke: Option<(crate::pen::Shape, Vec2)>,
    room: together::StartRoom,
    title_script: Option<title::Script>,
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
                "--run" => options.run = true,
                "--test-hall" => options.test_hall = true,
                "--watch-replay" => {
                    options.watch_replay = Some(args.next().ok_or("--watch-replay needs a path")?.into());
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
                "--ride" => {
                    let way = args.next().and_then(|way| close_camera::Ride::parse(&way));
                    options.ride = Some(way.ok_or("--ride needs still, go, behind or beside")?);
                    options.walk = true;
                }
                "--aboard" => {
                    let ship = args.next().ok_or("--aboard needs a kind of ship, such as cog or \"sailing cog\"")?;
                    options.aboard = Some(close_camera::Boarding::parse(&ship));
                    options.walk = true;
                }
                "--look" => {
                    let look: f32 = args.next().and_then(|look| look.parse().ok()).ok_or("--look needs degrees, below zero for down")?;
                    options.look = look.to_radians();
                }
                "--glide" => {
                    options.glide = Some(args.next().and_then(|held| held.parse().ok()).ok_or("--glide needs seconds")?);
                    options.walk = true;
                }
                "--tourney" => options.tourney = true,
                "--fair" => {
                    options.fair = Some(args.next().and_then(|ticks| ticks.parse().ok()).ok_or("--fair needs how many ticks ago it opened")?);
                }
                "--shoot" => options.shoot = true,
                "--came-back" => options.came_back = true,
                "--less-memory" => options.less_memory = true,
                "--gore" => options.gore = true,
                "--carcasses" => options.carcasses = true,
                "--skip-start-screen" => options.skip_start_screen = true,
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
                "--dutch" => dutch::THIS_RUN.store(true, std::sync::atomic::Ordering::Relaxed),
                "--title-script" => {
                    let steps = args.next().ok_or("--title-script needs steps")?;
                    options.title_script = Some(title::Script::parse(&steps)?);
                }
                "--room" => options.room = together::StartRoom::new_room(),
                "--join" => {
                    options.room = together::StartRoom::Join(
                        args.next().ok_or("--join needs an invite code")?,
                    );
                }
                "--pointer" => {
                    let mut share = || args.next().and_then(|value| value.parse::<f32>().ok());
                    let (Some(x), Some(y)) = (share(), share()) else {
                        return Err("--pointer needs X and Y, in hundredths of the window".into());
                    };
                    options.pointer = Some(Vec2::new(x, y) / 100.0);
                }
                "--stroke" => {
                    let shape = args.next().and_then(|name| pen::Shape::named(&name));
                    let mut share = || args.next()?.parse::<f32>().ok();
                    let (Some(shape), Some(x), Some(y)) = (shape, share(), share()) else {
                        return Err("--stroke needs a shape (line, rectangle, circle...), X and Y".into());
                    };
                    options.stroke = Some((shape, Vec2::new(x, y) / 100.0));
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
                "--hour" => {
                    let hour = args.next().and_then(|hour| hour.parse::<f32>().ok()).filter(|hour| (0.0..24.0).contains(hour));
                    atmosphere::set_photo_phase(Some(hour.ok_or("--hour needs an hour of the day, 0 to 24")? / 24.0));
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
                "--window" => {
                    let mut side = || args.next()?.parse().ok().filter(|side| (320..=7680).contains(side));
                    options.window = Some(side().zip(side()).ok_or("--window needs a width and a height in pixels")?);
                }
                "--scale" => {
                    let percent = args.next().and_then(|n| n.parse().ok()).filter(|n| (50..=100).contains(n));
                    options.scale = Some(percent.ok_or("--scale needs a number from 50 to 100")?);
                }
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
                "--costs" => options.costs = true,
                "--memory" => options.memory = true,
                // As if the graphics card had only so many megabytes of its own.
                "--card-memory" => {
                    let megabytes: u64 = args.next().and_then(|n| n.parse().ok()).ok_or("--card-memory needs megabytes")?;
                    wgpu::hal::vulkan::OWN_MEMORY.store(megabytes << 20, std::sync::atomic::Ordering::Relaxed);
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
                "--film" => {
                    let out = args.next().ok_or("--film needs a file to write to")?;
                    let path = args.next().ok_or("--film needs a path for the camera, or - on foot")?;
                    options.film = Some((out.into(), path));
                }
                "--still" => options.benchmark_still = true,
                "--focus-offset" => {
                    let mut coordinate = || {
                        args.next()
                            .and_then(|value| value.parse::<f32>().ok())
                            .filter(|value| value.is_finite() && value.abs() <= terrain::FARTHEST)
                            .ok_or("--focus-offset needs X and Z in the range -3200 to 3200")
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
                || options.film.is_some()
                || options.benchmark_still)
        {
            return Err("--capture, --warmup, --film and --still need --benchmark".into());
        }
        if options.costs {
            let frames = options.benchmark_frames.as_mut().ok_or("--costs needs --benchmark")?;
            *frames = costs::FRAMES.max(*frames);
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
            .or_else(save_library::last_played)
            .or_else(storage::default_campaign_path)
            .ok_or("Could not locate the native data directory. Supply --save PATH.")?;
        if path.try_exists().map_err(|error| error.to_string())?
            || storage::previous_checkpoint(&path)
                .try_exists()
                .map_err(|error| error.to_string())?
        {
            self.snapshot = Some(path.clone());
        } else {
            self.village = first_site();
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

    /// How to open on the title screen, if this start of the game does.
    fn launch(&mut self, assets: &Path, started: Instant) -> Option<opening::Launch> {
        let plays = self.play
            && !self.inspect
            && self.advance == 0
            && !self.trace_replay
            && self.orders.is_none()
            && self.record_orders.is_none()
            && self.write_snapshot.is_none();
        let save = self.save.take_if(|_| plays)?;
        Some(opening::Launch {
            save,
            saved: self.snapshot.is_some(),
            skip_title: self.skip_start_screen,
            room: std::mem::take(&mut self.room),
            rivals: !self.no_rivals,
            art: !self.placeholder_art,
            update_assets: self.update_assets,
            assets: assets.to_path_buf(),
            started,
        })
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
            if self.play {
                found_at(seed, index)?
            } else {
                let (x, y) = village_origin(seed, index)?;
                World::new(seed, x, y)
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

/// The village site nearest the middle of the map, where a new game starts.
fn first_site() -> Option<usize> {
    village_sites(DEFAULT_SEED)
        .chunks_exact(2)
        .enumerate()
        .min_by(|(_, a), (_, b)| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])))
        .map(|(index, _)| index)
}

fn found_at(seed: u64, site: usize) -> Result<World, String> {
    let (x, y) = village_origin(seed, site)?;
    Ok(if settings::Prefs::load().classic_campaign {
        World::new_legacy(seed, x, y)
    } else {
        let mut world = World::new(seed, x, y);
        world.enable_build_time();
        world
    })
}

/// A new village of a new game.
pub(crate) fn found_village() -> Result<World, String> {
    found_at(DEFAULT_SEED, first_site().ok_or("The map has no village sites.")?)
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

/// The world of a view, a capture or a replay, with what is shown of it.
struct View {
    scene: scene::WorldScene,
    session: Option<session::Session>,
    tape: Option<replay_viewer::Tape>,
    hall: Option<test_hall::TestHall>,
    developer_title: bool,
}

impl View {
    fn insert_into(self, app: &mut App) {
        if let Some(session) = self.session {
            app.insert_non_send(session);
        }
        if let Some(tape) = self.tape {
            app.insert_resource(tape);
        }
        if let Some(hall) = self.hall {
            app.insert_resource(hall);
        }
        if self.developer_title {
            app.init_resource::<session::DeveloperWindowTitle>();
        }
        app.insert_resource(self.scene);
    }
}

/// Loads the world an option chose; nothing if it only had to be inspected.
fn load_view(options: &mut Options, assets: &Path, start: Instant) -> Result<Option<View>, String> {
    let mut tape = options.watch_replay.as_deref().map(replay_viewer::Tape::open).transpose()?;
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
    if let Some(path) = options.write_snapshot.take() {
        fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|err| format!("{}: {err}", path.display()))?;
    }
    let loaded = start.elapsed();
    let state_hash = world.state_hash();
    let tick = world.tick();
    let buildings = world.building_count();
    let name = format!("flanders-{:016x}.glb", snapshot_id(&bytes));
    let reference = options
        .reference
        .take()
        .or_else(|| (!options.live && !options.test_hall && assets.join(&name).is_file()).then_some(name.clone()));
    if let Some(path) = &reference {
        if !assets.join(path).is_file() {
            return Err(format!("missing glTF reference {path}"));
        }
        println!("reference={path}");
    }
    let needs_models = (options.live || options.test_hall) && !options.inspect && !options.placeholder_art;
    let mut fetch_error = None;
    if needs_models && let Err(error) = asset_pack::ensure(assets, options.update_assets, &mut asset_pack::print_progress) {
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
        return Ok(None);
    }

    let session = if options.live {
        let mut session = session::Session::new(world, options.save.take());
        if tape.is_some() {
            session.enter_replay();
        }
        if options.run {
            session.set_running(true);
        }
        if options.play {
            session.save_on_close();
        }
        if options.less_memory {
            session.tell(refused_picture::PLAINER_WORDS.into(), news::Tone::Info);
        } else if options.came_back {
            session.tell("The graphics card had stopped for a moment. Your village goes on from its last save.".into(), news::Tone::Info);
        }
        if !options.no_rivals && options.record_orders.is_none() {
            session.start_campaign();
        }
        if let Some(path) = options.record_orders.take() {
            if !session.is_village() {
                return Err("Native order recording requires a village".into());
            }
            session.record_to(journal::Journal::create(&path)?);
        }
        Some(session)
    } else {
        None
    };
    Ok(Some(View {
        scene,
        session,
        developer_title: !options.play && tape.is_none() && hall.is_none(),
        tape,
        hall,
    }))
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
             Options: --layout JSON, --reference ASSET.glb, --write-snapshot PATH, --advance TICKS, --orders PATH, --record-orders PATH, --benchmark FRAMES, --profile-gpu, --costs, --memory, --window WIDTH HEIGHT, --warmup FRAMES, --capture PNG, --software, --full-building-detail, --placeholder-art, --update-assets, --walk, --graphics low|medium|high|ultra, --no-camera-smoothing, --zoom DISTANCE, --yaw DEGREES, --pitch DEGREES, --no-rivals, --mute, --ghost KIND, --pointer X Y, --stroke SHAPE X Y, --skip-start-screen, --title-script STEPS, --panel build|realm|army|neighbours|village|stock|settings|winter|workers|map|reach|deposits|flow|reserves|demolish|search|market|ruin|people|figures|showcase|fire|animals|road|photo|villagers|battle|flag|menu|together|upgrades|group|place|crown|courtyard|shaded-lane|ruined-arch|ruin-basin|select:KIND, --room, --join INVITE, --inspect, --trace-replay, --live, --save PATH\n\
             Fixed benchmark shots: --still [--focus-offset X Z] [--run]\n\
             flanders-bevy --edit-castle PATH\n\
             Peer replay: --create-peer-key KEY_FILE, --peer-key KEY_FILE\n\
                          --peer-send ADDRESS KEY_FILE REMOTE_PUBLIC SNAPSHOT ORDERS TICKS\n\
                          --peer-receive ADDRESS KEY_FILE REMOTE_PUBLIC SNAPSHOT OUTPUT"
        );
        return Ok(());
    };

    let start = Instant::now();
    let assets = asset_directory()?;
    let mut options = options;
    refused_picture::begin(options.came_back);
    // A game started to play opens on the title screen, or on the loading screen if its village was chosen already;
    // only then is a village loaded (opening.rs). A view, a capture or a replay has its world from the start.
    let launch = options.launch(&assets, start);
    let view = match &launch {
        Some(_) => None,
        None => match load_view(&mut options, &assets, start)? {
            Some(view) => Some(view),
            None => return Ok(()),
        },
    };

    let mut app = App::new();
    // A command aimed at an entity that something else already removed is a bug worth a log line, not a reason to end a
    // player's game (walking into the showcase of the Royal City hit one).
    app.set_error_handler(bevy::ecs::error::warn);
    ultra_render::prepare_app(&mut app);
    if let Some(frames) = options.benchmark_frames {
        let mut after = 0;
        if let Some((out, path)) = options.film.take() {
            app.insert_resource(film::Film::new(out, &path, frames)?).add_plugins(film::FilmPlugin);
            after = film::TAIL;
        }
        app.insert_resource(camera::Benchmark::new(
            frames + after,
            options.benchmark_warmup.unwrap_or(60),
            options.capture.take(),
            options.benchmark_still,
            options.benchmark_focus.unwrap_or_default(),
        ));
    }
    if options.costs {
        app.add_plugins(costs::CostsPlugin);
    }
    if let Some(view) = view {
        view.insert_into(&mut app);
        app.insert_resource(pbr_textures::AssetDirectory(assets.clone()));
    }
    let titled = launch.is_some();
    app.insert_resource(launch.map(opening::Opening::new).unwrap_or_default());
    if options.shoot {
        app.insert_resource(great_fair::Popinjay { alone: true, ..default() });
    }
    if let Some(ticks) = options.fair {
        app.insert_resource(great_fair::Staged(ticks));
    }
    if options.tourney {
        app.insert_resource(tourney::Staged);
    }
    if options.gore {
        app.insert_resource(gore::Staged);
    }
    if options.carcasses {
        app.insert_resource(projectiles::Staged);
    }
    if let Some(script) = options.title_script.take() {
        app.insert_resource(script);
    }
    let chosen = options.quality.or_else(graphics::load);
    if chosen.is_none() {
        app.insert_resource(card_memory::NotChosen);
    }
    app.insert_resource(scene::Graphics {
            software: options.software,
            full_building_detail: options.full_building_detail,
        })
        .insert_resource(chosen.unwrap_or_default())
        .insert_resource(camera::CameraSmoothing(!options.no_camera_smoothing))
        .insert_resource(camera::StartZoom {
            distance: options.zoom,
            yaw: options.yaw,
            pitch: options.pitch,
        })
        .insert_resource(audio::StartMuted(options.mute))
        .insert_resource(close_camera::StartWalking {
            on: options.walk,
            offset: options.benchmark_focus.unwrap_or_default(),
            ride: options.ride,
            aboard: options.aboard,
            glide: options.glide,
            look: options.look,
            shoots: options.shoot,
        })
        .insert_resource(options.panel.unwrap_or_default())
        .insert_resource(ghost::GhostPreview(options.ghost))
        .insert_resource(ghost::HeldPointer(options.pointer))
        .insert_resource(ghost::HeldStroke(options.stroke))
        .insert_resource(options.room)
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
                        resolution: options.window.unwrap_or((1280, 800)).into(),
                        present_mode: if options.benchmark_frames.is_some() {
                            PresentMode::AutoNoVsync
                        } else {
                            PresentMode::AutoVsync
                        },
                        ..default()
                    }),
                    ..default()
                })
                .set(bevy::render::RenderPlugin {
                    render_creation: bevy::render::settings::WgpuSettings {
                        memory_hints: mesh_memory::graphics_memory(),
                        ..default()
                    }
                    .into(),
                    ..default()
                })
                // (late packets of the relays' address checks: the network library calls each of them a warning)
                .set(bevy::log::LogPlugin {
                    filter: format!("{},iroh::protocol=error", bevy::log::DEFAULT_FILTER),
                    ..default()
                })
                // The sound device is opened beside the start of the game, not before it (sound_device.rs).
                .disable::<bevy::audio::AudioPlugin>(),
        )
        .add_plugins((window_size::WindowSizePlugin, sound_device::SoundDevicePlugin, card_memory::CardMemoryPlugin { report: options.memory }))
        .add_systems(Update, window_brand::apply_icon)
        .add_plugins(renderer_options::RendererOptionsPlugin {
            force_preset: options.quality.is_some(),
            // (only to measure: anywhere else it would be kept as the player's own choice)
            scale: options.scale.filter(|_| options.benchmark_frames.is_some()),
        })
        // What the title screen uses too.
        .add_plugins((
            ui_fonts::UiFontsPlugin,
            key_bindings::KeyBindingsPlugin,
            settings::SettingsPlugin,
            dutch::DutchPlugin,
            confirm::ConfirmPlugin,
            achievements::AchievementsPlugin,
            audio::AudioPlugin,
            music::MusicPlugin,
            update::UpdatePlugin,
            pbr_textures::PbrTexturesPlugin,
        ));
    let present = titled.then(|| {
        app.add_plugins((opening::OpeningPlugin, title::TitlePlugin));
        opening::present(&app)
    });
    // The game itself: with a title screen all of it waits for a village.
    app.add_plugins(simclock::SimClockPlugin)
        .add_plugins((render_scale::RenderScalePlugin, refused_picture::RefusedPicturePlugin))
        .add_plugins((landmarks::LandmarkPlugin, cathedral::CathedralPlugin, great_harbour::GreatHarbourPlugin, thieves_den::ThievesDenPlugin, mercenary_fort::MercenaryFortPlugin, great_place::GreatPlacePlugin, masonry::MasonryPlugin))
        .add_plugins((
            ultra_render::UltraRenderPlugin,
            picture_format::PictureFormatPlugin,
            shadow_turns::ShadowTurnsPlugin,
            idle::IdlePlugin,
            afloat::AfloatPlugin,
            building_lod::BuildingLodPlugin,
            covered::CoveredPlugin,
            (mirror::MirrorPlugin, to_window::ToWindowPlugin, mesh_memory::MeshMemoryPlugin),
            raid_alert::RaidAlertPlugin,
            portraits::PortraitsPlugin,
            replay_viewer::ReplayViewerPlugin,
            test_hall::TestHallPlugin,
        ))
        .add_plugins((
            roads::RoadPlugin,
            building_surfaces::BuildingSurfacesPlugin,
            deposits::DepositPlugin,
            ships::ShipPlugin,
            harbor::HarborPlugin,
            graphics::GraphicsPlugin,
            news::NewsPlugin,
            (goals::GoalsPlugin, ending::EndingPlugin),
            (menu::MenuPlugin, report::ReportPlugin),
        ))
        .add_plugins((
            (together::TogetherPlugin, chat::ChatPlugin),
            ghost::GhostPlugin,
            map_layers::MapLayersPlugin,
            (ruins::RuinsPlugin, physics_motion::MotionPlugin),
            effects::EffectsPlugin,
            birds::BirdsPlugin,
            figure::FigurePlugin,
            villagers::VillagersPlugin,
            (
                (beasts::BeastsPlugin, wildlife::WildlifePlugin),
                travellers::TravellersPlugin,
                perf::PerfPlugin,
                photo::PhotoPlugin,
                close_camera::CloseCameraPlugin,
                (
                    door_motion::DoorMotionPlugin,
                    moving_parts::MovingPartsPlugin,
                    landing::LandingPlugin,
                    follow_label::FollowLabelPlugin,
                ),
                flag::FlagPlugin,
                steward::StewardPlugin,
            ),
            (hall_label::HallLabelPlugin, jests::JestsPlugin),
            (pen::PenPlugin, ground_tools::GroundToolsPlugin),
        ))
        .add_plugins((
            (ground_material::GroundMaterialPlugin, paint_map::PaintMapPlugin),
            (
                atmosphere::AtmospherePlugin,
                night::NightPlugin,
                storm::StormPlugin,
                gpu_effects::GpuWeatherPlugin,
            ),
            grass::GrassPlugin,
            (forest::ForestPlugin, scenery::SceneryPlugin, scatter::ScatterPlugin, props::PropsPlugin, contact::ContactPlugin),
            (rain::RainPlugin, mist::MistPlugin),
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
                field::FieldPlugin,
                tourney::TourneyPlugin,
                great_fair::GreatFairPlugin,
                garrison::GarrisonPlugin,
                roadside::RoadsidePlugin,
                (scene::lands::LandsPlugin, fight::FightPlugin, lands_people::LandsPeoplePlugin),
                (foe_arrow::FoeArrowPlugin, wall_hover::WallHoverPlugin),
                (remains::RemainsPlugin, gore::GorePlugin, tunnels::TunnelsPlugin, wear::WearPlugin),
                field_pointer::FieldPointerPlugin,
                (wild::WildPlugin, territories::TerritoriesPlugin, parishes::ParishPlugin, faith_signs::FaithSignsPlugin),
                battle_view::BattleViewPlugin,
                (terms::TermsPlugin, tooltip::TooltipPlugin),
            ),
            projectiles::ProjectilePlugin,
            help::HelpPlugin,
            construction::ConstructionPlugin,
        ));
    if options.profile_gpu {
        // After the render plugin, so its sub-app is there to record into.
        app.add_plugins(gpu_profile::GpuProfilePlugin);
    }
    if let Some(present) = present {
        opening::hold(&mut app, &present);
    }
    let end = app.run();
    // (a log that stops without this line is one of a game that was cut off)
    info!("Belfry closed: {end:?}");
    if let Some(words) = refused_picture::last_words(&end) {
        if let Some(village) = refused_picture::left_off() {
            // (saved as the app closed)
            return save_library::spawn_again(&village);
        }
        if refused_picture::plainer() {
            return save_library::spawn_title(None);
        }
        return Err(dutch::say(words).into_owned());
    }
    if let Some(village) = opening::returns_to_title() {
        // The village was saved as the app closed.
        save_library::spawn_title(village.as_deref())?;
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
    // Set when nobody reads what the game prints: an error is then shown.
    #[cfg(windows)]
    let log = desktop::settle_output();
    #[cfg(windows)]
    let shown = log.clone();
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        print(panic);
        if refused_picture::starts_again(panic) {
            return;
        }
        #[cfg(windows)]
        if let Some(log) = &shown {
            desktop::show_error(&format!("Belfry closed unexpectedly.\n\nLog: {}", log.display()));
        }
    }));
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            #[cfg(windows)]
            if log.is_some() {
                desktop::show_error(&message);
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod start_tests {
    use super::*;

    /// Bevy checks only when a system first runs that its queries do not overlap, and then ends the game. This looks at every system of these plugins without running it.
    fn check(name: &str, plugin: impl Plugin) {
        let mut app = App::new();
        plugin.build(&mut app);
        let labels: Vec<_> = app.world().resource::<bevy::ecs::schedule::Schedules>().iter().map(|(_, schedule)| schedule.label()).collect();
        for label in labels {
            app.world_mut().schedule_scope(label, |world, schedule| {
                if let Err(error) = schedule.initialize(world) {
                    panic!("{name}, {label:?}: {error:?}");
                }
            });
        }
    }

    #[test]
    fn no_system_asks_for_the_same_thing_twice() {
        check("ghosts", ghost::GhostPlugin);
        check("reports", report::ReportPlugin);
        check("map", map_layers::MapLayersPlugin);
        check("villagers", villagers::VillagersPlugin);
        check("titles over the halls", hall_label::HallLabelPlugin);
        check("raids", raid_alert::RaidAlertPlugin);
        check("guards", garrison::GarrisonPlugin);
        check("fights", fight::FightPlugin);
        check("moving parts", moving_parts::MovingPartsPlugin);
        check("landing", landing::LandingPlugin);
        check("follow label", follow_label::FollowLabelPlugin);
        check("roadside", roadside::RoadsidePlugin);
        check("other places", scene::lands::LandsPlugin);
        check("people of other places", lands_people::LandsPeoplePlugin);
        check("arrow to raiders", foe_arrow::FoeArrowPlugin);
        check("wall brush", wall_hover::WallHoverPlugin);
        check("remains", remains::RemainsPlugin);
        check("gore", gore::GorePlugin);
        check("tunnels", tunnels::TunnelsPlugin);
        check("worn paths", wear::WearPlugin);
        check("battles", battle_view::BattleViewPlugin);
    }
}
