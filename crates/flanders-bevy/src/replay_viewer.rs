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
    sender: Option<SyncSender<(u64, Vec<u8>)>>,
    worker: Option<JoinHandle<Result<PathBuf, String>>>,
    recorded: Option<u64>,
    last_frame: std::time::Instant,
}

impl Recording {
    pub(crate) fn start() -> Result<Self, String> {
        let (path, draft, file) = new_replay_file()?;
        let (sender, receiver) = mpsc::sync_channel::<(u64, Vec<u8>)>(2);
        let worker = std::thread::spawn(move || {
            let write = || -> std::io::Result<()> {
                let mut file = BufWriter::new(file);
                file.write_all(MAGIC)?;
                for (tick, snapshot) in receiver.into_iter().take(MAX_FRAMES) {
                    write_frame(&mut file, tick, &snapshot)?;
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
            && sender.try_send((world.tick(), world.snapshot())).is_ok()
        {
            self.recorded = Some(revision);
            self.last_frame = std::time::Instant::now();
        }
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
            let _ = sender.send((world.tick(), world.snapshot()));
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
        assert!(tape.for_village("Test village".into()).is_err());
        assert_eq!(tape.snapshot(1).unwrap(), end);
        assert_eq!(tape.snapshot(0).unwrap(), start);
        drop(tape);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn village_inspection_preserves_the_world_in_its_single_snapshot() {
        let world = game_core::World::new(1337, 0, 0);
        let path = std::env::temp_dir().join(format!(
            "flanders-village-view-test-{}.partial",
            std::process::id()
        ));
        let mut file = File::create(&path).unwrap();
        file.write_all(MAGIC).unwrap();
        write_frame(&mut file, world.tick(), &world.snapshot()).unwrap();
        drop(file);
        let mut tape = Tape::open(&path).unwrap();
        tape.for_village("A neighbouring town".into()).unwrap();
        let viewed = game_core::world_restore(&tape.snapshot(0).unwrap()).unwrap();
        assert_eq!(viewed.state_hash(), world.state_hash());
        drop(tape);
        fs::remove_file(path).unwrap();
    }
}

fn replay_directory() -> Result<PathBuf, String> {
    storage::default_campaign_path()
        .and_then(|path| path.parent().map(|root| root.join("replays")))
        .ok_or_else(|| "The game could not find its replay directory.".into())
}

fn new_replay_file() -> Result<(PathBuf, PathBuf, File), String> {
    let directory = replay_directory()?;
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = directory.join(format!("village-{stamp}.flanders-replay"));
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
    let (path, draft, file) = new_replay_file()?;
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
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    std::process::Command::new(exe)
        .arg("--watch-replay")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the replay ({error})."))
}

pub(crate) fn open_village(world: &game_core::World, name: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let (_, path, mut file) = new_replay_file()?;
    let result = file.write_all(MAGIC)
        .and_then(|()| write_frame(&mut file, world.tick(), &world.snapshot()));
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(&path);
        return Err(format!("Could not prepare the village view ({error})."));
    }
    let mut launch = std::process::Command::new(exe);
    launch.arg("--watch-replay").arg(&path).arg("--view-village").arg(name);
    for option in std::env::args_os().filter(|arg| arg == "--software" || arg == "--mute") {
        launch.arg(option);
    }
    match launch.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
                let _ = fs::remove_file(path);
            });
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(path);
            Err(format!("Could not open the village view ({error})."))
        }
    }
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
    delay: f32,
    error: Option<String>,
    village_name: Option<String>,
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
                delay: 0.0,
                error: None,
                village_name: None,
            })
        };
        read().map_err(|error| format!("Could not open {} ({error}).", path.display()))
    }

    pub(crate) fn for_village(&mut self, name: String) -> Result<(), String> {
        if self.frames.len() != 1 {
            return Err("A village inspection requires a single snapshot.".into());
        }
        self.village_name = Some(name);
        Ok(())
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
            .add_systems(Update, playback.run_if(|tape: Option<Res<Tape>>| {
                tape.is_some_and(|tape| tape.village_name.is_none())
            }))
            .add_systems(Update, close_village.run_if(|tape: Option<Res<Tape>>| {
                tape.is_some_and(|tape| tape.village_name.is_some())
            }));
    }
}

#[derive(Component, Clone, Copy)]
enum Control {
    Previous,
    Toggle,
    Next,
    Seek,
    Close,
}

#[derive(Component)]
struct PositionText;

#[derive(Component)]
struct PlayText;

fn layout(mut commands: Commands, tape: Res<Tape>) {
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
            if let Some(name) = &tape.village_name {
                panel.spawn((
                    Text::new(format!("{name} · Village inspection")),
                    TextFont::from_font_size(15.0),
                ));
                replay_button(panel, Control::Close, "Close village view");
                return;
            }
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
                    replay_button(row, Control::Close, "Close replay");
                });
        });
}

fn close_village(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    buttons: Query<(&Control, &RelativeCursorPosition)>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::Escape)
        || (mouse.just_pressed(MouseButton::Left)
            && buttons.iter().any(|(action, cursor)| matches!(action, Control::Close) && cursor.cursor_over))
    {
        exit.write(AppExit::Success);
    }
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
        });
}

fn playback(
    mut tape: ResMut<Tape>,
    session: Option<NonSendMut<Session>>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut exit: MessageWriter<AppExit>,
    controls: Query<(&Control, &RelativeCursorPosition)>,
    mut label: Single<&mut Text, (With<PositionText>, Without<PlayText>)>,
    mut play: Single<&mut Text, With<PlayText>>,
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
    if tape.playing && target == tape.position {
        tape.delay -= time.delta_secs();
        if tape.delay <= 0.0 && target < last {
            target += 1;
        }
    }
    if target != tape.position {
        let result = tape
            .snapshot(target)
            .and_then(|bytes| session.seek_replay(&bytes));
        if let Err(error) = result {
            tape.error = Some(error);
            tape.playing = false;
        } else {
            tape.position = target;
            let next_tick = tape
                .frames
                .get(target + 1)
                .map_or(0, |next| next.tick.saturating_sub(tape.frames[target].tick));
            tape.delay = (next_tick as f32 * 2.0).clamp(0.25, 2.0);
            tape.error = None;
        }
    }
    if tape.position == last {
        tape.playing = false;
    }
    let text = tape.error.clone().unwrap_or_else(|| {
        format!(
            "Replay · tick {} · frame {} of {}",
            tape.frames[tape.position].tick,
            tape.position + 1,
            tape.frames.len()
        )
    });
    if label.0 != text {
        label.0 = text;
    }
    let button = if tape.playing { "Pause" } else { "Play" };
    if play.0 != button {
        play.0 = button.into();
    }
    let progress = Val::Percent(100.0 * tape.position as f32 / last.max(1) as f32);
    if fill.width != progress {
        fill.width = progress;
    }
}
