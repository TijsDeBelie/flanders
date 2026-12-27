use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};

use bevy::prelude::*;

use crate::{session::Session, storage};

const MAGIC: &[u8; 8] = b"FLBACK01";
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const CHECKPOINT: &str = "village.snapshot";

enum Transfer {
    Exported(PathBuf),
    Imported(PathBuf),
    BrowserReplay,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportKind {
    Village,
    BrowserReplay,
}

#[derive(Resource, Default)]
pub(crate) struct SaveLibrary {
    pub(crate) waiting_for_file: Option<ImportKind>,
    pub(crate) selected: Option<PathBuf>,
    job: Option<JoinHandle<Result<Transfer, String>>>,
}

impl SaveLibrary {
    pub(crate) fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub(crate) fn export(&mut self, session: &Session) {
        if self.busy() {
            return;
        }
        let (_, village, neighbours) = session.checkpoint();
        self.job = Some(std::thread::spawn(move || {
            let bytes = encode(&village, neighbours.as_deref().unwrap_or_default())?;
            let folder = library_root()?.join("backups");
            fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            let path = folder.join(format!("village-{}.flanders-backup", stamp()));
            storage::publish_checkpoint(&path, &bytes).map_err(|error| error.to_string())?;
            Ok(Transfer::Exported(path))
        }));
    }

    pub(crate) fn import(&mut self, path: PathBuf) {
        if self.busy() {
            return;
        }
        let Some(kind) = self.waiting_for_file.take() else {
            return;
        };
        self.job = Some(std::thread::spawn(move || match kind {
            ImportKind::Village => import_file(&path).map(Transfer::Imported),
            ImportKind::BrowserReplay => {
                crate::replay_viewer::convert_browser(&path, None).map(|_| Transfer::BrowserReplay)
            }
        }));
    }

    pub(crate) fn poll(&mut self) -> Option<String> {
        if !self.job.as_ref()?.is_finished() {
            return None;
        }
        Some(match self.job.take()?.join() {
            Ok(Ok(Transfer::Exported(path))) => format!("Backup saved to {}", path.display()),
            Ok(Ok(Transfer::Imported(path))) => {
                self.selected = Some(path);
                "Backup imported as a separate village. Choose Open selected village to play it."
                    .into()
            }
            Ok(Ok(Transfer::BrowserReplay)) => {
                "Browser history is ready. Choose Watch replay to open it.".into()
            }
            Ok(Err(error)) => error,
            Err(_) => "The backup operation stopped unexpectedly.".into(),
        })
    }

    pub(crate) fn step(&mut self, delta: i32) -> Result<(), String> {
        let mut saves = saves_in(&library_root()?);
        if saves.is_empty() {
            return Err("There are no villages in the save library yet.".into());
        }
        let index = self
            .selected
            .as_ref()
            .and_then(|path| saves.iter().position(|save| save == path));
        let next = index.map_or(0, |index| {
            (index as i32 + delta).rem_euclid(saves.len() as i32) as usize
        });
        self.selected = Some(saves.swap_remove(next));
        Ok(())
    }

    pub(crate) fn label(&self) -> String {
        self.selected.as_ref().map_or_else(
            || "Browse saved villages".into(),
            |save| village_name(save),
        )
    }

    pub(crate) fn open_selected(&self, session: &Session) -> Result<(), String> {
        let selected = self
            .selected
            .as_ref()
            .ok_or("Select a saved village first.")?;
        if session.checkpoint_path() == Some(selected.as_path()) {
            return Err("That village is already open.".into());
        }
        spawn_campaign(selected)
    }

    pub(crate) fn new_village(&mut self) -> Result<(), String> {
        let path = new_slot()?;
        spawn_campaign(&path)?;
        self.selected = Some(path);
        Ok(())
    }
}

/// The save files under `root`: the first village, then the numbered ones in order.
fn saves_in(root: &Path) -> Vec<PathBuf> {
    let mut saves: Vec<_> = fs::read_dir(root.join("villages"))
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|dir| dir.path().join(CHECKPOINT)))
        .collect();
    saves.sort_by_key(|path| {
        path.parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("Village "))
            .and_then(|number| number.parse::<u64>().ok())
            .unwrap_or(u64::MAX)
    });
    saves.insert(0, root.join(CHECKPOINT));
    saves.retain(|path| played(path).is_some());
    saves
}

/// When a village was last saved. The previous checkpoint counts too: the loader falls back to it.
fn played(path: &Path) -> Option<SystemTime> {
    [path.to_path_buf(), storage::previous_checkpoint(path)]
        .iter()
        .filter_map(|file| fs::metadata(file).ok().filter(fs::Metadata::is_file))
        .filter_map(|file| file.modified().ok())
        .max()
}

