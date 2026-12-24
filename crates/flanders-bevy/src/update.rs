//! Updates from GitHub Releases.
//!
//! The release workflow (.github/workflows/native-release.yml) publishes a package for every
//! platform and a manifest, `latest.json`, signed with the project's update key. The game
//! reads the manifest of the latest release, checks the signature against the public key
//! built into it, and downloads the package for its platform in the background. The package
//! is checked against the manifest's SHA-256, unpacked beside the game and installed the next
//! time the game starts, before anything is loaded. The old files are kept until then, and
//! put back if installing fails.
//!
//! Only a packaged game updates itself: one with `install.json` beside the executable, built
//! by the release workflow with the update key. Saves and settings live elsewhere and are
//! never touched.

use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use bevy::prelude::*;
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

/// The repository whose releases this build follows.
pub(crate) const REPOSITORY: &str = match option_env!("FLANDERS_UPDATE_REPOSITORY") {
    Some(repository) => repository,
    None => "TijsDeBelie/flanders",
};
/// The Ed25519 public key (base64url) that signs release manifests. Only release builds have one.
const PUBLIC_KEY: Option<&str> = option_env!("FLANDERS_UPDATE_PUBLIC_KEY");
/// What the signature covers before the manifest's bytes, so it means nothing anywhere else.
pub(crate) const SIGNED_PREFIX: &[u8] = b"flanders-native-update-v1\n";
const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_PACKAGE: u64 = 2 * 1024 * 1024 * 1024;
const UPDATE_DIRECTORY: &str = "update";

/// This build's version: the release tag for release builds.
pub(crate) fn version() -> &'static str {
    option_env!("FLANDERS_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Manifest {
    pub version: String,
    pub packages: BTreeMap<String, Package>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub(crate) struct Package {
    pub file: String,
    pub sha256: String,
    pub size: u64,
}

/// Written beside the executable by the packaging script.
#[derive(Deserialize)]
struct Install {
    platform: String,
}

#[derive(Serialize, Deserialize)]
struct Ready {
    version: String,
}

/// "1.2.10" as (1, 2, 10); anything after a `-` or `+` is ignored.
fn parse_version(text: &str) -> Option<Vec<u64>> {
    let core = text.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let parts = core
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    (!parts.is_empty() && parts.len() <= 4).then_some(parts)
}

pub(crate) fn newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Checks that `signature` (base64url Ed25519) covers `prefix` + `bytes` under `key`. Each kind
/// of signed file has its own prefix, so a signature means nothing for another kind.
pub(crate) fn verify_signed(
    key: &[u8],
    prefix: &[u8],
    bytes: &[u8],
    signature: &str,
) -> Result<(), String> {
    let signature = URL_SAFE_NO_PAD
        .decode(signature.trim().trim_end_matches('='))
        .map_err(|_| "The update signature is damaged.")?;
    let mut signed = prefix.to_vec();
    signed.extend_from_slice(bytes);
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&signed, &signature)
        .map_err(|_| "The update is not signed by the Flanders release key: ignored.")?;
    Ok(())
}

/// Checks the signature and reads the manifest.
pub(crate) fn verify_manifest(
    key: &[u8],
    bytes: &[u8],
    signature: &str,
) -> Result<Manifest, String> {
    verify_signed(key, SIGNED_PREFIX, bytes, signature)?;
    let manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|_| "The update manifest is damaged.")?;
    parse_version(&manifest.version).ok_or("The update has no usable version.")?;
    Ok(manifest)
}

/// Whether this build was given a key, usable or not.
pub(crate) fn has_key() -> bool {
    PUBLIC_KEY.is_some()
}

pub(crate) fn public_key() -> Option<Vec<u8>> {
    let key = URL_SAFE_NO_PAD.decode(PUBLIC_KEY?.trim()).ok()?;
    (key.len() == 32).then_some(key)
}

