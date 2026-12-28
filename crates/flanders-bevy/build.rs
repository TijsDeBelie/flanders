// Put the app icon in the Windows executable even before a window exists, and the name that Windows shows for it (in the
// Task Manager, and when the firewall asks).
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/flanders.ico");
    println!("cargo:rerun-if-env-changed=FLANDERS_VERSION");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo provides OUT_DIR"));
    let resource = out.join("flanders.res");
    let version = env::var("FLANDERS_VERSION").or_else(|_| env::var("CARGO_PKG_VERSION")).expect("Cargo provides the version");
    let mut resources = icon_resource(include_bytes!("assets/flanders.ico"));
    entry(&mut resources, 16, 1, 0x30, &version_resource("Belfry", &version)); // RT_VERSION
    fs::write(&resource, resources).expect("write the Windows resources");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        println!("cargo:rerun-if-env-changed=WINDRES");
        let target =
            env::var("CARGO_CFG_TARGET_ARCH").expect("Cargo provides the target architecture");
        let windres = env::var_os("WINDRES")
            .unwrap_or_else(|| format!("{target}-w64-mingw32-windres").into());
        let object = out.join("flanders-icon.o");
        let status = Command::new(windres)
            .args(["-J", "res", "-O", "coff", "-i"])
            .arg(&resource)
            .arg("-o")
            .arg(&object)
            .status()
            .expect("run windres for the Windows GNU target");
        assert!(
            status.success(),
            "windres could not convert the icon resource"
        );
        println!("cargo:rustc-link-arg-bins={}", object.display());
    } else {
        println!("cargo:rustc-link-arg-bins={}", resource.display());
    }
}

fn icon_resource(ico: &[u8]) -> Vec<u8> {
    let count = u16::from_le_bytes(ico[4..6].try_into().unwrap());
    assert_eq!(&ico[..4], &[0, 0, 1, 0], "expected an ICO file");
    let mut res = Vec::new();
    entry(&mut res, 0, 0, 0, &[]); // Required null entry at the beginning of a .res file.
    let mut group = ico[..6].to_vec();
    for index in 0..count {
        let start = 6 + usize::from(index) * 16;
        let descriptor = &ico[start..start + 16];
        let length = u32::from_le_bytes(descriptor[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(descriptor[12..16].try_into().unwrap()) as usize;
        let id = index + 1;
        entry(&mut res, 3, id, 0x1030, &ico[offset..offset + length]); // RT_ICON
        group.extend_from_slice(&descriptor[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut res, 14, 1, 0x1030, &group); // RT_GROUP_ICON
    res
}

/// VS_VERSIONINFO: https://learn.microsoft.com/windows/win32/menurc/vs-versioninfo
fn version_resource(name: &str, version: &str) -> Vec<u8> {
    // 0.2.1-rc.23 is 0.2.1.23
    let mut numbers = version.split(|c: char| !c.is_ascii_digit()).filter_map(|number| number.parse::<u16>().ok());
    let [major, minor, patch, build] = std::array::from_fn(|_| u32::from(numbers.next().unwrap_or(0)));
    let (high, low) = (major << 16 | minor, patch << 16 | build);
    let fixed: Vec<u8> = [0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() };
    let texts = [("FileDescription", name), ("ProductName", name), ("FileVersion", version), ("ProductVersion", version)]
        .map(|(key, text)| block(key, (text.encode_utf16().count() + 1) as u16, 1, &wide(text), &[]));
    let table = block("040904B0", 0, 1, &[], &texts); // English, UTF-16
    let strings = block("StringFileInfo", 0, 1, &[], &[table]);
    let languages = block("VarFileInfo", 0, 1, &[], &[block("Translation", 4, 0, &[0x09, 0x04, 0xb0, 0x04], &[])]);
    block("VS_VERSION_INFO", fixed.len() as u16, 0, &fixed, &[strings, languages])
}

/// One block of it: its length, that of its value, whether that is text, its name, the value and the blocks inside.
/// Each part begins at a multiple of four.
fn block(key: &str, value_length: u16, text: u16, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let mut block: Vec<u8> = [0, value_length, text].into_iter().chain(key.encode_utf16()).chain([0]).flat_map(u16::to_le_bytes).collect();
    for part in std::iter::once(value).chain(inside.iter().map(Vec::as_slice)).filter(|part| !part.is_empty()) {
        block.resize(block.len().next_multiple_of(4), 0);
        block.extend_from_slice(part);
    }
    let length = (block.len() as u16).to_le_bytes();
    block[..2].copy_from_slice(&length);
    block
}

fn entry(res: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32_u32.to_le_bytes());
    for word in [0xffff, kind, 0xffff, id, 0, 0, flags, 0] {
        res.extend_from_slice(&word.to_le_bytes());
    }
    res.extend_from_slice(&[0; 8]); // Version and characteristics.
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
