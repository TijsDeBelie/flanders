#![allow(deprecated)] // Interaction gives the replay controls their hit areas.

use std::{
    fs::{self, File, OpenOptions},
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, SyncSender},
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};

use bevy::{
    prelude::*,
    ui::{FocusPolicy, RelativeCursorPosition},
};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};

use crate::{session::Session, storage};

const MAGIC: &[u8; 8] = b"FLREPL01";
const MAX_COMPRESSED_FRAME: usize = 16 * 1024 * 1024;
const MAX_SNAPSHOT: usize = 64 * 1024 * 1024;
const MAX_FRAMES: usize = 30_000;

pub(crate) struct Recording {
    sender: Option<SyncSender<Box<game_core::World>>>,
    worker: Option<JoinHandle<Result<PathBuf, String>>>,
    recorded: Option<u64>,
    last_frame: std::time::Instant,
}

impl Recording {
    pub(crate) fn start() -> Result<Self, String> {
        Self::begin(&replay_directory()?, "village")
    }

    /// A recording in this folder; the name gets the time behind its first word.
    pub(crate) fn begin(directory: &Path, name: &str) -> Result<Self, String> {
        let (path, draft, file) = new_replay_file(directory, name)?;
        // (a copy of the village is sooner made than its saved form: that is left to the other thread)
        let (sender, receiver) = mpsc::sync_channel::<Box<game_core::World>>(2);
        let worker = std::thread::spawn(move || {
            let write = || -> std::io::Result<()> {
                let mut file = BufWriter::new(file);
                file.write_all(MAGIC)?;
                for world in receiver.into_iter().take(MAX_FRAMES) {
                    write_frame(&mut file, world.tick(), &world.snapshot())?;
                }
                file.flush()?;
                file.get_ref().sync_all()?;
                drop(file);
                fs::rename(&draft, &path)
            };
            match write() {
                Ok(()) => Ok(path),
                Err(error) => {
                    let _ = fs::remove_file(draft);
                    Err(format!("Could not write the replay ({error})."))
                }
            }
        });
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
            recorded: None,
            last_frame: std::time::Instant::now(),
        })
    }

    pub(crate) fn capture(&mut self, world: &game_core::World, revision: u64) {
        if self.recorded == Some(revision)
            || (self.recorded.is_some() && self.last_frame.elapsed().as_millis() < 250)
        {
            return;
        }
        if let Some(sender) = &self.sender
            && sender.try_send(Box::new(world.clone())).is_ok()
        {
            self.recorded = Some(revision);
            self.last_frame = std::time::Instant::now();
        }
    }

    /// Nothing more to record: the file is finished off on its own (`is_done`).
    pub(crate) fn close(&mut self) {
        self.sender.take();
    }

    pub(crate) fn is_done(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub(crate) fn finish(mut self) -> Result<PathBuf, String> {
        self.sender.take();
        self.worker
            .take()
            .ok_or("The replay is already saved.")?
            .join()
            .map_err(|_| "The replay writer stopped unexpectedly.")?
    }

    pub(crate) fn finish_at(
        self,
        world: &game_core::World,
        revision: u64,
    ) -> Result<PathBuf, String> {
        if self.recorded != Some(revision)
            && let Some(sender) = &self.sender
        {
            let _ = sender.send(Box::new(world.clone()));
        }
        self.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_frames_seek_to_exact_snapshots() {
        let path = std::env::temp_dir().join(format!(
            "flanders-test-{}.flanders-replay",
            std::process::id()
        ));
        let mut world = game_core::World::new(1337, 0, 0);
        let start = world.snapshot();
        world.step();
        let end = world.snapshot();
        let mut encoded = MAGIC.to_vec();
        write_frame(&mut encoded, 0, &start).unwrap();
        write_frame(&mut encoded, 1, &end).unwrap();
        fs::write(&path, encoded).unwrap();
        let mut tape = Tape::open(&path).unwrap();
        assert_eq!(tape.snapshot(1).unwrap(), end);
        assert_eq!(tape.snapshot(0).unwrap(), start);
        drop(tape);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn fights_are_kept_by_name_and_the_oldest_forgotten() {
        let folder = std::env::temp_dir().join(format!("flanders-fights-{}", std::process::id()));
        let world = game_core::World::new(1337, 0, 0);
        let mut made = Vec::new();
        for (day, name) in [(3, "Ghent"), (5, ""), (6, "St. Omer/2"), (8, "Ypres"), (9, "Lille")] {
            let mut recording = Recording::begin(&folder, &Fight::file_name(1337, day, name)).unwrap();
            recording.capture(&world, 1);
            recording.close();
            made.push(recording.finish().unwrap());
        }
        assert!(fights(&folder, 7).is_empty(), "the fights of another land");
        let titles: Vec<_> = fights(&folder, 1337).into_iter().map(|fight| fight.title).collect();
        assert_eq!(titles, [
            "Your attack on Lille, day 9",
            "Your attack on Ypres, day 8",
            "Your attack on St Omer2, day 6",
            "The attack on your village, day 5",
        ]);
        forget_old_fights(&folder);
        assert!(!made[0].exists() && made[1..].iter().all(|path| path.exists()));
        assert_eq!(Tape::open(&made[4]).unwrap().title, "Your attack on Lille, day 9");
        fs::remove_dir_all(folder).unwrap();
    }
}

/// How many fights are kept to watch again.
pub(crate) const FIGHTS: usize = 4;

/// A fight that can be watched again.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fight {
    pub title: String,
    pub path: PathBuf,
}

impl Fight {
    /// What the file of a fight is called: the land it was in, the day, and whom we attacked (nobody: they attacked us).
    pub(crate) fn file_name(seed: u64, day: u64, name: &str) -> String {
        let name: String = name.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(40).collect();
        format!("fight-{seed:x}-{day}-{name}")
    }

    /// Reads that name again, if the path has one: the time it was made, the land, and the fight.
    fn read(path: &Path) -> Option<(u128, u64, Self)> {
        if path.extension()? != "flanders-replay" {
            return None;
        }
        let mut parts = path.file_stem()?.to_str()?.splitn(5, '-');
        if parts.next()? != "fight" {
            return None;
        }
        let stamp = parts.next()?.parse().ok()?;
        let seed = u64::from_str_radix(parts.next()?, 16).ok()?;
        let day: u64 = parts.next()?.parse().ok()?;
        let title = match parts.next()? {
            "" => format!("The attack on your village, day {day}"),
            name => format!("Your attack on {name}, day {day}"),
        };
        Some((stamp, seed, Self { title, path: path.to_owned() }))
    }
}

/// Every fight in this folder, the last one first.
fn all_fights(directory: &Path) -> Vec<(u128, u64, Fight)> {
    let mut all: Vec<_> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| Fight::read(&entry.ok()?.path()))
        .collect();
    all.sort_by_key(|fight| std::cmp::Reverse(fight.0));
    all
}

