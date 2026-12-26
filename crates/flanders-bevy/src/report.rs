//! "Report a problem" (F12, or in the game menu): puts the village, a picture of the screen, where the camera is, and
//! what the game wrote down into one file that a player can send. Nothing is sent by the game itself.
//!
//! To look at one: unpack it and start the game with `--save <folder>/village.snapshot`.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
    thread::JoinHandle,
};

use bevy::{
    prelude::*,
    render::{
        renderer::RenderAdapterInfo,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::PrimaryWindow,
};

use crate::session::Session;

const PAPER: Color = Color::srgb_u8(239, 228, 200);
const EDGE: Color = Color::srgb_u8(205, 185, 141);
const INK: Color = Color::srgb_u8(56, 40, 26);
/// Frames before the picture is taken, so that the menu is gone from it.
const FRAMES: u8 = 3;
/// How long to wait for the picture, and how long the note stays, in seconds.
const PATIENCE: f32 = 4.0;
const NOTE: f32 = 14.0;
/// How much of the end of the log goes along, in bytes.
const LOG: usize = 400_000;

type Files = Vec<(&'static str, Vec<u8>)>;

#[derive(Resource, Default)]
pub(crate) struct Report {
    /// Frames left before it is made.
    asked: Option<u8>,
    /// What was put together, waiting for the picture, and for how much longer.
    waiting: Option<(Files, f32)>,
    writing: Option<JoinHandle<Result<PathBuf, String>>>,
    note: Option<(String, f32)>,
}

impl Report {
    pub(crate) fn ask(&mut self) {
        if self.asked.is_none() && self.waiting.is_none() && self.writing.is_none() {
            self.asked = Some(FRAMES);
        }
    }

    /// Writes the file, with the picture when there is one.
    fn write(&mut self, picture: Option<Image>) {
        let Some((files, _)) = self.waiting.take() else {
            return;
        };
        self.writing = Some(std::thread::spawn(move || save(files, picture)));
    }
}

#[derive(Component)]
struct Note;

pub(crate) struct ReportPlugin;

impl Plugin for ReportPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Report>().add_systems(Update, (key, collect, finish, show).chain());
    }
}

fn key(keys: Res<ButtonInput<KeyCode>>, mut report: ResMut<Report>) {
    if keys.just_pressed(KeyCode::F12) {
        report.ask();
    }
}

#[allow(clippy::too_many_arguments)]
fn collect(
    mut commands: Commands,
    mut report: ResMut<Report>,
    session: Option<NonSend<Session>>,
    camera: Option<Single<(&crate::camera::Orbit, &Transform), With<Camera3d>>>,
    close: Res<crate::close_camera::CloseCamera>,
    scene: Option<Res<crate::scene::WorldScene>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    adapter: Option<Res<RenderAdapterInfo>>,
    quality: Res<crate::graphics::Quality>,
    prefs: Res<crate::settings::Prefs>,
    perf: Res<crate::perf::Perf>,
) {
    match report.asked {
        None => return,
        Some(left) if left > 0 => {
            report.asked = Some(left - 1);
            return;
        }
        Some(_) => report.asked = None,
    }
    let mut about = vec![format!("Flanders {} on {} ({})", crate::update::version(), std::env::consts::OS, std::env::consts::ARCH)];
    let mut files = Files::new();
    let origin = scene.as_ref().map_or(Vec2::ZERO, |scene| scene.ground().origin());
    let mut names = vec![prefs.name.clone()];
    if let Some(session) = &session {
        let world = session.world();
        about.push(format!(
            "Village: seed {}, hall at {}, {}, tick {}, {}",
            world.map_seed(),
            world.origin_x(),
            world.origin_y(),
            world.tick(),
            if session.is_running() { "time goes on" } else { "time stands still" },
        ));
        let (_, village, neighbours) = session.checkpoint();
        files.push(("village.snapshot", village));
        // What is kept of the other players of a room is theirs: their names, their letters and how to reach them.
        match session.room() {
            Some(room) => {
                names.extend(room.rivals.iter().map(|rival| rival.name.to_owned()));
                about.push(format!("In a room with {} other villages, which are left out", room.rivals.len()));
            }
            None => files.extend(neighbours.map(|bytes| ("village.snapshot.rivals", bytes))),
        }
    }
    about.push(format!("View: {}", close.describe(origin)));
    if let Some(camera) = camera {
        let (orbit, at) = *camera;
        let eye = at.translation;
        about.push(format!("Camera: looks at {:?}, stands at {:?}, turned {:?}", at_map(orbit.centre(), origin), at_map(eye, origin), at.rotation));
    }
    if let Some(window) = window {
        about.push(format!("Window: {} by {} pixels, scale {}", window.physical_width(), window.physical_height(), window.scale_factor()));
    }
    if let Some(adapter) = adapter {
        about.push(format!("Graphics card: {} ({:?}, driver {} {})", adapter.name, adapter.backend, adapter.driver, adapter.driver_info));
    }
    about.push(format!("Speed: {}", crate::perf::report(&perf, quality.name())));
    // (not the player's name)
    if let Ok(serde_json::Value::Object(mut settings)) = serde_json::to_value(&*prefs) {
        settings.remove("name");
        about.push(format!("Settings: {}", serde_json::Value::Object(settings)));
    }
    files.push(("about.txt", about.join("\r\n").into_bytes()));
    if let Some(log) = last_log() {
        files.push(("log.txt", private(&log, &names).into_bytes()));
    }
    report.waiting = Some((files, PATIENCE));
    report.note = Some(("Your report is being put together…".into(), NOTE));
    commands.spawn(Screenshot::primary_window()).observe(|capture: On<ScreenshotCaptured>, mut report: ResMut<Report>| {
        report.write(Some(capture.image.clone()));
    });
}