/// What the player knows a save by: its slot's name, or "First village" for the one outside the numbered slots.
pub(crate) fn village_name(path: &Path) -> String {
    let folder = path.parent();
    if folder
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .is_some_and(|name| name == "villages")
    {
        folder
            .and_then(Path::file_name)
            .map_or_else(|| "Village".into(), |name| name.to_string_lossy().into_owned())
    } else {
        "First village".into()
    }
}

/// A saved village as the start screen lists it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedVillage {
    pub path: PathBuf,
    pub played: SystemTime,
}

impl SavedVillage {
    /// How far the village had come, and when it was last played. Reads the save, so only for the ones on show.
    pub(crate) fn detail(&self) -> String {
        let ago = ago(
            SystemTime::now()
                .duration_since(self.played)
                .unwrap_or_default()
                .as_secs(),
        );
        match storage::load_checkpoint(&self.path) {
            Ok((world, _)) => format!(
                "Day {} · {} villagers{} · played {ago}",
                world.tick() / game_core::DAY + 1,
                world.population(),
                if room_of(&self.path).is_some() { " · in a room" } else { "" },
            ),
            Err(_) => format!("This save cannot be read · played {ago}"),
        }
    }
}

fn ago(seconds: u64) -> String {
    let (count, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

fn list(root: &Path) -> Vec<SavedVillage> {
    let mut saves: Vec<_> = saves_in(root)
        .into_iter()
        .filter_map(|path| played(&path).map(|played| SavedVillage { path, played }))
        .collect();
    saves.sort_by_key(|save| std::cmp::Reverse(save.played));
    saves
}

/// Every saved village on this computer, the last played first.
pub(crate) fn saved_villages() -> Vec<SavedVillage> {
    library_root().map(|root| list(&root)).unwrap_or_default()
}

/// One saved village by its file.
pub(crate) fn saved_village(path: &Path) -> Option<SavedVillage> {
    Some(SavedVillage { path: path.to_path_buf(), played: played(path)? })
}

/// Opens the title screen in a new copy of the game, with this village as the one to go on with.
pub(crate) fn spawn_title(current: Option<&Path>) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = std::process::Command::new(executable);
    command.arg("--play");
    if let Some(path) = current {
        command.arg("--save").arg(path);
    }
    command.spawn().map(|_| ()).map_err(|error| format!("Could not open the title screen ({error})."))
}

/// The village to go on with when the game starts without being told which.
pub(crate) fn last_played() -> Option<PathBuf> {
    saved_villages().into_iter().next().map(|save| save.path)
}

fn library_root() -> Result<PathBuf, String> {
    storage::default_campaign_path()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .ok_or_else(|| "The game could not find its save directory.".into())
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

/// The room a village was founded for, kept beside its save.
fn room_file(save: &Path) -> PathBuf {
    save.with_extension("room")
}

/// The room's file: its name on the first line, and then an invite of each member.
fn room_lines(save: &Path) -> Vec<String> {
    let mut text = Vec::new();
    let read = File::open(room_file(save)).and_then(|file| file.take(256 << 10).read_to_end(&mut text));
    if read.is_err() {
        return Vec::new();
    }
    String::from_utf8_lossy(&text).lines().map(|line| line.trim().to_owned()).collect()
}

/// The room a village belongs to; `None` for one of a player alone.
pub(crate) fn room_of(save: &Path) -> Option<String> {
    room_lines(save).into_iter().next().filter(|name| crate::together::seed_of(name).is_some())
}

/// How to reach the others of that room.
pub(crate) fn members_of(save: &Path) -> Vec<crate::net::Invite> {
    room_lines(save).iter().skip(1).filter_map(|line| crate::net::Invite::decode(line).ok()).collect()
}

/// Remembers how to reach the others of the room.
pub(crate) fn set_members(save: &Path, room: &str, invites: &[&str]) -> std::io::Result<()> {
    let lines: Vec<&str> = std::iter::once(room).chain(invites.iter().copied()).collect();
    storage::replace_snapshot(&room_file(save), lines.join("\n").as_bytes())
}

/// Remembers the room a new village is founded for, or that it has none.
pub(crate) fn set_room(save: &Path, room: Option<&str>) -> std::io::Result<()> {
    let file = room_file(save);
    if room.is_none() || room_of(save).as_deref() != room {
        crate::together::forget(save);
    }
    match room {
        Some(room) => storage::publish_checkpoint(&file, room.as_bytes()),
        None => match fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

/// The village that was founded for a room before, the last played first.
pub(crate) fn village_of_room(room: &str) -> Option<PathBuf> {
    saved_villages().into_iter().map(|save| save.path).find(|path| room_of(path).as_deref() == Some(room))
}

/// The village last played in any room.
pub(crate) fn last_room() -> Option<SavedVillage> {
    saved_villages().into_iter().find(|save| room_of(&save.path).is_some())
}

pub(crate) fn new_slot() -> Result<PathBuf, String> {
    let parent = library_root()?.join("villages");
    fs::create_dir_all(&parent).map_err(|error| error.to_string())?;
    for number in 1..=100_000 {
        let directory = parent.join(format!("Village {number}"));
        match fs::create_dir(&directory) {
            Ok(()) => return Ok(directory.join(CHECKPOINT)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("The save library has no more village slots.".into())
}

/// Opens a village in a new copy of the game, straight into play: it was chosen already, so no start screen.
pub(crate) fn spawn_campaign(path: &Path) -> Result<(), String> {
    spawn(path, &[])
}

/// The same, after the graphics card gave up in that village.
pub(crate) fn spawn_again(path: &Path) -> Result<(), String> {
    let plainer = crate::refused_picture::plainer();
    spawn(path, if plainer { &["--came-back", "--less-memory"] } else { &["--came-back"] })
}

fn spawn(path: &Path, more: &[&str]) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    std::process::Command::new(executable)
        .arg("--play")
        .arg("--save")
        .arg(path)
        .arg("--skip-start-screen")
        .args(more)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the village ({error})."))
}

fn encode(village: &[u8], neighbours: &[u8]) -> Result<Vec<u8>, String> {
    let size = MAGIC.len() + 4 + village.len() + neighbours.len();
    if size as u64 > MAX_BYTES {
        return Err("This village is larger than the backup file limit.".into());
    }
    let mut result = Vec::with_capacity(size);
    result.extend_from_slice(MAGIC);
    result.extend_from_slice(&(village.len() as u32).to_le_bytes());
    result.extend_from_slice(village);
    result.extend_from_slice(neighbours);
    Ok(result)
}

fn decode(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let payload = bytes.strip_prefix(MAGIC)?;
    let (length, data) = payload.split_first_chunk::<4>()?;
    data.split_at_checked(u32::from_le_bytes(*length) as usize)
}

fn import_file(path: &Path) -> Result<PathBuf, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Could not read the backup ({error})."))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("The backup exceeds the 64 MiB limit.".into());
    }
    let browser;
    let (village, neighbours) = if bytes.starts_with(MAGIC) {
        decode(&bytes).ok_or("The native backup is incomplete.")?
    } else if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{') {
        browser = crate::backup::restore(path, None)?.snapshot();
        (browser.as_slice(), &[][..])
    } else {
        (bytes.as_slice(), &[][..])
    };
    game_core::world_restore(village).ok_or("The backup contains an invalid village.")?;
    let slot = new_slot()?;
    if let Err(error) = crate::session::write_all(
        &slot,
        village,
        (!neighbours.is_empty()).then_some(neighbours),
    ) {
        if let Some(directory) = slot.parent() {
            let _ = fs::remove_dir_all(directory);
        }
        return Err(format!("Could not save the imported village ({error})."));
    }
    Ok(slot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn villages_are_listed_by_when_they_were_played() {
        let root = std::env::temp_dir().join(format!("flanders-library-{}", stamp()));
        let slot = |name: &str| root.join("villages").join(name).join(CHECKPOINT);
        let write = |path: &Path, age: u64| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let file = File::create(path).unwrap();
            let at = SystemTime::now() - std::time::Duration::from_secs(age);
            file.set_modified(at).unwrap();
        };
        write(&root.join(CHECKPOINT), 500);
        write(&slot("Village 2"), 20);
        write(&slot("Village 10"), 9_000);
        // only the previous checkpoint is left of this one, which the loader can still open
        write(&storage::previous_checkpoint(&slot("Village 3")), 100);
        fs::create_dir_all(root.join("villages/Village 4")).unwrap();
        let names = |paths: Vec<PathBuf>| -> Vec<String> {
            paths.iter().map(|path| village_name(path)).collect()
        };
        assert_eq!(
            names(saves_in(&root)),
            ["First village", "Village 2", "Village 3", "Village 10"]
        );
        assert_eq!(
            names(list(&root).into_iter().map(|save| save.path).collect()),
            ["Village 2", "Village 3", "First village", "Village 10"]
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn times_read_as_words() {
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(60), "1 minute ago");
        assert_eq!(ago(7_300), "2 hours ago");
        assert_eq!(ago(200_000), "2 days ago");
    }

    #[test]
    fn backup_contains_the_complete_village_and_neighbours() {
        let village = game_core::World::new(1337, 0, 0).snapshot();
        let neighbours = b"neighbour checkpoint";
        let bytes = encode(&village, neighbours).unwrap();
        assert_eq!(
            decode(&bytes),
            Some((village.as_slice(), neighbours.as_slice()))
        );
        assert!(decode(&bytes[..MAGIC.len() + 4 + village.len() - 1]).is_none());
    }
}