/// The last fights in this land, the last one first.
pub(crate) fn fights(directory: &Path, seed: u64) -> Vec<Fight> {
    all_fights(directory).into_iter().filter(|fight| fight.1 == seed).map(|fight| fight.2).take(FIGHTS).collect()
}

/// Only the last few fights are kept: they take room on the disk.
pub(crate) fn forget_old_fights(directory: &Path) {
    for (_, _, fight) in all_fights(directory).into_iter().skip(FIGHTS) {
        let _ = fs::remove_file(fight.path);
    }
}

fn replay_directory() -> Result<PathBuf, String> {
    storage::default_campaign_path()
        .and_then(|path| path.parent().map(|root| root.join("replays")))
        .ok_or_else(|| "The game could not find its replay directory.".into())
}

fn new_replay_file(directory: &Path, name: &str) -> Result<(PathBuf, PathBuf, File), String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let (kind, rest) = name.split_once('-').map_or((name, String::new()), |(kind, rest)| (kind, format!("-{rest}")));
    let path = directory.join(format!("{kind}-{stamp}{rest}.flanders-replay"));
    let draft = path.with_extension("partial");
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&draft)
        .map_err(|error| error.to_string())?;
    Ok((path, draft, file))
}

pub(crate) fn convert_browser(history: &Path, selected: Option<&str>) -> Result<PathBuf, String> {
    let (mut world, end, entries) = crate::backup::replay_source(history, selected)?;
    let (path, draft, file) = new_replay_file(&replay_directory()?, "village")?;
    let result = (|| {
        let mut file = BufWriter::new(file);
        file.write_all(MAGIC).map_err(|error| error.to_string())?;
        // Keep the first and last states and distribute the remaining frames over the saved history.
        let stride = end.div_ceil(MAX_FRAMES as u64 - 1).max(10);
        crate::orders::replay_observed(
            &mut world,
            crate::session::WorldKind::Village,
            end,
            entries,
            |village| {
                let tick = village.tick();
                if tick == end || tick.is_multiple_of(stride) {
                    write_frame(&mut file, tick, &village.snapshot())
                        .map_err(|error| error.to_string())?;
                }
                Ok(())
            },
        )?;
        file.flush()
            .and_then(|()| file.get_ref().sync_all())
            .map_err(|error| error.to_string())?;
        drop(file);
        fs::rename(&draft, &path).map_err(|error| error.to_string())
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(draft);
        return Err(error);
    }
    Ok(path)
}

pub(crate) fn open_latest() -> Result<(), String> {
    let path = fs::read_dir(replay_directory()?)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "flanders-replay"))
        .max()
        .ok_or("There are no recorded replays yet.")?;
    open(&path)
}

