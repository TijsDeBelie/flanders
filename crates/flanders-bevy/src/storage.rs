use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP_ID: AtomicU64 = AtomicU64::new(0);

pub fn default_campaign_path() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let root = std::env::var_os("XDG_DATA_HOME")
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    Some(root?.join("flanders").join("village.snapshot"))
}

pub(crate) fn previous_checkpoint(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".previous");
    name.into()
}

fn read_checkpoint(path: &Path) -> io::Result<(game_core::World, Vec<u8>)> {
    let bytes = fs::read(path)?;
    let world = game_core::world_restore(&bytes)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid Flanders snapshot"))?;
    Ok((world, bytes))
}

pub fn load_checkpoint(path: &Path) -> Result<(game_core::World, Vec<u8>), String> {
    match read_checkpoint(path) {
        Ok(current) => Ok(current),
        Err(error) => {
            let previous = previous_checkpoint(path);
            match read_checkpoint(&previous) {
                Ok(checkpoint) => {
                    eprintln!(
                        "Restored the previous checkpoint from {}",
                        previous.display()
                    );
                    Ok(checkpoint)
                }
                Err(_) => Err(format!("{}: {error}", path.display())),
            }
        }
    }
}

pub fn write_checkpoint(path: &Path, snapshot: &[u8]) -> io::Result<()> {
    match read_checkpoint(path) {
        Ok((_, current)) => {
            if current == snapshot {
                return Ok(());
            }
            replace_snapshot(&previous_checkpoint(path), &current)?;
        }
        Err(error)
            if !matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            return Err(error);
        }
        _ => (),
    }
    replace_snapshot(path, snapshot)
}

/// Publish a complete snapshot while keeping the previous version readable until the rename.
pub fn replace_snapshot(path: &Path, snapshot: &[u8]) -> io::Result<()> {
    replace(path, snapshot, false)
}

/// The same for a file with a secret key in it: nobody else on this computer may read it, from the moment it exists.
pub(crate) fn replace_secret(path: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(path, bytes, true)
}

fn replace(path: &Path, snapshot: &[u8], secret: bool) -> io::Result<()> {
    let (temporary, mut file) = temporary_file(path, secret)?;
    let written = file.write_all(snapshot).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Publish without replacing a file another peer or process already wrote.
pub fn publish_checkpoint(path: &Path, snapshot: &[u8]) -> io::Result<()> {
    let (temporary, mut file) = temporary_file(path, false)?;
    let written = file.write_all(snapshot).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::hard_link(&temporary, path));
    let _ = fs::remove_file(temporary);
    result
}

fn temporary_file(path: &Path, secret: bool) -> io::Result<(PathBuf, File)> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "expected a snapshot file name")
    })?;
    loop {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = name.to_os_string();
        temporary_name.push(format!(".{}.{id}.tmp", std::process::id()));
        let temporary = path.with_file_name(temporary_name);
        let mut options = File::options();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if secret {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        // (on Windows the player's own folder is closed to others)
        #[cfg(not(unix))]
        let _ = secret;
        match options.open(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_secret_is_for_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("flanders-secret-{}", std::process::id()));
        fs::write(&path, b"open to all").unwrap();
        replace_secret(&path, b"key").unwrap();
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read(&path).unwrap(), b"key");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn interrupted_checkpoint_recovers_the_last_valid_snapshot() {
        let dir = std::env::temp_dir().join(format!(
            "flanders-checkpoint-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("test.snapshot");
        let mut world = game_core::World::new(1337, 0, 0);
        write_checkpoint(&path, &world.snapshot()).unwrap();
        world.step();
        let last_valid = world.state_hash();
        write_checkpoint(&path, &world.snapshot()).unwrap();
        world.step();
        write_checkpoint(&path, &world.snapshot()).unwrap();
        assert_eq!(
            load_checkpoint(&path).unwrap().0.state_hash(),
            world.state_hash()
        );
        fs::write(&path, b"incomplete snapshot").unwrap();
        assert_eq!(load_checkpoint(&path).unwrap().0.state_hash(), last_valid);
        write_checkpoint(&path, &world.snapshot()).unwrap();
        assert_eq!(
            read_checkpoint(&previous_checkpoint(&path))
                .unwrap()
                .0
                .state_hash(),
            last_valid
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
