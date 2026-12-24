//! The asset pack: the building and tree library, textures and baked scenery, fetched on
//! first start and kept up to date.
//!
//! The assets workflow (.github/workflows/assets.yml) bakes everything the game loads from
//! its `assets` folder and publishes it as `flanders-assets.tar.gz` on the rolling `assets`
//! release, next to a signed manifest with the archive's SHA-256 and version. Every start
//! compares the installed pack with the published one. When it is missing or older, the game
//! downloads the published pack, checks it against that digest, and puts it in the place of
//! the old one before anything is loaded. When that fails the old pack stays, and the next
//! start tries again.

use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path},
    time::{Duration, Instant, SystemTime},
};

use crate::{scene, update};

const RELEASE_TAG: &str = "assets";
const ARCHIVE: &str = "flanders-assets.tar.gz";
const MAX_ARCHIVE: u64 = 4 * 1024 * 1024 * 1024;
/// Written into the asset folder after the downloader installs a pack, and by the workflow that
/// packages a tester build: the SHA-256 of the archive that was installed. A folder without it
/// was made by hand (a local bake, or an archive unpacked by hand).
const STAMP: &str = ".pack-sha256";
/// What the asset manifest's signature covers before its bytes.
const SIGNED_PREFIX: &[u8] = b"flanders-assets-v1\n";
const MAX_MANIFEST: u64 = 16 * 1024;
/// How long the start-up freshness check waits for GitHub before it carries on offline.
const CHECK_TIMEOUT: Duration = Duration::from_secs(6);

/// Where packs come from, and the key they are signed with. A build from source has no key: it
/// trusts GitHub for the manifest, as it does for its first pack.
struct Source {
    client: reqwest::blocking::Client,
    base: String,
    key: Option<Vec<u8>>,
}

/// What is in the asset folder.
#[derive(Debug, PartialEq, Eq)]
enum Folder<'a> {
    /// No model library: there is nothing to play with.
    Missing,
    /// A pack the downloader or a packaged build put there: its archive's digest.
    Pack(&'a str),
    /// Put there by hand, before the published pack was made or not.
    Loose { older: bool },
}

/// What to do about the pack in the asset folder.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    /// Nothing to do: it is the published one.
    Keep,
    /// Put the published pack in its place.
    Download,
    /// A folder made by hand after the published pack: only say so.
    Notify,
}

#[derive(serde::Deserialize)]
struct AssetManifest {
    sha256: String,
    /// Only ever grows, so an old pack cannot be replayed.
    version: u64,
}

/// What is published.
struct Published {
    digest: String,
    version: u64,
    signed: bool,
    /// When it was published.
    at: Option<SystemTime>,
}

/// The published pack, from its manifest (`assets.json`). A build with the update key believes it
/// only with a good signature (`assets.json.sig`).
fn published(source: &Source) -> Result<Published, String> {
    let read = |name: &str| -> Result<(Vec<u8>, Option<SystemTime>), String> {
        let response = get(&source.client, &format!("{}/{name}", source.base), Some(CHECK_TIMEOUT))?;
        let at = response
            .headers()
            .get("last-modified")
            .and_then(|date| httpdate::parse_http_date(date.to_str().ok()?).ok());
        let mut bytes = Vec::new();
        response
            .take(MAX_MANIFEST)
            .read_to_end(&mut bytes)
            .map_err(|_| format!("{name} was cut off."))?;
        Ok((bytes, at))
    };
    let (manifest, at) = read("assets.json")?;
    if let Some(key) = &source.key {
        let signature = String::from_utf8(read("assets.json.sig")?.0)
            .map_err(|_| "The asset signature is damaged.".to_string())?;
        update::verify_signed(key, SIGNED_PREFIX, &manifest, &signature)?;
    }
    let parsed: AssetManifest = serde_json::from_slice(&manifest)
        .map_err(|_| "The asset manifest is damaged.".to_string())?;
    let digest = parsed.sha256.to_ascii_lowercase();
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The asset manifest's digest is not usable.".into());
    }
    Ok(Published { digest, version: parsed.version, signed: source.key.is_some(), at })
}

/// What the stamp records about the installed pack.
#[derive(Default, Clone, Copy)]
struct Installed {
    /// The highest signed version ever installed: the rollback floor.
    floor: Option<u64>,
    /// Whether the pack in the folder itself came from a verified signed manifest.
    signed: bool,
}