/// Plays a recording in a window of its own.
pub(crate) fn open(path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    std::process::Command::new(exe)
        .arg("--watch-replay")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the replay ({error})."))
}

fn write_frame(output: &mut impl Write, tick: u64, snapshot: &[u8]) -> std::io::Result<()> {
    if snapshot.len() > MAX_SNAPSHOT {
        return Err(std::io::Error::other(
            "replay snapshot exceeds its size limit",
        ));
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(snapshot)?;
    let compressed = encoder.finish()?;
    if compressed.len() > MAX_COMPRESSED_FRAME {
        return Err(std::io::Error::other("replay frame exceeds its size limit"));
    }
    output.write_all(&tick.to_le_bytes())?;
    output.write_all(&(compressed.len() as u32).to_le_bytes())?;
    output.write_all(&compressed)
}

struct Frame {
    tick: u64,
    offset: u64,
    len: u32,
}

#[derive(Resource)]
pub(crate) struct Tape {
    file: File,
    frames: Vec<Frame>,
    position: usize,
    playing: bool,
    /// How many times as fast as the village lives.
    speed: u8,
    title: String,
    error: Option<String>,
}

impl Tape {
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let read = || -> std::io::Result<Self> {
            let mut file = File::open(path)?;
            let length = file.metadata()?.len();
            let mut magic = [0; 8];
            file.read_exact(&mut magic)?;
            if &magic != MAGIC {
                return Err(std::io::Error::other("invalid replay header"));
            }
            let mut frames = Vec::new();
            let mut position = 8;
            while position < length && frames.len() < MAX_FRAMES {
                let mut tick = [0; 8];
                let mut size = [0; 4];
                file.read_exact(&mut tick)?;
                file.read_exact(&mut size)?;
                let len = u32::from_le_bytes(size);
                let offset = position + 12;
                position = offset + u64::from(len);
                if len as usize > MAX_COMPRESSED_FRAME || position > length {
                    return Err(std::io::Error::other("invalid replay frame length"));
                }
                frames.push(Frame {
                    tick: u64::from_le_bytes(tick),
                    offset,
                    len,
                });
                file.seek(SeekFrom::Start(position))?;
            }
            if frames.is_empty() || position != length {
                return Err(std::io::Error::other(
                    "no complete frames or too many frames",
                ));
            }
            Ok(Self {
                file,
                frames,
                position: 0,
                playing: false,
                speed: 1,
                title: Fight::read(path).map_or_else(|| "Replay".into(), |fight| fight.2.title),
                error: None,
            })
        };
        read().map_err(|error| format!("Could not open {} ({error}).", path.display()))
    }

    pub(crate) fn snapshot(&mut self, position: usize) -> Result<Vec<u8>, String> {
        let frame = &self.frames[position];
        self.file
            .seek(SeekFrom::Start(frame.offset))
            .map_err(|error| error.to_string())?;
        let mut bytes = Vec::new();
        ZlibDecoder::new((&mut self.file).take(u64::from(frame.len)))
            .take(MAX_SNAPSHOT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() > MAX_SNAPSHOT {
            return Err("The replay frame expands beyond its size limit.".into());
        }
        Ok(bytes)
    }
}

pub(crate) struct ReplayViewerPlugin;

impl Plugin for ReplayViewerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout.run_if(resource_exists::<Tape>))
            .add_systems(Update, playback.run_if(resource_exists::<Tape>));
    }
}

#[derive(Component, Clone, Copy)]
enum Control {
    Previous,
    Toggle,
    Next,
    Speed,
    Seek,
    Close,
}

#[derive(Component)]
struct PositionText;

#[derive(Component)]
struct PlayText;

#[derive(Component)]
struct SpeedText;