/// The folder of a packaged game, or why this copy cannot update itself.
fn install_directory() -> Result<(PathBuf, String), String> {
    if public_key().is_none() {
        return Err(
            "This build does not update itself: get new versions from the GitHub releases.".into(),
        );
    }
    let directory = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .ok_or("The game's folder is unknown.")?;
    let install: Install = fs::read(directory.join("install.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or("Only the packaged game updates itself.")?;
    Ok((directory, install.platform))
}

// ---------------------------------------------------------------- installing at start

/// Installs an update downloaded last time, before the game loads anything. Returns true when
/// the new version was started in this one's place, and this process should end.
pub(crate) fn install_staged() -> bool {
    let Ok((directory, _)) = install_directory() else {
        return false;
    };
    let update = directory.join(UPDATE_DIRECTORY);
    let ready: Option<Ready> = fs::read(update.join("ready.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let Some(ready) = ready else {
        // Old files from the last update are no longer in use.
        let _ = fs::remove_dir_all(update.join("old"));
        return false;
    };
    let staged = update.join("staged");
    let old = update.join("old");
    if !newer(&ready.version, version()) {
        let _ = fs::remove_dir_all(&update);
        return false;
    }
    let _ = fs::remove_dir_all(&old);
    let mut moved = Vec::new();
    let result = swap_in(&staged, &staged, &directory, &old, &mut moved);
    if let Err(error) = result {
        eprintln!(
            "The update to {} could not be installed: {error}",
            ready.version
        );
        put_back(moved);
        let _ = fs::remove_dir_all(&update);
        return false;
    }
    let _ = fs::remove_file(update.join("ready.json"));
    let _ = fs::remove_dir_all(&staged);
    println!("Updated to Flanders {}", ready.version);
    match std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .spawn()
    }) {
        Ok(_) => true,
        Err(error) => {
            eprintln!("Restart Flanders to finish the update ({error}).");
            true
        }
    }
}

/// The files put in place, each with where the one it replaced went.
pub(crate) type Moved = Vec<(PathBuf, Option<PathBuf>)>;

/// Undoes `swap_in`, newest first.
pub(crate) fn put_back(moved: Moved) {
    for (target, backup) in moved.into_iter().rev() {
        let _ = fs::remove_file(&target);
        if let Some(backup) = backup {
            let _ = fs::rename(backup, &target);
        }
    }
}

/// Moves the files under `from` into `directory`, and those they replace into `old`. All on one drive.
pub(crate) fn swap_in(
    root: &Path,
    from: &Path,
    directory: &Path,
    old: &Path,
    moved: &mut Moved,
) -> std::io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let relative = path.strip_prefix(root).expect("inside the staged tree");
        let target = directory.join(relative);
        if entry.file_type()?.is_dir() {
            fs::create_dir_all(&target)?;
            swap_in(root, &path, directory, old, moved)?;
            continue;
        }
        let backup = if target.exists() {
            let backup = old.join(relative);
            if let Some(parent) = backup.parent() {
                fs::create_dir_all(parent)?;
            }
            // A running executable can be renamed, even on Windows.
            fs::rename(&target, &backup)?;
            Some(backup)
        } else {
            None
        };
        moved.push((target.clone(), backup));
        fs::rename(&path, &target)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- checking and downloading

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Status {
    Unavailable(String),
    Idle,
    Checking,
    Current,
    Downloading { version: String, percent: u8 },
    Ready(String),
    Failed(String),
}

impl Status {
    pub(crate) fn label(&self) -> String {
        match self {
            Status::Unavailable(_) => format!("Version {}", version()),
            Status::Idle => format!("Check for updates (version {})", version()),
            Status::Checking => "Checking for updates…".into(),
            Status::Current => format!("Up to date (version {})", version()),
            Status::Downloading { version, percent } => {
                format!("Downloading version {version}… {percent}%")
            }
            Status::Ready(version) => format!("Restart to update to {version}"),
            Status::Failed(_) => "Update failed: try again".into(),
        }
    }

    pub(crate) fn detail(&self) -> Option<&str> {
        match self {
            Status::Unavailable(why) | Status::Failed(why) => Some(why),
            _ => None,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Settings {
    automatic: bool,
}

fn settings_path() -> Option<PathBuf> {
    crate::construction::realm_guide::settings_directory().map(|dir| dir.join("native-update.json"))
}

#[derive(Resource)]
pub(crate) struct Updates {
    pub status: Status,
    pub automatic: bool,
    progress: Option<Mutex<mpsc::Receiver<Status>>>,
}

impl Updates {
    pub(crate) fn check(&mut self) {
        if matches!(
            self.status,
            Status::Unavailable(_)
                | Status::Checking
                | Status::Downloading { .. }
                | Status::Ready(_)
        ) {
            return;
        }
        let Ok((directory, platform)) = install_directory() else {
            return;
        };
        let (send, receive) = mpsc::channel();
        self.progress = Some(Mutex::new(receive));
        self.status = Status::Checking;
        thread::Builder::new()
            .name("flanders-update".into())
            .spawn(move || {
                let result = fetch(&directory, &platform, &send);
                let _ = send.send(match result {
                    Ok(status) => status,
                    Err(error) => Status::Failed(error),
                });
            })
            .expect("the update thread starts");
    }

    pub(crate) fn set_automatic(&mut self, automatic: bool) {
        self.automatic = automatic;
        if let Some(path) = settings_path() {
            let bytes = serde_json::to_vec(&Settings { automatic }).expect("settings serialize");
            if let Err(error) = path
                .parent()
                .map_or(Ok(()), fs::create_dir_all)
                .and_then(|()| crate::storage::replace_snapshot(&path, &bytes))
            {
                warn!("Could not save the update setting: {error}");
            }
        }
        if automatic {
            self.check();
        }
    }
}

impl Default for Updates {
    fn default() -> Self {
        let automatic = settings_path()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .is_none_or(|settings| settings.automatic);
        let status = match install_directory() {
            Ok(_) if std::env::var_os("FLANDERS_NO_UPDATE").is_some() => {
                Status::Unavailable("Updates are switched off for this run.".into())
            }
            Ok(_) => Status::Idle,
            Err(why) => Status::Unavailable(why),
        };
        Self {
            status,
            automatic,
            progress: None,
        }
    }
}

pub(crate) fn client() -> Result<reqwest::blocking::Client, String> {
    // Plain TLS to GitHub; iroh brings ring, so no second crypto library is linked.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::blocking::Client::builder()
        .user_agent(concat!("flanders-native/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30 * 60))
        .build()
        .map_err(|error| format!("No network for updates: {error}"))
}

fn download(
    client: &reqwest::blocking::Client,
    url: &str,
    limit: u64,
) -> Result<reqwest::blocking::Response, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|_| "Could not reach GitHub to check for updates.".to_string())?;
    if !response.status().is_success() {
        return Err(if response.status().as_u16() == 404 {
            "No release has been published yet.".into()
        } else {
            format!(
                "GitHub answered {} when checking for updates.",
                response.status()
            )
        });
    }
    if response
        .content_length()
        .is_some_and(|length| length > limit)
    {
        return Err("The update is larger than expected: ignored.".into());
    }
    Ok(response)
}

fn read_small(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    download(client, url, MAX_MANIFEST)?
        .take(MAX_MANIFEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "The download was cut off.".to_string())?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err("The update manifest is too large: ignored.".into());
    }
    Ok(bytes)
}

fn fetch(
    directory: &Path,
    platform: &str,
    progress: &mpsc::Sender<Status>,
) -> Result<Status, String> {
    let key = public_key().ok_or("This build has no update key.")?;
    let client = client()?;
    let base = format!("https://github.com/{REPOSITORY}/releases/latest/download");
    let manifest_bytes = read_small(&client, &format!("{base}/latest.json"))?;
    let signature = read_small(&client, &format!("{base}/latest.json.sig"))?;
    let manifest = verify_manifest(&key, &manifest_bytes, &String::from_utf8_lossy(&signature))?;
    if !newer(&manifest.version, version()) {
        return Ok(Status::Current);
    }
    let package = manifest
        .packages
        .get(platform)
        .ok_or_else(|| {
            format!(
                "Version {} has no package for {platform} yet.",
                manifest.version
            )
        })?
        .clone();
    if package.size > MAX_PACKAGE
        || package.file.contains(['/', '\\'])
        || package.sha256.len() != 64
    {
        return Err("The update manifest is not usable.".into());
    }
    let update = directory.join(UPDATE_DIRECTORY);
    let _ = fs::remove_dir_all(&update);
    fs::create_dir_all(&update).map_err(|error| format!("Cannot write the update: {error}"))?;
    let archive = update.join("package.tar.gz");
    // The manifest names the file inside the same release, so it is fetched by the tag.
    let url = format!(
        "https://github.com/{REPOSITORY}/releases/download/v{}/{}",
        manifest.version, package.file
    );
    let mut response = download(&client, &url, package.size)?;
    let mut file = fs::File::create(&archive).map_err(|error| error.to_string())?;
    let mut digest = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0; 256 * 1024];
    let mut received = 0u64;
    let mut shown = 255u8;
    loop {
        let count = response
            .read(&mut buffer)
            .map_err(|_| "The download was cut off: it starts again next time.".to_string())?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > package.size {
            return Err("The update is larger than its manifest says: ignored.".into());
        }
        digest.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|error| error.to_string())?;
        let percent = (received * 100 / package.size.max(1)) as u8;
        if percent != shown {
            shown = percent;
            let _ = progress.send(Status::Downloading {
                version: manifest.version.clone(),
                percent,
            });
        }
    }
    drop(file);
    let hex: String = digest
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if received != package.size || hex != package.sha256.to_ascii_lowercase() {
        let _ = fs::remove_dir_all(&update);
        return Err("The downloaded update does not match its signed manifest: removed.".into());
    }
    unpack(&archive, &update.join("staged"))?;
    let _ = fs::remove_file(&archive);
    let ready = serde_json::to_vec(&Ready {
        version: manifest.version.clone(),
    })
    .expect("ready serializes");
    fs::write(update.join("ready.json"), ready).map_err(|error| error.to_string())?;
    Ok(Status::Ready(manifest.version))
}

/// Unpacks the package's `Flanders/` folder into `into`, refusing anything outside it.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|error| error.to_string())?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    fs::create_dir_all(into).map_err(|error| error.to_string())?;
    for entry in tar
        .entries()
        .map_err(|_| "The update package is damaged.")?
    {
        let mut entry = entry.map_err(|_| "The update package is damaged.")?;
        let path = entry
            .path()
            .map_err(|_| "The update package is damaged.")?
            .into_owned();
        let Ok(relative) = path.strip_prefix("Flanders") else {
            continue;
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        if relative
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err("The update package has unsafe paths: ignored.".into());
        }
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            continue;
        }
        let target = into.join(relative);
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(|error| error.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        entry
            .unpack(&target)
            .map_err(|error| format!("Cannot unpack the update: {error}"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the plugin

pub struct UpdatePlugin;

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Updates>()
            .add_systems(Startup, check_at_start)
            .add_systems(Update, follow);
    }
}

fn check_at_start(mut updates: ResMut<Updates>) {
    if updates.automatic {
        updates.check();
    }
}

/// A game left open checks again this often, so a long session still hears of a new version.
const RECHECK_SECONDS: f32 = 6.0 * 3600.0;

fn follow(
    mut updates: ResMut<Updates>,
    mut news: Option<ResMut<crate::news::News>>,
    session: Option<NonSend<crate::session::Session>>,
    time: Res<Time>,
    mut waited: Local<f32>,
) {
    *waited += time.delta_secs();
    if *waited >= RECHECK_SECONDS {
        *waited = 0.0;
        if updates.automatic {
            updates.check();
        }
    }
    let Some(latest) = updates
        .progress
        .as_ref()
        .and_then(|progress| progress.lock().ok().and_then(|r| r.try_iter().last()))
    else {
        return;
    };
    if let Status::Ready(version) = &latest
        && let Some(news) = news.as_mut()
    {
        news.say(
            format!("Flanders {version} is downloaded: it is installed when you restart the game (Esc menu)."),
            crate::news::Tone::Good,
            session.as_ref().map_or(0, |s| s.world().tick()),
        );
    }
    if let Status::Failed(why) = &latest {
        warn!("Update: {why}");
    }
    updates.status = latest;
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("v1.0.0", "0.9"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("1.0.0-beta", "1.0.0"));
        assert!(!newer("garbage", "0.1.0"));
    }

    #[test]
    fn only_manifests_signed_with_the_key_are_believed() {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let manifest = Manifest {
            version: "0.2.0".into(),
            packages: BTreeMap::from([(
                "windows-x86_64".into(),
                Package {
                    file: "flanders-windows-x86_64.tar.gz".into(),
                    sha256: "0".repeat(64),
                    size: 9,
                },
            )]),
        };
        let bytes = serde_json::to_vec(&manifest).unwrap();
        let mut signed = SIGNED_PREFIX.to_vec();
        signed.extend_from_slice(&bytes);
        let signature = URL_SAFE_NO_PAD.encode(pair.sign(&signed).as_ref());
        let key = pair.public_key().as_ref();
        assert_eq!(verify_manifest(key, &bytes, &signature).unwrap(), manifest);
        let mut tampered = bytes.clone();
        tampered[12] ^= 1;
        assert!(verify_manifest(key, &tampered, &signature).is_err());
        let other = Ed25519KeyPair::from_pkcs8(
            Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                .unwrap()
                .as_ref(),
        )
        .unwrap();
        assert!(verify_manifest(other.public_key().as_ref(), &bytes, &signature).is_err());
    }

    /// A manifest signed by web/tools/bevy-release-manifest.mjs with a throwaway key.
    #[test]
    fn manifests_signed_by_the_release_script_verify() {
        let key = URL_SAFE_NO_PAD
            .decode("wCql0298jZN_pDsU9ZmHby-EXw7DA2nSqS7nIYHiSkw")
            .unwrap();
        let manifest = "{\n  \"version\": \"0.2.0\",\n  \"packages\": {\n    \"linux-x86_64\": {\n      \"file\": \"flanders-linux-x86_64.tar.gz\",\n      \"sha256\": \"5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03\",\n      \"size\": 6\n    }\n  }\n}\n";
        let parsed = verify_manifest(&key, manifest.as_bytes(), "rq0VPH5ggOkr2FvVYDgmjwodD6RySllvOHPhZSQeUbY90INy_K6mbFjV6Oym-YuRncn7l2tyi5qxgIcZD-zhAA").unwrap();
        assert_eq!(parsed.version, "0.2.0");
        assert_eq!(parsed.packages["linux-x86_64"].size, 6);
    }

    #[test]
    fn packages_unpack_only_inside_the_game_folder() {
        let dir = std::env::temp_dir().join(format!("flanders-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("p.tar.gz");
        {
            let file = fs::File::create(&archive).unwrap();
            let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
                file,
                flate2::Compression::fast(),
            ));
            for (path, body) in [
                ("Flanders/assets/a.txt", "a"),
                ("Flanders/flanders-bevy", "exe"),
                ("Other/b.txt", "b"),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                tar.append_data(&mut header, path, body.as_bytes()).unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        }
        let staged = dir.join("staged");
        unpack(&archive, &staged).unwrap();
        assert_eq!(
            fs::read_to_string(staged.join("assets/a.txt")).unwrap(),
            "a"
        );
        assert!(staged.join("flanders-bevy").is_file());
        assert!(!staged.join("b.txt").exists());

        // Swapping keeps the old files aside.
        let game = dir.join("game");
        fs::create_dir_all(game.join("assets")).unwrap();
        fs::write(game.join("assets/a.txt"), "old").unwrap();
        let mut moved = Vec::new();
        swap_in(&staged, &staged, &game, &dir.join("old"), &mut moved).unwrap();
        assert_eq!(fs::read_to_string(game.join("assets/a.txt")).unwrap(), "a");
        assert_eq!(
            fs::read_to_string(dir.join("old/assets/a.txt")).unwrap(),
            "old"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
