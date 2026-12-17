// Put the app icon in the Windows executable even before a window exists.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/flanders.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo provides OUT_DIR"));
    let resource = out.join("flanders.res");
    fs::write(
        &resource,
        icon_resource(include_bytes!("assets/flanders.ico")),
    )
    .expect("write the Windows icon resource");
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