fn layout(mut commands: Commands) {
    commands
        .spawn((
            GlobalZIndex(22),
            crate::camera::CameraModeUi,
            BackgroundColor(Color::srgba_u8(40, 31, 22, 248)),
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(16.0),
                left: Val::Percent(22.0),
                right: Val::Percent(22.0),
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(6.0),
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|panel| {
            panel.spawn((
                PositionText,
                Text::new("Replay"),
                TextFont::from_font_size(15.0),
            ));
            panel
                .spawn((
                    Control::Seek,
                    Interaction::None,
                    FocusPolicy::Block,
                    RelativeCursorPosition::default(),
                    BackgroundColor(Color::srgb_u8(96, 75, 43)),
                    Node {
                        height: Val::Px(18.0),
                        ..default()
                    },
                ))
                .with_child((
                    PositionFill,
                    BackgroundColor(Color::srgb_u8(215, 171, 83)),
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
            panel
                .spawn(Node {
                    column_gap: Val::Px(7.0),
                    ..default()
                })
                .with_children(|row| {
                    replay_button(row, Control::Previous, "Previous");
                    replay_button(row, Control::Toggle, "Play");
                    replay_button(row, Control::Next, "Next");
                    replay_button(row, Control::Speed, "1×");
                    replay_button(row, Control::Close, "Close replay");
                });
        });
}

#[derive(Component)]
struct PositionFill;

fn replay_button(parent: &mut ChildSpawnerCommands, action: Control, label: &'static str) {
    parent
        .spawn((
            action,
            Interaction::None,
            FocusPolicy::Block,
            RelativeCursorPosition::default(),
            BackgroundColor(Color::srgb_u8(104, 77, 41)),
            Node {
                padding: UiRect::axes(Val::Px(9.0), Val::Px(5.0)),
                ..default()
            },
        ))
        .with_children(|button| {
            let mut text = button.spawn((Text::new(label), TextFont::from_font_size(15.0)));
            if matches!(action, Control::Toggle) {
                text.insert(PlayText);
            }
            if matches!(action, Control::Speed) {
                text.insert(SpeedText);
            }
        });
}

fn playback(
    mut tape: ResMut<Tape>,
    session: Option<NonSendMut<Session>>,
    mut clock: ResMut<Time<Fixed>>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut exit: MessageWriter<AppExit>,
    controls: Query<(&Control, &RelativeCursorPosition)>,
    mut label: Single<&mut Text, (With<PositionText>, Without<PlayText>, Without<SpeedText>)>,
    mut play: Single<&mut Text, (With<PlayText>, Without<SpeedText>)>,
    mut pace: Single<&mut Text, With<SpeedText>>,
    mut fill: Single<&mut Node, With<PositionFill>>,
) {
    let Some(mut session) = session else { return };
    let last = tape.frames.len() - 1;
    let mut target = tape.position;
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
        return;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::ArrowRight) {
        target = if keys.just_pressed(KeyCode::ArrowLeft) {
            target.saturating_sub(1)
        } else {
            (target + 1).min(last)
        };
        tape.playing = false;
    }
    if keys.just_pressed(KeyCode::Space) {
        tape.playing = !tape.playing;
        if tape.playing && target == last {
            target = 0;
        }
    }
    for (action, cursor) in &controls {
        if !cursor.cursor_over
            || !(mouse.just_pressed(MouseButton::Left)
                || (matches!(action, Control::Seek) && mouse.pressed(MouseButton::Left)))
        {
            continue;
        }
        match action {
            Control::Previous => {
                target = target.saturating_sub(1);
                tape.playing = false;
            }
            Control::Next => {
                target = (target + 1).min(last);
                tape.playing = false;
            }
            Control::Toggle => {
                tape.playing = !tape.playing;
                if tape.playing && target == last {
                    target = 0;
                }
            }
            Control::Speed => {
                tape.speed = if tape.speed >= 4 { 1 } else { tape.speed * 2 };
                clock.set_timestep_hz(crate::session::TICKS_PER_SECOND * f64::from(tape.speed));
            }
            Control::Seek => {
                if let Some(point) = cursor.normalized {
                    target = ((point.x + 0.5).clamp(0.0, 1.0) * last as f32).round() as usize;
                    tape.playing = false;
                }
            }
            Control::Close => {
                exit.write(AppExit::Success);
                return;
            }
        }
    }
    // The recording moves on with the ticks of the village, so that everybody walks as they did.
    let due = session.take_replay_ticks();
    let mut plays_on = false;
    if tape.playing && target == tape.position && due > 0 {
        let until = tape.frames[target].tick + due;
        while target < last && (tape.frames[target + 1].tick <= until || target == tape.position) {
            target += 1;
        }
        plays_on = true;
    }
    if target != tape.position {
        let result = tape
            .snapshot(target)
            .and_then(|bytes| session.seek_replay(&bytes, plays_on));
        if let Err(error) = result {
            tape.error = Some(error);
            tape.playing = false;
        } else {
            tape.position = target;
            tape.error = None;
        }
    }
    if tape.position == last {
        tape.playing = false;
    }
    if session.is_running() != tape.playing {
        session.set_running(tape.playing);
    }
    let text = tape.error.clone().unwrap_or_else(|| format!("{} · {} of {}", tape.title, tape.position + 1, tape.frames.len()));
    if label.0 != text {
        label.0 = text;
    }
    let button = if tape.playing { "Pause" } else { "Play" };
    if play.0 != button {
        play.0 = button.into();
    }
    let speed = format!("{}×", tape.speed);
    if pace.0 != speed {
        pace.0 = speed;
    }
    let progress = Val::Percent(100.0 * tape.position as f32 / last.max(1) as f32);
    if fill.width != progress {
        fill.width = progress;
    }
}