/// The installed pack's stamp: its digest, then the floor, then `signed` or `unsigned`.
fn read_stamp(assets: &Path) -> (Option<String>, Installed) {
    let text = match fs::read_to_string(assets.join(STAMP)) {
        Ok(text) => text,
        // no stamp: a first install, or a folder made by hand
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        // unreadable: do not guess; the floor is unknown, so nothing replaces it unasked
        Err(_) => return (Some("unreadable".into()), Installed { floor: Some(u64::MAX), signed: true }),
    };
    let mut lines = text.lines();
    let digest = lines.next().map(|line| line.trim().to_string()).filter(|line| !line.is_empty());
    let floor = lines.next().and_then(|line| line.trim().parse().ok());
    let signed = lines.next().is_some_and(|line| line.trim() == "signed");
    (digest, Installed { floor, signed })
}

/// A pack older than the floor is a replay, and so is one as old as the floor when the
/// installed pack is itself that signed version (an unsigned pack may be replaced by the
/// signed one at the floor).
fn is_rollback(installed: Installed, published: &Published) -> bool {
    installed.floor.is_some_and(|floor| {
        published.version < floor || (published.version == floor && installed.signed)
    })
}

/// The decision, from what is installed and what is published.
fn decide(folder: Folder, latest: &str, forced: bool) -> Action {
    match folder {
        _ if forced => Action::Download,
        Folder::Missing => Action::Download,
        Folder::Pack(installed) if installed.eq_ignore_ascii_case(latest) => Action::Keep,
        Folder::Pack(_) | Folder::Loose { older: true } => Action::Download,
        Folder::Loose { older: false } => Action::Notify,
    }
}

/// Whether the models in a folder without a stamp were made before the published pack.
fn is_older(assets: &Path, published: &Published) -> bool {
    let made = [scene::MODEL_LIBRARY, scene::NATIVE_BUILDINGS]
        .into_iter()
        .filter_map(|name| fs::metadata(assets.join(name)).ok()?.modified().ok())
        .max();
    matches!((made, published.at), (Some(made), Some(at)) if made < at)
}

/// Brings the asset folder up to date at start-up, before anything is loaded: puts the published
/// pack there when the model library is missing, when `forced` (`--update-assets`), or when what
/// is there is older. A folder made after the published pack (a local bake), or one that
/// `FLANDERS_ASSETS` points to without a stamp, is left alone. `FLANDERS_NO_ASSET_UPDATE` skips
/// the check. When GitHub cannot be reached, what is installed is used.
pub(crate) fn ensure(assets: &Path, forced: bool, report: &mut Report) -> Result<(), String> {
    if !forced
        && assets.join(scene::MODEL_LIBRARY).is_file()
        && (std::env::var_os("FLANDERS_NO_ASSET_UPDATE").is_some()
            || std::env::var_os("FLANDERS_NO_UPDATE").is_some())
    {
        return Ok(());
    }
    let key = update::public_key();
    if key.is_none() && update::has_key() {
        return Err("This build's update key is damaged.".into());
    }
    let source = Source {
        client: update::client()?,
        base: format!(
            "https://github.com/{}/releases/download/{RELEASE_TAG}",
            update::REPOSITORY
        ),
        key,
    };
    let chosen = std::env::var_os("FLANDERS_ASSETS").is_some();
    bring_up_to_date(&source, assets, forced, chosen, report)
}

