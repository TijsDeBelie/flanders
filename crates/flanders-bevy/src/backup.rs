use std::{collections::BTreeMap, fs::File, io::Read, path::Path};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use game_core::World;
use ring::signature::{ED25519, Ed25519KeyPair, UnparsedPublicKey};
use serde::Deserialize;

use crate::{orders, session::WorldKind, village_origin};

const MAX_BYTES: u64 = 24 * 1024 * 1024;
const SAVE_PREFIX: &str = "flanders:save:v7:";
const IDENTITY: &str = "flanders:identity";

#[derive(Deserialize)]
struct Backup {
    format: String,
    version: u8,
    items: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Identity {
    #[serde(rename = "pub")]
    public_key: String,
    #[serde(rename = "priv")]
    private_key: Key,
}

#[derive(Deserialize)]
struct Key {
    kty: String,
    crv: String,
    x: String,
    d: String,
}

#[derive(Deserialize)]
struct SavedVillage {
    site: usize,
    tick: u64,
    epoch: Option<u32>,
    rules: Option<String>,
    log: Vec<SignedOrder>,
}

#[derive(Deserialize)]
struct SignedOrder {
    cmd: String,
    sig: String,
}

#[derive(Deserialize)]
struct Epoch {
    #[serde(default)]
    e: u32,
}

pub fn restore(path: &Path, selected: Option<&str>) -> Result<World, String> {
    let (mut world, end, entries) = replay_source(path, selected)?;
    orders::replay(&mut world, WorldKind::Village, end, entries, false)?;
    if !world.estate_active() {
        world.set_reserves(0, 0);
    }
    Ok(world)
}

pub(crate) fn replay_source(
    path: &Path,
    selected: Option<&str>,
) -> Result<(World, u64, Vec<orders::Entry>), String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Flanders backup exceeds the browser's 24 MiB import limit".into());
    }
    let backup: Backup =
        serde_json::from_slice(&bytes).map_err(|_| "invalid Flanders backup JSON")?;
    if backup.format != "flanders-backup" || backup.version != 1 {
        return Err("expected a version 1 Flanders backup".into());
    }
    let keys: Vec<_> = backup
        .items
        .keys()
        .filter(|key| key.starts_with(SAVE_PREFIX))
        .collect();
    let key = match (selected, keys.as_slice()) {
        (Some(selection), _) => keys
            .iter()
            .copied()
            .find(|key| key.as_str() == selection)
            .ok_or("the selected village is absent from the backup")?,
        (None, [key]) => key,
        (None, []) => return Err("backup has no village for browser map version 7".into()),
        (None, _) => {
            return Err(format!(
                "select one of the saved villages with --backup-key: {}",
                keys.iter()
                    .map(|key| key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    };
    let (name, slot) = save_location(&key[SAVE_PREFIX.len()..])?;
    let signer = match slot {
        Some(slot) => format!("{IDENTITY}:{slot}"),
        None => IDENTITY.to_owned(),
    };
    let public = verify_identity(
        backup
            .items
            .get(&signer)
            .ok_or("backup lacks the village's identity")?,
    )?;
    let save: SavedVillage =
        serde_json::from_str(&backup.items[key]).map_err(|_| "invalid saved village JSON")?;
    if save.tick > i32::MAX as u64 {
        return Err("invalid saved village tick".into());
    }
    let entries = validate_log(save.log, &public, save.epoch)?;
    // The browser applies the entire signed history before advancing to the saved tick.
    let end = entries
        .last()
        .map_or(save.tick, |entry| save.tick.max(entry.tick));
    let seed = world_seed(name);
    if let Some(rules) = save.rules.filter(|rules| !rules.is_empty()) {
        let current = game_core::rules_fingerprint(seed);
        if current != rules {
            eprintln!(
                "The village was saved under different rules. Replaying its signed history with the current rules."
            );
        }
    }
    let (x, y) = village_origin(seed, save.site)?;
    Ok((World::new_legacy(seed, x, y), end, entries))
}

fn save_location(key: &str) -> Result<(&str, Option<&str>), String> {
    let mut fields = key.split(':');
    let name = fields
        .next()
        .filter(|name| {
            !name.is_empty()
                && name.encode_utf16().count() <= 64
                && !name.chars().any(char::is_whitespace)
        })
        .ok_or("invalid saved world name")?;
    let slot = match fields.next() {
        Some("pve") => fields.next(),
        slot => slot,
    };
    if fields.next().is_some()
        || slot.is_some_and(|s| {
            s.is_empty()
                || s.len() > 32
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        })
    {
        return Err("invalid saved village slot".into());
    }
    Ok((name, slot))
}

fn verify_identity(text: &str) -> Result<Vec<u8>, String> {
    let key: Identity = serde_json::from_str(text).map_err(|_| "invalid backup identity")?;
    if key.private_key.kty != "OKP" || key.private_key.crv != "Ed25519" {
        return Err("expected an Ed25519 backup identity".into());
    }
    let public = STANDARD
        .decode(key.public_key)
        .map_err(|_| "invalid public key in backup")?;
    let x = URL_SAFE_NO_PAD
        .decode(key.private_key.x)
        .map_err(|_| "invalid identity coordinates in backup")?;
    let private = URL_SAFE_NO_PAD
        .decode(key.private_key.d)
        .map_err(|_| "invalid private key in backup")?;
    if x != public || Ed25519KeyPair::from_seed_and_public_key(&private, &public).is_err() {
        return Err("backup identity does not match its public key".into());
    }
    Ok(public)
}

fn validate_log(
    log: Vec<SignedOrder>,
    public: &[u8],
    stored_epoch: Option<u32>,
) -> Result<Vec<orders::Entry>, String> {
    let verifier = UnparsedPublicKey::new(&ED25519, public);
    let mut entries = Vec::with_capacity(log.len());
    let mut epoch = stored_epoch;
    for (index, signed) in log.into_iter().enumerate() {
        if signed.cmd.len() > 65_536 || signed.sig.len() > 200 {
            return Err(format!(
                "order {} exceeds the browser's wire size",
                index + 1
            ));
        }
        let signature = STANDARD
            .decode(signed.sig)
            .map_err(|_| format!("invalid signature at order {}", index + 1))?;
        verifier
            .verify(signed.cmd.as_bytes(), &signature)
            .map_err(|_| format!("signature check failed for order {}", index + 1))?;
        if epoch.is_none() {
            let first: Epoch = serde_json::from_str(&signed.cmd)
                .map_err(|_| "the first order has an invalid epoch")?;
            epoch = Some(first.e);
        }
        entries.push(orders::parse_signed(
            &signed.cmd,
            index,
            epoch.unwrap_or_default(),
        )?);
    }
    Ok(entries)
}

// Keep the browser's map salt and hash, including its high surrogate for non-BMP codepoints.
fn world_seed(name: &str) -> u64 {
    if name.len() <= 15
        && name.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(n) = name.parse::<u64>()
    {
        return n + 3_000_009;
    }
    name.to_lowercase().chars().chain("|map3".chars()).fold(
        1_469_598_103_934_665_603u64,
        |hash, ch| {
            let mut units = [0; 2];
            let first = ch.encode_utf16(&mut units)[0];
            (hash ^ u64::from(first)).wrapping_mul(1_099_511_628_211) & 0x0000_ffff_ffff_ffff
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;

    #[test]
    fn validates_exact_signed_command_bytes() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let cmd = r#"{"op":"reserve","tick":0,"n":0,"x":5,"y":0}"#;
        let sig = STANDARD.encode(pair.sign(cmd.as_bytes()).as_ref());
        let public = pair.public_key().as_ref();
        let valid = SignedOrder {
            cmd: cmd.into(),
            sig: sig.clone(),
        };
        assert_eq!(validate_log(vec![valid], public, Some(0)).unwrap().len(), 1);
        let edited = SignedOrder {
            cmd: cmd.replace("\"x\":5", "\"x\":6"),
            sig,
        };
        let error = validate_log(vec![edited], public, Some(0)).err().unwrap();
        assert!(error.contains("signature check failed"));
    }

    #[test]
    fn uses_the_browser_map_seed() {
        assert_eq!(world_seed("flanders"), 24_718_116_680_949);
        assert_eq!(world_seed("42"), 3_000_051);
    }
}
