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
        let root = library_root()?;
        let default = root.join(CHECKPOINT);
        let mut saves: Vec<_> = fs::read_dir(root.join("villages"))
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.ok().map(|dir| dir.path().join(CHECKPOINT)))
            .filter(|path| path.is_file())
            .collect();
        saves.sort_by_key(|path| {
            path.parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix("Village "))
                .and_then(|number| number.parse::<u64>().ok())
                .unwrap_or(u64::MAX)
        });
        if default.is_file() {
            saves.insert(0, default);
        }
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
            |save| {
                save.parent()
                    .and_then(Path::file_name)
                    .and_then(|name| name.to_str())
                    .unwrap_or("Village")
                    .to_string()
            },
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

fn new_slot() -> Result<PathBuf, String> {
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

fn spawn_campaign(path: &Path) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    std::process::Command::new(executable)
        .arg("--play")
        .arg("--save")
        .arg(path)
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
