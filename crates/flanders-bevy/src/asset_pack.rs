//! The asset pack: the building and tree library, textures and baked scenery, fetched on
//! first start.
//!
//! The assets workflow (.github/workflows/assets.yml) bakes everything the game loads from
//! its `assets` folder and publishes it as `flanders-assets.tar.gz` on the rolling `assets`
//! release, next to the archive's SHA-256. When the model library is missing, the game
//! downloads the pack, checks it against that digest, and unpacks it into the asset folder
//! before anything is loaded. A cut-off download leaves the library missing, so the next
//! start tries again.

use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path},
    time::{Duration, Instant},
};

use crate::{scene, update};

const RELEASE_TAG: &str = "assets";
const ARCHIVE: &str = "flanders-assets.tar.gz";
const MAX_ARCHIVE: u64 = 4 * 1024 * 1024 * 1024;
const MAX_DIGEST: u64 = 1024;
/// Written into the asset folder after the downloader installs a pack: the SHA-256 of the
/// archive that was installed. A folder without it was made by hand (a local bake) and is
/// never replaced behind the user's back.
const STAMP: &str = ".pack-sha256";
/// What the asset manifest's signature covers before its bytes.
const SIGNED_PREFIX: &[u8] = b"flanders-assets-v1\n";
const MAX_MANIFEST: u64 = 16 * 1024;
/// How long the start-up freshness check waits for GitHub before it carries on offline.
const CHECK_TIMEOUT: Duration = Duration::from_secs(6);

/// What to do about the pack in the asset folder.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    /// Nothing to do (up to date, or it cannot be told).
    Keep,
    /// Download the published pack.
    Download,
    /// The folder is not managed by the downloader and differs from the published pack.
    Notify,
}

#[derive(serde::Deserialize)]
struct AssetManifest {
    sha256: String,
    /// Build time in seconds: it only ever grows, so an old pack cannot be replayed.
    version: u64,
}

/// What is published: its digest and, from a signed manifest, its version.
struct Published {
    digest: String,
    version: Option<u64>,
    signed: bool,
}

/// The published pack. A build with the update key believes only the signed manifest
/// (`assets.json` + `assets.json.sig`) and fails when it is missing or wrong; a build without
/// one falls back to the unsigned digest, which may be announced but never installed unasked.
fn published(client: &reqwest::blocking::Client, base: &str) -> Result<Published, String> {
    let Some(key) = update::public_key() else {
        return Ok(Published {
            digest: read_digest(client, &format!("{base}/{ARCHIVE}.sha256"), Some(CHECK_TIMEOUT))?,
            version: None,
            signed: false,
        });
    };
    let read = |name: &str| -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        get(client, &format!("{base}/{name}"), Some(CHECK_TIMEOUT))?
            .take(MAX_MANIFEST)
            .read_to_end(&mut bytes)
            .map_err(|_| format!("{name} was cut off."))?;
        Ok(bytes)
    };
    let manifest = read("assets.json")?;
    let signature = String::from_utf8(read("assets.json.sig")?)
        .map_err(|_| "The asset signature is damaged.".to_string())?;
    update::verify_signed(&key, SIGNED_PREFIX, &manifest, &signature)?;
    let parsed: AssetManifest = serde_json::from_slice(&manifest)
        .map_err(|_| "The asset manifest is damaged.".to_string())?;
    let digest = parsed.sha256.to_ascii_lowercase();
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The asset manifest's digest is not usable.".into());
    }
    Ok(Published { digest, version: Some(parsed.version), signed: true })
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

/// A signed pack older than the floor is a replay, and so is one as old as the floor when
/// the installed pack is itself that signed version (an unsigned pack may be replaced by the
/// signed one at the floor).
fn is_rollback(installed: Installed, published: &Published) -> bool {
    match (installed.floor, published.version) {
        (Some(floor), Some(version)) => version < floor || (version == floor && installed.signed),
        _ => false,
    }
}

/// The decision, from what is installed and what is published. `latest` is `None` when
/// GitHub could not be reached: the installed pack is then kept.
fn decide(
    library_present: bool,
    stamp: Option<&str>,
    latest: Option<&str>,
    forced: bool,
    replace: bool,
) -> Action {
    if !library_present || forced {
        return Action::Download;
    }
    match (stamp, latest) {
        (_, None) => Action::Keep,
        (Some(installed), Some(latest)) if installed.eq_ignore_ascii_case(latest) => Action::Keep,
        (Some(_), Some(_)) if replace => Action::Download,
        // The published digest is not signed yet (see docs/realism-plan.md, 11.10), so a
        // newer pack is announced but only installed when the player asks for it.
        (Some(_), Some(_)) | (None, Some(_)) => Action::Notify,
    }
}