/// A place in the scene as the map has it.
fn at_map(at: Vec3, origin: Vec2) -> Vec3 {
    at + Vec3::new(origin.x, 0.0, origin.y)
}

fn finish(mut report: ResMut<Report>, time: Res<Time<Real>>) {
    if let Some((_, left)) = &mut report.bypass_change_detection().waiting {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            report.write(None);
        }
    }
    if report.writing.as_ref().is_some_and(JoinHandle::is_finished)
        && let Some(job) = report.writing.take()
    {
        let note = match job.join().unwrap_or_else(|_| Err("it stopped halfway".into())) {
            Ok(path) => {
                point_out(&path);
                let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
                format!(
                    "The report is saved as {} in {}. Send that file to whoever makes the game: it holds your village, this picture and the game's log. Nothing is sent by itself.",
                    part(path.file_name()),
                    part(path.parent().map(Path::as_os_str)),
                )
            }
            Err(error) => format!("Could not save the report: {error}"),
        };
        report.note = Some((note, NOTE));
    }
    if let Some((_, left)) = &mut report.bypass_change_detection().note {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            report.note = None;
        }
    }
}

fn show(mut commands: Commands, report: Res<Report>, notes: Query<Entity, With<Note>>, mut shown: Local<String>) {
    let text = report.note.as_ref().map_or("", |(text, _)| text);
    if *shown == text {
        return;
    }
    text.clone_into(&mut shown);
    for note in &notes {
        commands.entity(note).despawn();
    }
    if text.is_empty() {
        return;
    }
    commands
        .spawn((
            Note,
            GlobalZIndex(110),
            Node { position_type: PositionType::Absolute, bottom: px(84), width: percent(100), justify_content: JustifyContent::Center, ..default() },
        ))
        .with_children(|row| {
            row.spawn((
                BackgroundColor(PAPER),
                BorderColor::all(EDGE),
                Node { max_width: px(520), padding: UiRect::axes(px(16), px(12)), border: UiRect::all(px(1)), border_radius: BorderRadius::all(px(3)), ..default() },
            ))
            .with_child((Text::new(text), TextFont::from_font_size(15.0), TextColor(INK)));
        });
}

/// The end of the log of this start of the game, when it writes one.
fn last_log() -> Option<String> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Flanders").join("Logs");
    let newest = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .filter(|(_, path)| path.extension().is_some_and(|kind| kind == "log"))
        .max()?
        .1;
    Some(end_of(&std::fs::read(newest).ok()?, LOG))
}

/// The last `most` bytes of a log, from the start of a line: what is left of a line cannot be told from others.
fn end_of(log: &[u8], most: usize) -> String {
    let cut = log.len().saturating_sub(most);
    let start = if cut == 0 { 0 } else { log[cut..].iter().position(|&byte| byte == b'\n').map_or(log.len(), |end| cut + end + 1) };
    String::from_utf8_lossy(&log[start..]).into_owned()
}

/// The log without what is nobody's business: the way into a room, the folder of the user, and names.
fn private(log: &str, names: &[String]) -> String {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    hide(log, &home, names.iter().map(String::as_str).chain([user.as_str()]))
}

fn hide<'a>(log: &str, home: &str, names: impl Iterator<Item = &'a str>) -> String {
    // ("The room": what earlier versions wrote down)
    let secret = |line: &str| ["Invite: ", crate::net::INVITE_PREFIX, "The room "].iter().any(|word| line.contains(word));
    let mut text: String = log.lines().filter(|line| !secret(line)).flat_map(|line| [line, "\r\n"]).collect();
    if !home.is_empty() {
        text = text.replace(home, "~").replace(&home.replace('\\', "/"), "~").replace(&home.replace('\\', "\\\\"), "~");
    }
    // (a name of one or two letters is in half of all words)
    for name in names.filter(|name| name.chars().count() > 2) {
        text = text.replace(name, "…");
    }
    text
}