/// `chosen`: the player pointed the game to this folder.
fn bring_up_to_date(
    source: &Source,
    assets: &Path,
    forced: bool,
    chosen: bool,
    report: &mut Report,
) -> Result<(), String> {
    let playable = || assets.join(scene::MODEL_LIBRARY).is_file();
    let present = playable();
    // Then a problem is no reason not to play.
    let checking = present && !forced;
    let (stamp, installed) = read_stamp(assets);
    let latest = match published(source) {
        Ok(latest) => latest,
        Err(error) if checking => {
            println!("Could not check for a newer asset pack ({error}); using the installed one.");
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    if stamp.as_deref().is_some_and(|installed| !installed.eq_ignore_ascii_case(&latest.digest))
        && is_rollback(installed, &latest)
    {
        // Every path refuses it, a forced update too; the same digest (a repair) is fine.
        if checking {
            println!("The published asset pack is not newer than the installed one: kept.");
            return Ok(());
        }
        return Err("The published asset pack is older than the installed one: refused.".into());
    }
    let folder = match stamp.as_deref() {
        _ if !present => Folder::Missing,
        Some(digest) => Folder::Pack(digest),
        None => Folder::Loose { older: !chosen && is_older(assets, &latest) },
    };
    match decide(folder, &latest.digest, forced) {
        Action::Keep => {
            println!("The asset pack is the latest one.");
            return Ok(());
        }
        Action::Notify => {
            println!(
                "The assets in {} were put there by hand, and are not the published pack. They are \
                 kept: run with --update-assets to replace them.",
                assets.display()
            );
            return Ok(());
        }
        Action::Download => {}
    }
    if present {
        println!("A newer asset pack is available: replacing the one in {}", assets.display());
    }
    match install_published(source, assets, latest, installed, report) {
        Err(error) if checking && playable() => {
            println!("The new asset pack could not be installed ({error}) Using the old one; the next start tries again.");
            Ok(())
        }
        result => result,
    }
}

/// Downloads the published pack (checked against its published digest), unpacks it beside the
/// asset folder and moves it in.
fn install_published(
    source: &Source,
    assets: &Path,
    latest: Published,
    installed: Installed,
    report: &mut Report,
) -> Result<(), String> {
    println!("Downloading the asset pack into {}", assets.display());
    // Beside the folder itself, not beside a link to it: files are moved, so it has to be the same drive.
    let place = fs::canonicalize(assets).unwrap_or_else(|_| assets.to_path_buf());
    let parent = place
        .parent()
        .ok_or("The asset folder has no parent folder.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let staging = parent.join(".flanders-assets-download");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    let url = format!("{}/{ARCHIVE}", source.base);
    let result = download_and_unpack(&source.client, &url, &latest.digest, &staging, report)
        .and_then(|()| install(&staging, assets))
        .and_then(|()| {
            // Keep the highest version ever installed, so a repair cannot lower the bar. Without a signature a
            // manifest can say any version: it does not raise the bar.
            let floor = if latest.signed { installed.floor.max(Some(latest.version)) } else { installed.floor };
            let floor = floor.map(|floor| floor.to_string()).unwrap_or_default();
            let provenance = if latest.signed { "signed" } else { "unsigned" };
            fs::write(assets.join(STAMP), format!("{}\n{floor}\n{provenance}\n", latest.digest))
                .map_err(|error| format!("Cannot record the installed asset pack: {error}"))
        });
    let _ = fs::remove_dir_all(&staging);
    result?;
    println!("Asset pack installed.");
    Ok(())
}

fn get(
    client: &reqwest::blocking::Client,
    url: &str,
    timeout: Option<Duration>,
) -> Result<reqwest::blocking::Response, String> {
    let mut request = client.get(url);
    if let Some(timeout) = timeout {
        request = request.timeout(timeout);
    }
    let response = request
        .send()
        .map_err(|error| format!("Could not reach GitHub to download the assets: {error}"))?;
    if response.status().as_u16() == 404 {
        return Err(format!(
            "No asset pack has been published yet at {url}. Run the Assets workflow on GitHub first."
        ));
    }
    if !response.status().is_success() {
        return Err(format!(
            "GitHub answered {} when downloading the assets.",
            response.status()
        ));
    }
    Ok(response)
}

fn download_and_unpack(
    client: &reqwest::blocking::Client,
    url: &str,
    expected: &str,
    staging: &Path,
    report: &mut Report,
) -> Result<(), String> {
    let mut response = get(client, url, None)?;
    let total = response.content_length().filter(|&length| length > 0);
    if total.is_some_and(|length| length > MAX_ARCHIVE) {
        return Err("The asset pack is larger than expected: ignored.".into());
    }
    let archive = staging.join(ARCHIVE);
    let mut file = fs::File::create(&archive).map_err(|error| error.to_string())?;
    let mut digest = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0; 256 * 1024];
    let mut received = 0u64;
    let mut shown = Instant::now();
    loop {
        let count = response.read(&mut buffer).map_err(|_| {
            "The asset download was cut off: it starts again next time.".to_string()
        })?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > MAX_ARCHIVE {
            return Err("The asset pack is larger than expected: ignored.".into());
        }
        digest.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|error| format!("Cannot write the asset pack: {error}"))?;
        if shown.elapsed().as_millis() >= 250 {
            shown = Instant::now();
            report(received, total);
        }
    }
    report(received, total);
    println!();
    drop(file);
    let hex: String = digest
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if hex != expected {
        return Err("The downloaded asset pack does not match its digest: removed.".into());
    }
    println!("Unpacking the asset pack...");
    unpack(&archive, staging)?;
    let _ = fs::remove_file(&archive);
    Ok(())
}

/// Told how many bytes of the pack are in, and of how many.
pub(crate) type Report<'a> = dyn FnMut(u64, Option<u64>) + 'a;

/// The progress of a download, for the console.
pub(crate) fn print_progress(received: u64, total: Option<u64>) {
    let mib = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    match total {
        Some(total) => print!(
            "\r  {:.0} / {:.0} MiB ({}%)   ",
            mib(received),
            mib(total),
            received * 100 / total
        ),
        None => print!("\r  {:.0} MiB   ", mib(received)),
    }
    let _ = std::io::stdout().flush();
}

/// Unpacks the archive's `assets/` folder into `into/assets`, refusing anything outside it.
fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|error| error.to_string())?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for entry in tar.entries().map_err(|_| "The asset pack is damaged.")? {
        let mut entry = entry.map_err(|_| "The asset pack is damaged.")?;
        let path = entry
            .path()
            .map_err(|_| "The asset pack is damaged.")?
            .into_owned();
        if !path.starts_with("assets") {
            continue;
        }
        if path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err("The asset pack has unsafe paths: ignored.".into());
        }
        let kind = entry.header().entry_type();
        let target = into.join(&path);
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(|error| error.to_string())?;
        } else if kind.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            entry
                .unpack(&target)
                .map_err(|error| format!("Cannot unpack the assets: {error}"))?;
        }
    }
    Ok(())
}

