//! Updates from GitHub Releases.
//!
//! The release workflow (.github/workflows/native-release.yml) publishes a package for every
//! platform and a manifest, `latest.json`, signed with the project's update key. The tester
//! workflow (windows-prerelease.yml) does the same for release candidates, with the manifest on
//! the rolling `tester` release. The game reads the manifest of the latest release, and a
//! release candidate that of the testers too. It checks the signature against the public key
//! built into it, and downloads the package for its platform in the background, beside the game.
//! The next time the game starts, before anything is loaded, the package and the manifest are
//! checked once more and installed. The old files are kept until then, and
//! put back if installing fails.
//!
//! Only a game built by those workflows, with the update key, updates itself. Saves and settings
//! live elsewhere and are never touched.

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
/// Beside the game, with a name nobody else uses: it may stand in a folder with other things.
const UPDATE_DIRECTORY: &str = ".flanders-update";
const ARCHIVE: &str = "package.tar.gz";
/// The launcher from before the game was called Belfry. Every package has it, because the shortcuts of an old copy open
/// it. A copy that never had one does without.
const OLD_LAUNCHER: &str = "Flanders.exe";
const MANIFEST: &str = "latest.json";
const SIGNATURE: &str = "latest.json.sig";
/// The rolling release with the manifest of the newest release candidate.
const TESTER_TAG: &str = "tester";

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

/// Written beside the executable by the packaging script. A copy without it is for the platform it was built for.
#[derive(Deserialize)]
struct Install {
    platform: String,
}

/// "1.2.10-rc.3" as (1, 2, 10) and 3. A release comes after all its candidates, and any other addition before them.
fn parse_version(text: &str) -> Option<(Vec<u64>, u64)> {
    let text = text.trim().trim_start_matches('v').split('+').next()?;
    let (core, candidate) = match text.split_once('-') {
        Some((core, addition)) => {
            (core, addition.strip_prefix("rc.").and_then(|number| number.parse().ok()).unwrap_or(0))
        }
        None => (text, u64::MAX),
    };
    let parts = core
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<u64>>>()?;
    (!parts.is_empty() && parts.len() <= 4).then_some((parts, candidate))
}

fn is_candidate(version: &str) -> bool {
    version.contains("-rc.")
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
        .map_err(|_| "The update is not signed by the Belfry release key: ignored.")?;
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
    let platform = fs::read(directory.join("install.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Install>(&bytes).ok())
        .map(|install| install.platform)
        .unwrap_or_else(|| format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH));
    Ok((directory, platform))
}

// ---------------------------------------------------------------- installing at start

/// Installs an update downloaded last time, before the game loads anything. Returns true when
/// the new version was started in this one's place, and this process should end.
pub(crate) fn install_staged() -> bool {
    let (Ok((directory, platform)), Some(key)) = (install_directory(), public_key()) else {
        return false;
    };
    match install_downloaded(&key, version(), &directory, &platform) {
        Ok(Some(version)) => println!("Updated to Belfry {version}"),
        Ok(None) => return false,
        Err(error) => {
            eprintln!("The downloaded update could not be installed: {error}");
            let _ = fs::remove_dir_all(directory.join(UPDATE_DIRECTORY));
            return false;
        }
    }
    if let Err(error) = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .spawn()
    }) {
        eprintln!("Restart Belfry to finish the update ({error}).");
    }
    true
}

