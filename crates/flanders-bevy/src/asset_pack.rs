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
    time::Instant,
};

use crate::{scene, update};

const RELEASE_TAG: &str = "assets";
const ARCHIVE: &str = "flanders-assets.tar.gz";
const MAX_ARCHIVE: u64 = 4 * 1024 * 1024 * 1024;
const MAX_DIGEST: u64 = 1024;

/// Downloads and unpacks the asset pack into `assets` when its model library is missing.
pub(crate) fn ensure(assets: &Path) -> Result<(), String> {
    if assets.join(scene::MODEL_LIBRARY).is_file() {
        return Ok(());
    }
    let base = format!(
        "https://github.com/{}/releases/download/{RELEASE_TAG}",
        update::REPOSITORY
    );
    println!(
        "The building and tree library is missing: downloading the asset pack into {}",
        assets.display()
    );
    let client = update::client()?;
    let expected = read_digest(&client, &format!("{base}/{ARCHIVE}.sha256"))?;

    let parent = assets
        .parent()
        .ok_or("The asset folder has no parent folder.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let staging = parent.join(".flanders-assets-download");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    let result = download_and_unpack(&client, &format!("{base}/{ARCHIVE}"), &expected, &staging)
        .and_then(|()| install(&staging.join("assets"), assets));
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
) -> Result<reqwest::blocking::Response, String> {
    let response = client
        .get(url)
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

fn read_digest(client: &reqwest::blocking::Client, url: &str) -> Result<String, String> {
    let mut text = String::new();
    get(client, url)?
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
) -> Result<(), String> {
    let mut response = get(client, url)?;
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
        if shown.elapsed().as_secs() >= 1 {
            shown = Instant::now();
            print_progress(received, total);
        }
    }
    print_progress(received, total);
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

fn print_progress(received: u64, total: Option<u64>) {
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