/// Brings the asset folder up to date at start-up, before anything is loaded: downloads the
/// pack when the model library is missing, when `forced` (`--update-assets`), or when the
/// folder came from the downloader and a newer pack has been published. Setting
/// `FLANDERS_NO_ASSET_UPDATE` skips the check. A check that cannot reach GitHub keeps what
/// is installed.
pub(crate) fn ensure(assets: &Path, forced: bool, report: &mut Report) -> Result<(), String> {
    let library = assets.join(scene::MODEL_LIBRARY).is_file();
    let (stamp, installed) = read_stamp(assets);
    let checking = library && !forced;
    if checking
        && (std::env::var_os("FLANDERS_NO_ASSET_UPDATE").is_some()
            || std::env::var_os("FLANDERS_NO_UPDATE").is_some())
    {
        return Ok(());
    }
    let base = format!(
        "https://github.com/{}/releases/download/{RELEASE_TAG}",
        update::REPOSITORY
    );
    let client = update::client()?;
    // One way to learn what is published, for the check, a first install and a forced update.
    let latest = match published(&client, &base) {
        Ok(latest) => Some(latest),
        Err(error) if checking => {
            println!("Could not check for a newer asset pack ({error}); using the installed one.");
            None
        }
        Err(error) => return Err(error),
    };
    if let Some(latest) = &latest
        && stamp.as_deref().is_some_and(|installed| !installed.eq_ignore_ascii_case(&latest.digest))
        && is_rollback(installed, latest)
    {
        // Every path refuses it, a forced update too; the same digest (a repair) is fine.
        if checking {
            println!("The published asset pack is not newer than the installed one: kept.");
            return Ok(());
        }
        return Err("The published asset pack is older than the installed one: refused.".into());
    }
    // Replacing an installed pack unattended needs a verified signed manifest; a build
    // without the update key only announces a newer pack unless asked.
    let replace = latest.as_ref().is_some_and(|latest| latest.signed)
        || std::env::var_os("FLANDERS_AUTO_ASSET_UPDATE").is_some();
    match decide(
        library,
        stamp.as_deref(),
        latest.as_ref().map(|latest| latest.digest.as_str()),
        forced,
        replace,
    ) {
        Action::Keep => return Ok(()),
        Action::Notify => {
            println!(
                "A different asset pack than the one in {} is published. It is not replaced \
                 automatically: run with --update-assets to install it.",
                assets.display()
            );
            return Ok(());
        }
        Action::Download => {}
    }
    if library {
        println!("A newer asset pack is available: updating {}", assets.display());
    }
    let latest = latest.ok_or("The published asset pack could not be read.")?;
    install_published(&client, &base, assets, latest, installed, report)
}