/// Where reports go: the documents, else beside the save.
fn folder() -> Option<PathBuf> {
    let documents = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|home| PathBuf::from(home).join("Documents")).filter(|path| path.is_dir());
    let folder = match documents {
        Some(documents) => documents.join("Flanders"),
        None => crate::storage::default_campaign_path()?.parent()?.join("Reports"),
    };
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

fn save(mut files: Files, picture: Option<Image>) -> Result<PathBuf, String> {
    let folder = folder().ok_or("there is no folder to put it in")?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let path = folder.join(format!("flanders-report-{stamp}.zip"));
    if let Some(picture) = picture {
        // A report without its picture is still worth sending.
        let place = path.with_extension("png");
        let drawn = picture.try_into_dynamic().map_err(|error| error.to_string()).and_then(|picture| picture.into_rgb8().save(&place).map_err(|error| error.to_string()));
        match drawn.and_then(|()| std::fs::read(&place).map_err(|error| error.to_string())) {
            Ok(bytes) => files.push(("picture.png", bytes)),
            Err(error) => warn!("The report has no picture: {error}"),
        }
        let _ = std::fs::remove_file(place);
    }
    let bytes = zip(&files).map_err(|error| error.to_string())?;
    std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
    Ok(path)
}

/// A zip archive, so that it opens with a double click.
fn zip(files: &[(&str, Vec<u8>)]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut index = Vec::new();
    for (name, bytes) in files {
        let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        packed.write_all(bytes)?;
        let packed = packed.finish()?;
        let mut sum = flate2::Crc::new();
        sum.update(bytes);
        // (what the two headers of a file have in common: version 2.0, deflated, 1 January 1980)
        let mut common = Vec::new();
        for half in [20u16, 0, 8, 0, 0x21] {
            common.extend(half.to_le_bytes());
        }
        for word in [sum.sum(), packed.len() as u32, bytes.len() as u32] {
            common.extend(word.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0; 2]);
        index.extend(b"PK\x01\x02\x14\x00");
        index.extend(&common);
        index.extend([0; 10]);
        index.extend((out.len() as u32).to_le_bytes());
        index.extend(name.as_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(packed);
    }
    let (start, size, count) = (out.len() as u32, index.len() as u32, files.len() as u16);
    out.extend(index);
    out.extend(b"PK\x05\x06\0\0\0\0");
    for _ in 0..2 {
        out.extend(count.to_le_bytes());
    }
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    Ok(out)
}

/// Shows the file in its folder, so that nobody has to look for it.
fn point_out(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    #[test]
    fn the_archive_holds_the_files_as_they_were() {
        let files = [("about.txt", b"Flanders".repeat(40)), ("village.snapshot", (0..=255).collect::<Vec<u8>>())];
        let bytes = zip(&files).unwrap();
        let half = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
        let word = |at: usize| half(at) + (half(at + 2) << 16);
        let end = bytes.len() - 22;
        assert_eq!(&bytes[end..end + 4], b"PK\x05\x06");
        assert_eq!(half(end + 10), 2);
        let mut entry = word(end + 16);
        for (name, content) in &files {
            assert_eq!(&bytes[entry..entry + 4], b"PK\x01\x02");
            assert_eq!(&bytes[entry + 46..entry + 46 + half(entry + 28)], name.as_bytes());
            let at = word(entry + 42);
            assert_eq!(&bytes[at..at + 4], b"PK\x03\x04");
            let start = at + 30 + half(at + 26);
            let mut read = Vec::new();
            flate2::read::DeflateDecoder::new(&bytes[start..start + word(entry + 20)]).read_to_end(&mut read).unwrap();
            assert_eq!(&read, content);
            entry += 46 + half(entry + 28);
        }
        assert_eq!(entry, end);
    }

    #[test]
    fn a_log_goes_along_without_invites_folders_and_names() {
        let log = "Saved C:\\Users\\janna\\AppData\\x\nInvite: abcdef\nThe room 1337-abcdef01: 2 other villages known\nNetwork: flanders1:abc is away\nLoaded C:/Users/janna/y for Vrouwe Janna, janna";
        let kept = hide(log, "C:\\Users\\janna", ["Vrouwe Janna", "janna", "x"].into_iter());
        assert_eq!(kept, "Saved ~\\AppData\\x\r\nLoaded ~/y for …, …\r\n");
    }

    #[test]
    fn a_long_log_starts_with_a_whole_line() {
        let log = b"Invite: abcdef\nLoaded\nSaved\n";
        assert_eq!(end_of(log, 100), String::from_utf8_lossy(log));
        assert_eq!(end_of(log, 18), "Loaded\nSaved\n");
        assert_eq!(end_of(log, 3), "");
    }
}