/// Puts a downloaded update in place, and says which version it is. What lies in the folder is
/// checked again first: anybody could have put it there.
fn install_downloaded(key: &[u8], current: &str, directory: &Path, platform: &str) -> Result<Option<String>, String> {
    let update = directory.join(UPDATE_DIRECTORY);
    let old = update.join("old");
    // Old files from the last update are no longer in use.
    let _ = fs::remove_dir_all(&old);
    let (Ok(manifest), Ok(signature)) = (fs::read(update.join(MANIFEST)), fs::read_to_string(update.join(SIGNATURE)))
    else {
        return Ok(None);
    };
    let manifest = verify_manifest(key, &manifest, &signature)?;
    if !newer(&manifest.version, current) {
        return Err(format!("version {} is not newer than this one.", manifest.version));
    }
    let package = manifest.packages.get(platform).ok_or("it is for another computer.")?;
    let archive = update.join(ARCHIVE);
    let mut digest = ring::digest::Context::new(&ring::digest::SHA256);
    let mut open = fs::File::options();
    open.read(true);
    // Nobody writes to it between the check and the unpacking.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 1);
    let mut file = open.open(&archive).map_err(|error| error.to_string())?;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        match file.read(&mut buffer).map_err(|error| error.to_string())? {
            0 => break,
            count => digest.update(&buffer[..count]),
        }
    }
    if hex(digest.finish()) != package.sha256.to_ascii_lowercase() {
        return Err("it does not match its signed manifest.".into());
    }
    // Only what is in the package is installed: nothing may be left here from an earlier time.
    let staged = update.join("staged");
    if staged.exists() {
        fs::remove_dir_all(&staged).map_err(|error| error.to_string())?;
    }
    fs::create_dir(&staged).map_err(|error| error.to_string())?;
    unpack(&archive, &staged)?;
    drop(file);
    if !directory.join(OLD_LAUNCHER).exists() {
        let _ = fs::remove_file(staged.join(OLD_LAUNCHER));
    }
    let mut moved = Moved::new();
    if let Err(error) = swap_in(&staged, &staged, directory, &old, &mut moved) {
        put_back(moved);
        return Err(error.to_string());
    }
    for name in [MANIFEST, SIGNATURE, ARCHIVE] {
        let _ = fs::remove_file(update.join(name));
    }
    let _ = fs::remove_dir_all(&staged);
    Ok(Some(manifest.version))
}

fn hex(digest: ring::digest::Digest) -> String {
    digest.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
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
                let source = public_key().ok_or("This build has no update key.".to_string()).and_then(|key| {
                    let releases = format!("https://github.com/{REPOSITORY}/releases");
                    Ok(Source { client: client()?, releases, key })
                });
                let result = source.and_then(|source| fetch(&source, version(), &directory, &platform, &send));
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

/// Where updates come from, and the key they are signed with.
struct Source {
    client: reqwest::blocking::Client,
    releases: String,
    key: Vec<u8>,
}

/// A manifest with a good signature, and both as they were published.
struct Latest {
    manifest: Manifest,
    bytes: Vec<u8>,
    signature: Vec<u8>,
}

/// The newest version there is for a game of this version: a release candidate follows the
/// testers' manifest and the latest release, whichever is newer.
fn latest(source: &Source, current: &str) -> Result<Latest, String> {
    let read = |place: &str| {
        let base = format!("{}/{place}", source.releases);
        let bytes = read_small(&source.client, &format!("{base}/{MANIFEST}"))?;
        let signature = read_small(&source.client, &format!("{base}/{SIGNATURE}"))?;
        let manifest = verify_manifest(&source.key, &bytes, &String::from_utf8_lossy(&signature))?;
        Ok(Latest { manifest, bytes, signature })
    };
    let release = read("latest/download");
    if !is_candidate(current) {
        return release;
    }
    match (read(&format!("download/{TESTER_TAG}")), release) {
        (Ok(tester), Ok(release)) if newer(&release.manifest.version, &tester.manifest.version) => Ok(release),
        (Ok(tester), _) => Ok(tester),
        (Err(_), Ok(release)) => Ok(release),
        (Err(why), Err(_)) => Err(why),
    }
}

fn fetch(
    source: &Source,
    current: &str,
    directory: &Path,
    platform: &str,
    progress: &mpsc::Sender<Status>,
) -> Result<Status, String> {
    let Latest { manifest, bytes, signature } = latest(source, current)?;
    if !newer(&manifest.version, current) {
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
    let archive = update.join(ARCHIVE);
    // The manifest names the file inside the same release, so it is fetched by the tag.
    let url = format!("{}/download/v{}/{}", source.releases, manifest.version, package.file);
    let mut response = download(&source.client, &url, package.size)?;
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
    if received != package.size || hex(digest.finish()) != package.sha256.to_ascii_lowercase() {
        let _ = fs::remove_dir_all(&update);
        return Err("The downloaded update does not match its signed manifest: removed.".into());
    }
    // The manifest goes last: without it there is nothing to install.
    fs::write(update.join(SIGNATURE), signature)
        .and_then(|()| fs::write(update.join(MANIFEST), bytes))
        .map_err(|error| format!("Cannot write the update: {error}"))?;
    Ok(Status::Ready(manifest.version))
}

/// Unpacks the package's `Flanders/` folder (the name older versions look for) into `into`, refusing anything outside it.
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
            format!("Belfry {version} is downloaded: it is installed when you restart the game (Esc menu)."),
            crate::news::Tone::Good,
            session.as_ref().map_or(0, |s| s.world().tick()),
            false,
        );
    }
    if let Status::Failed(why) = &latest {
        warn!("Update: {why}");
    }
    updates.status = latest;
}