/// Moves the unpacked files into the asset folder, over those already there. The model library
/// goes last, so a first install that is interrupted is seen as missing. When a file cannot be
/// replaced, everything is put back.
fn install(staging: &Path, assets: &Path) -> Result<(), String> {
    let from = staging.join("assets");
    let last = staging.join("last");
    let failed = |error: std::io::Error| format!("Cannot install the asset pack: {error}.");
    if !from.join(scene::MODEL_LIBRARY).is_file() {
        return Err(format!("The asset pack has no {}.", scene::MODEL_LIBRARY));
    }
    fs::create_dir_all(assets).map_err(failed)?;
    fs::create_dir_all(&last).map_err(failed)?;
    fs::rename(from.join(scene::MODEL_LIBRARY), last.join(scene::MODEL_LIBRARY)).map_err(failed)?;
    let mut moved = update::Moved::new();
    for part in [&from, &last] {
        if let Err(error) = update::swap_in(part, part, assets, &staging.join("old"), &mut moved) {
            update::put_back(moved);
            return Err(failed(error));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asset_manifest_signature_is_bound_to_its_own_prefix() {
        use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
        use ring::{rand::SystemRandom, signature::{Ed25519KeyPair, KeyPair}};
        let pair = Ed25519KeyPair::from_pkcs8(
            Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap().as_ref(),
        )
        .unwrap();
        let manifest = br#"{"sha256":"00","size":1}"#;
        let sign = |prefix: &[u8]| {
            let mut signed = prefix.to_vec();
            signed.extend_from_slice(manifest);
            URL_SAFE_NO_PAD.encode(pair.sign(&signed).as_ref())
        };
        let key = pair.public_key().as_ref();
        assert!(update::verify_signed(key, SIGNED_PREFIX, manifest, &sign(SIGNED_PREFIX)).is_ok());
        // a game-update signature must not vouch for an asset pack, nor the reverse
        assert!(update::verify_signed(key, SIGNED_PREFIX, manifest, &sign(update::SIGNED_PREFIX)).is_err());
        assert!(update::verify_signed(key, SIGNED_PREFIX, b"{}", &sign(SIGNED_PREFIX)).is_err());
    }

    #[test]
    fn an_older_signed_pack_is_a_rollback() {
        let pack = |version| Published { digest: String::new(), version, signed: true, at: None };
        let signed = Installed { floor: Some(10), signed: true };
        let unsigned = Installed { floor: Some(10), signed: false };
        assert!(is_rollback(signed, &pack(10)));
        assert!(is_rollback(signed, &pack(9)));
        assert!(!is_rollback(signed, &pack(11)));
        assert!(!is_rollback(Installed::default(), &pack(1)));
        // an unsigned pack over the floor can be replaced by the signed one at the floor
        assert!(!is_rollback(unsigned, &pack(10)));
        assert!(is_rollback(unsigned, &pack(9)));
    }

    #[test]
    fn the_installed_pack_is_compared_with_the_published_one() {
        let (a, b) = ("aa", "bb");
        // missing library or forced: always download
        assert_eq!(decide(Folder::Missing, a, false), Action::Download);
        assert_eq!(decide(Folder::Pack(a), a, true), Action::Download);
        // current is kept (case does not matter), another one replaced
        assert_eq!(decide(Folder::Pack("AA"), a, false), Action::Keep);
        assert_eq!(decide(Folder::Pack(a), b, false), Action::Download);
        // made by hand: replaced by a newer pack, but a later bake is left alone
        assert_eq!(decide(Folder::Loose { older: true }, b, false), Action::Download);
        assert_eq!(decide(Folder::Loose { older: false }, b, false), Action::Notify);
    }

    fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, body) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, path, body.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    /// A release page on this computer, with one pack that was published an hour ago.
    struct Release {
        source: Source,
        asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        root: std::path::PathBuf,
    }

    impl Release {
        fn new(name: &str, pack: Vec<u8>, promised: &[u8], sign_as_published: bool) -> Self {
            use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
            use ring::{rand::SystemRandom, signature::{Ed25519KeyPair, KeyPair}};
            use std::io::{BufRead, BufReader};
            let digest = ring::digest::digest(&ring::digest::SHA256, promised);
            let hex: String = digest.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
            let manifest = format!(r#"{{"sha256":"{hex}","size":{},"version":7}}"#, promised.len()).into_bytes();
            let pair = Ed25519KeyPair::from_pkcs8(
                Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap().as_ref(),
            )
            .unwrap();
            let mut signed = if sign_as_published { SIGNED_PREFIX.to_vec() } else { b"other\n".to_vec() };
            signed.extend_from_slice(&manifest);
            let signature = URL_SAFE_NO_PAD.encode(pair.sign(&signed).as_ref()).into_bytes();
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let log = asked.clone();
            let date = httpdate::fmt_http_date(SystemTime::now() - Duration::from_secs(3600));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                    let first = lines.next().unwrap().unwrap();
                    while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                    let path = first.split(' ').nth(1).unwrap().trim_start_matches('/').to_string();
                    let body = match path.as_str() {
                        "assets.json" => &manifest,
                        "assets.json.sig" => &signature,
                        ARCHIVE => &pack,
                        other => panic!("nobody publishes {other}"),
                    };
                    log.lock().unwrap().push(path);
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nLast-Modified: {date}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
                }
            });
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
            let client = reqwest::blocking::Client::builder().no_proxy().build().unwrap();
            let root = std::env::temp_dir().join(format!("flanders-pack-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("assets/textures")).unwrap();
            let key = Some(pair.public_key().as_ref().to_vec());
            Self { source: Source { client, base, key }, asked, root }
        }

        /// Old art in the asset folder, made this long ago.
        fn old_art(&self, age: Duration) {
            for file in [scene::MODEL_LIBRARY, scene::NATIVE_BUILDINGS, "textures/a.jpg"] {
                let path = self.root.join("assets").join(file);
                fs::write(&path, "old").unwrap();
                fs::File::options().write(true).open(&path).unwrap().set_modified(SystemTime::now() - age).unwrap();
            }
        }

        fn stamp(&self, digest: &str) {
            fs::write(self.root.join("assets").join(STAMP), format!("{digest}\n3\nsigned\n")).unwrap();
        }

        fn start(&self, forced: bool, chosen: bool) -> Result<(), String> {
            bring_up_to_date(&self.source, &self.root.join("assets"), forced, chosen, &mut |_, _| {})
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.root.join("assets").join(file)).unwrap_or_default()
        }

        fn downloads(&self) -> usize {
            self.asked.lock().unwrap().iter().filter(|path| *path == ARCHIVE).count()
        }
    }

    impl Drop for Release {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn new_art() -> Vec<u8> {
        archive(&[
            ("assets/flanders-models.glb", "new"),
            ("assets/flanders-buildings.glb", "new"),
            ("assets/textures/a.jpg", "new"),
            ("assets/textures/b.jpg", "new"),
            ("elsewhere.txt", "no"),
        ])
    }

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn an_old_pack_is_replaced_once() {
        let release = Release::new("stamped", new_art(), &new_art(), true);
        release.old_art(48 * HOUR);
        release.stamp(&"0".repeat(64));
        fs::write(release.root.join("assets/mine.glb"), "mine").unwrap();
        release.start(false, false).unwrap();
        for file in ["flanders-models.glb", "flanders-buildings.glb", "textures/a.jpg", "textures/b.jpg"] {
            assert_eq!(release.read(file), "new", "{file}");
        }
        assert_eq!(release.read("mine.glb"), "mine");
        assert!(!release.root.join("elsewhere.txt").exists());
        assert!(!release.root.join(".flanders-assets-download").exists());
        assert!(release.read(STAMP).ends_with("\n7\nsigned\n"));
        // now it is the latest: nothing is downloaded again
        release.start(false, false).unwrap();
        assert_eq!(release.downloads(), 1);
    }

    #[test]
    fn art_put_there_by_hand_is_replaced_by_a_newer_pack_only() {
        let release = Release::new("loose", new_art(), &new_art(), true);
        release.old_art(Duration::from_secs(60)); // baked here after the pack was published
        release.start(false, false).unwrap();
        assert_eq!((release.read("textures/a.jpg").as_str(), release.downloads()), ("old", 0));
        release.old_art(48 * HOUR);
        release.start(false, true).unwrap(); // a folder the player pointed to
        assert_eq!((release.read("textures/a.jpg").as_str(), release.downloads()), ("old", 0));
        release.start(false, false).unwrap();
        assert_eq!((release.read("textures/a.jpg").as_str(), release.downloads()), ("new", 1));
    }

    #[test]
    fn a_bad_download_or_signature_leaves_the_old_pack() {
        let release = Release::new("damaged", b"cut off".to_vec(), &new_art(), true);
        release.old_art(48 * HOUR);
        release.start(false, false).unwrap();
        assert_eq!((release.read(scene::MODEL_LIBRARY).as_str(), release.downloads()), ("old", 1));
        assert!(release.start(true, false).is_err()); // asked for: say so
        fs::remove_file(release.root.join("assets").join(scene::MODEL_LIBRARY)).unwrap();
        assert!(release.start(false, false).is_err()); // nothing to play with

        let forged = Release::new("forged", new_art(), &new_art(), false);
        forged.old_art(48 * HOUR);
        forged.start(false, false).unwrap();
        assert_eq!((forged.read(scene::MODEL_LIBRARY).as_str(), forged.downloads()), ("old", 0));
    }

    #[test]
    fn an_install_that_cannot_finish_puts_the_old_files_back() {
        let release = Release::new("blocked", new_art(), &new_art(), true);
        release.old_art(48 * HOUR);
        // a file where the pack has a folder
        fs::remove_dir_all(release.root.join("assets/textures")).unwrap();
        fs::write(release.root.join("assets/textures"), "in the way").unwrap();
        release.start(false, false).unwrap();
        assert_eq!(release.downloads(), 1);
        for file in [scene::MODEL_LIBRARY, scene::NATIVE_BUILDINGS] {
            assert_eq!(release.read(file), "old", "{file}");
        }
        assert_eq!(release.read(STAMP), "");
    }

    #[test]
    fn a_build_without_the_key_takes_the_pack_but_not_its_version() {
        let mut release = Release::new("keyless", new_art(), &new_art(), true);
        release.source.key = None;
        release.old_art(48 * HOUR);
        release.start(false, false).unwrap();
        assert_eq!(release.read(scene::MODEL_LIBRARY), "new");
        assert!(release.read(STAMP).ends_with("\n\nunsigned\n"));
        release.start(false, false).unwrap();
        assert_eq!(release.downloads(), 1);
    }

    #[test]
    fn a_first_start_downloads_the_pack() {
        let release = Release::new("first", new_art(), &new_art(), true);
        fs::remove_dir_all(release.root.join("assets")).unwrap();
        release.start(false, false).unwrap();
        assert_eq!(release.read(scene::MODEL_LIBRARY), "new");
    }
}