/// Downloads the published pack (checked against its published digest),
/// unpacks it beside the asset folder and moves it in.
fn install_published(
    client: &reqwest::blocking::Client,
    base: &str,
    assets: &Path,
    latest: Published,
    installed: Installed,
    report: &mut Report,
) -> Result<(), String> {
    println!("Downloading the asset pack into {}", assets.display());
    let expected = latest.digest;

    let parent = assets
        .parent()
        .ok_or("The asset folder has no parent folder.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let staging = parent.join(".flanders-assets-download");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    let result = download_and_unpack(client, &format!("{base}/{ARCHIVE}"), &expected, &staging, report)
        .and_then(|()| install(&staging.join("assets"), assets))
        .and_then(|()| {
            // keep the highest version ever installed, so a repair cannot lower the bar
            let floor = latest.version.max(installed.floor);
            let provenance = if latest.signed { "signed" } else { "unsigned" };
            let stamp = match floor {
                Some(floor) => format!("{expected}\n{floor}\n{provenance}\n"),
                None => format!("{expected}\n\n{provenance}\n"),
            };
            fs::write(assets.join(STAMP), stamp)
                .map_err(|error| format!("Cannot record the installed asset pack: {error}"))
        });
    let _ = fs::remove_dir_all(&staging);
    result?;
    if !assets.join(scene::MODEL_LIBRARY).is_file() {
        return Err(format!("The asset pack has no {}.", scene::MODEL_LIBRARY));
    }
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

fn read_digest(
    client: &reqwest::blocking::Client,
    url: &str,
    timeout: Option<Duration>,
) -> Result<String, String> {
    let mut text = String::new();
    get(client, url, timeout)?
        .take(MAX_DIGEST)
        .read_to_string(&mut text)
        .map_err(|_| "The asset pack's digest was cut off.".to_string())?;
    let digest = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("The asset pack's digest is not usable.".into());
    }
    Ok(digest)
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

/// Moves the unpacked files into the asset folder, the model library last, so an interrupted
/// install is retried on the next start. Files already there are replaced.
fn install(from: &Path, to: &Path) -> Result<(), String> {
    if !from.is_dir() {
        return Err("The asset pack has no assets folder.".into());
    }
    fs::create_dir_all(to).map_err(|error| error.to_string())?;
    let mut entries = fs::read_dir(from)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    entries.sort_by_key(|entry| entry.file_name() == scene::MODEL_LIBRARY);
    for entry in entries {
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            install(&source, &target)?;
        } else {
            if target.is_file() {
                fs::remove_file(&target).map_err(|error| error.to_string())?;
            }
            fs::rename(&source, &target)
                .or_else(|_| fs::copy(&source, &target).map(|_| ()))
                .map_err(|error| format!("Cannot install {}: {error}", target.display()))?;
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
        let pack = |version| Published { digest: String::new(), version, signed: true };
        let signed = Installed { floor: Some(10), signed: true };
        let unsigned = Installed { floor: Some(10), signed: false };
        assert!(is_rollback(signed, &pack(Some(10))));
        assert!(is_rollback(signed, &pack(Some(9))));
        assert!(!is_rollback(signed, &pack(Some(11))));
        assert!(!is_rollback(Installed::default(), &pack(Some(1))));
        assert!(!is_rollback(signed, &pack(None)));
        // an unsigned pack over the floor can be replaced by the signed one at the floor
        assert!(!is_rollback(unsigned, &pack(Some(10))));
        assert!(is_rollback(unsigned, &pack(Some(9))));
    }

    #[test]
    fn the_installed_pack_is_compared_with_the_published_one() {
        let (a, b) = ("aa", "bb");
        // missing library or forced: always download
        assert_eq!(decide(false, None, None, false, false), Action::Download);
        assert_eq!(decide(true, Some(a), Some(a), true, false), Action::Download);
        // offline: keep what is installed
        assert_eq!(decide(true, Some(a), None, false, true), Action::Keep);
        // current is kept (case does not matter)
        assert_eq!(decide(true, Some("AA"), Some(a), false, true), Action::Keep);
        // outdated: announced, replaced only on request
        assert_eq!(decide(true, Some(a), Some(b), false, false), Action::Notify);
        assert_eq!(decide(true, Some(a), Some(b), false, true), Action::Download);
        // hand-made folder: never replaced silently
        assert_eq!(decide(true, None, Some(b), false, true), Action::Notify);
    }

    #[test]
    fn packs_unpack_only_their_assets_folder_and_install_the_library() {
        let root = std::env::temp_dir().join(format!("flanders-asset-pack-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let archive = root.join(ARCHIVE);
        {
            let gzip = flate2::write::GzEncoder::new(
                fs::File::create(&archive).unwrap(),
                flate2::Compression::fast(),
            );
            let mut tar = tar::Builder::new(gzip);
            for (path, body) in [
                ("assets/flanders-models.glb", &b"glb"[..]),
                ("assets/textures/stone/albedo.jpg", b"jpg"),
                ("elsewhere.txt", b"no"),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                tar.append_data(&mut header, path, body).unwrap();
            }
            tar.into_inner().unwrap().finish().unwrap();
        }
        let staging = root.join("staging");
        fs::create_dir_all(&staging).unwrap();
        unpack(&archive, &staging).unwrap();
        assert!(!staging.join("elsewhere.txt").exists());
        let assets = root.join("assets");
        install(&staging.join("assets"), &assets).unwrap();
        assert_eq!(fs::read(assets.join(scene::MODEL_LIBRARY)).unwrap(), b"glb");
        assert_eq!(
            fs::read(assets.join("textures/stone/albedo.jpg")).unwrap(),
            b"jpg"
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