/// A release page on this computer.
#[cfg(test)]
pub(crate) mod test_site {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        sync::Arc,
        time::SystemTime,
    };

    pub(crate) fn client() -> reqwest::blocking::Client {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::blocking::Client::builder().no_proxy().build().unwrap()
    }

    /// Serves these files, published then. Returns the address, and what is asked for.
    pub(crate) fn serve(files: BTreeMap<String, Vec<u8>>, at: SystemTime) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        let date = httpdate::fmt_http_date(at);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let path = first.split(' ').nth(1).unwrap().trim_start_matches('/').to_string();
                let (status, body) = match files.get(&path) {
                    Some(body) => ("200 OK", body.as_slice()),
                    None => ("404 Not Found", &b""[..]),
                };
                log.lock().unwrap().push(path);
                let head = format!(
                    "HTTP/1.1 {status}\r\nLast-Modified: {date}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
            }
        });
        (base, asked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };

    fn package(body: &str) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for file in ["flanders-bevy.exe", "Belfry.exe", OLD_LAUNCHER] {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, format!("Flanders/{file}"), body.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    /// A page with these versions: the place of the manifest, its version, and whether our key signed it.
    fn releases(published: &[(&str, &str, bool)]) -> Source {
        let new_pair = || {
            let bytes = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
            Ed25519KeyPair::from_pkcs8(bytes.as_ref()).unwrap()
        };
        let (ours, other) = (new_pair(), new_pair());
        let mut files = BTreeMap::new();
        for (place, version, good) in published {
            let body = package(version);
            let file = "flanders-windows-x86_64.tar.gz".to_string();
            let sha256 = ring::digest::digest(&ring::digest::SHA256, &body);
            let sha256 = sha256.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
            let size = body.len() as u64;
            files.insert(format!("download/v{version}/{file}"), body);
            let packages = BTreeMap::from([("windows-x86_64".into(), Package { file, sha256, size })]);
            let manifest = serde_json::to_vec(&Manifest { version: version.to_string(), packages }).unwrap();
            let mut signed = SIGNED_PREFIX.to_vec();
            signed.extend_from_slice(&manifest);
            let signature = (if *good { &ours } else { &other }).sign(&signed);
            files.insert(format!("{place}/latest.json.sig"), URL_SAFE_NO_PAD.encode(signature.as_ref()).into_bytes());
            files.insert(format!("{place}/latest.json"), manifest);
        }
        let (releases, _) = test_site::serve(files, std::time::SystemTime::now());
        Source { client: test_site::client(), releases, key: ours.public_key().as_ref().to_vec() }
    }

    const TESTERS: &str = "download/tester";
    const PLAYERS: &str = "latest/download";

    #[test]
    fn an_older_candidate_downloads_the_newest_version() {
        let dir = std::env::temp_dir().join(format!("flanders-candidate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (send, _receive) = mpsc::channel();
        let get = |source: &Source, current: &str| fetch(source, current, &dir, "windows-x86_64", &send);
        // The next start: what is the game then?
        let start = |source: &Source, current: &str| {
            fs::write(dir.join("flanders-bevy.exe"), current).unwrap();
            let installed = install_downloaded(&source.key, current, &dir, "windows-x86_64");
            (installed, fs::read_to_string(dir.join("flanders-bevy.exe")).unwrap())
        };

        let testers = releases(&[(TESTERS, "0.2.1-rc.10", true)]);
        assert_eq!(get(&testers, "0.2.1-rc.9").unwrap(), Status::Ready("0.2.1-rc.10".into()));
        // files from an update that was broken off are not installed with it
        fs::create_dir_all(dir.join(UPDATE_DIRECTORY).join("staged")).unwrap();
        fs::write(dir.join(UPDATE_DIRECTORY).join("staged/left-over.dll"), "?").unwrap();
        assert_eq!(start(&testers, "0.2.1-rc.9"), (Ok(Some("0.2.1-rc.10".into())), "0.2.1-rc.10".into()));
        assert!(!dir.join("left-over.dll").exists());
        // the launcher with the old name is for who has it
        assert!(dir.join("Belfry.exe").exists() && !dir.join(OLD_LAUNCHER).exists());
        fs::write(dir.join(OLD_LAUNCHER), "old").unwrap();
        // once
        assert_eq!(start(&testers, "0.2.1-rc.10"), (Ok(None), "0.2.1-rc.10".into()));
        // the newest itself has nothing to fetch, and a release does not follow the testers
        assert_eq!(get(&testers, "0.2.1-rc.10").unwrap(), Status::Current);
        assert!(get(&testers, "0.2.0").is_err());

        // a candidate goes on to the release
        let both = releases(&[(TESTERS, "0.2.1-rc.10", true), (PLAYERS, "0.2.1", true)]);
        assert_eq!(get(&both, "0.2.1-rc.10").unwrap(), Status::Ready("0.2.1".into()));
        assert_eq!(start(&both, "0.2.1-rc.10"), (Ok(Some("0.2.1".into())), "0.2.1".into()));
        assert_eq!(fs::read_to_string(dir.join(OLD_LAUNCHER)).unwrap(), "0.2.1");
        let ahead = releases(&[(TESTERS, "0.3.0-rc.1", true), (PLAYERS, "0.2.1", true)]);
        assert_eq!(get(&ahead, "0.2.1-rc.10").unwrap(), Status::Ready("0.3.0-rc.1".into()));
        assert_eq!(get(&ahead, "0.2.1").unwrap(), Status::Current);

        // what lies ready is checked again: another key, a changed package, an older version
        assert!(start(&testers, "0.2.1-rc.10").0.is_err());
        assert!(start(&ahead, "0.3.0").0.is_err());
        fs::write(dir.join(UPDATE_DIRECTORY).join(ARCHIVE), "something else").unwrap();
        let (result, game) = start(&ahead, "0.2.1-rc.10");
        assert!(result.is_err());
        assert_eq!(game, "0.2.1-rc.10");

        // somebody else's signature is not believed
        let forged = releases(&[(TESTERS, "0.2.1-rc.10", false)]);
        assert!(get(&forged, "0.2.1-rc.9").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("v1.0.0", "0.9"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("1.0.0-beta", "1.0.0"));
        assert!(newer("0.2.1-rc.10", "0.2.1-rc.9"));
        assert!(!newer("0.2.1-rc.8", "0.2.1-rc.8"));
        assert!(newer("0.2.1", "0.2.1-rc.9"));
        assert!(!newer("0.2.1-rc.9", "0.2.1"));
        assert!(newer("0.2.2-rc.1", "0.2.1"));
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

    /// A manifest signed by tools/release/bevy-release-manifest.mjs with a throwaway key.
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
