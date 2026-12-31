//! Build a standard Win32 resource bundle using the checked-in icon and manifest.
//! MSVC and LLVM linkers consume .res files directly, GNU ld needs COFF.
use std::{env, fs, path::PathBuf, process::Command};
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
// VS_VERSIONINFO uses word counts for text values, byte counts for binary
// values, and DWORD alignment before each child. Keep this independent of
// the host SDK so the same resources work with MSVC and cross compilation.
fn version_node(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut data = vec![0, 0];
    let units = if text { value.len() / 2 } else { value.len() };
    data.extend((units as u16).to_le_bytes());
    data.extend(u16::from(text).to_le_bytes());
    data.extend(wide(key));
    data.resize(data.len().next_multiple_of(4), 0);
    data.extend_from_slice(value);
    for child in children {
        data.resize(data.len().next_multiple_of(4), 0);
        data.extend_from_slice(child);
    }
    let size = u16::try_from(data.len()).unwrap();
    data[..2].copy_from_slice(&size.to_le_bytes());
    data
}
fn version_info() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let major: u32 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
    let minor: u32 = env!("CARGO_PKG_VERSION_MINOR").parse().unwrap();
    let patch: u32 = env!("CARGO_PKG_VERSION_PATCH").parse().unwrap();
    let hi = major << 16 | minor;
    let lo = patch << 16;
    let fixed: Vec<u8> = [
        0xfeef04bd, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    // Explorer reads these independently of the app's language switch.
    let mut languages = Vec::new();
    let tables = [
        (0x0409u16, "Glance"),
        (0x0804, "余光"),
        (0x0411, "Glance"),
        (0x0407, "Glance"),
    ]
    .map(|(locale, product)| {
        languages.extend(locale.to_le_bytes());
        languages.extend(1200u16.to_le_bytes()); // Unicode
        let strings = [
            ("FileDescription", product),
            ("FileVersion", version),
            ("InternalName", "Glance"),
            ("OriginalFilename", "Glance.exe"),
            ("ProductName", product),
            ("ProductVersion", version),
        ]
        .map(|(name, value)| version_node(name, true, &wide(value), &[]));
        version_node(&format!("{locale:04X}04B0"), true, &[], &strings)
    });
    let lang = version_node("Translation", false, &languages, &[]);
    version_node(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            version_node("StringFileInfo", true, &[], &tables),
            version_node("VarFileInfo", true, &[], &[lang]),
        ],
    )
}
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, bytes: &[u8]) {
    for d in [
        bytes.len() as u32,
        32,
        0xffff | (kind as u32) << 16,
        0xffff | (id as u32) << 16,
        0,
        if kind == 0 { 0 } else { 0x1030 },
        0,
        0,
    ] {
        out.extend_from_slice(&d.to_le_bytes());
    }
    out.extend_from_slice(bytes);
    while out.len() % 4 != 0 {
        out.push(0)
    }
}
fn main() {
    println!("cargo:rerun-if-changed=assets/glance.ico");
    println!("cargo:rerun-if-changed=assets/glance.manifest");
    println!("cargo:rerun-if-env-changed=ISLAND_WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let ico = include_bytes!("assets/glance.ico");
    let mut group = ico[..6].to_vec();
    let mut bytes = Vec::new();
    entry(&mut bytes, 0, 0, &[]);
    let n = u16::from_le_bytes(ico[4..6].try_into().unwrap());
    for slot in 0..n {
        let j = 6 + 16 * (slot as usize);
        let ico_d = &ico[j..j + 16];
        let len = u32::from_le_bytes(ico_d[8..12].try_into().unwrap()) as usize;
        let off = u32::from_le_bytes(ico_d[12..16].try_into().unwrap()) as usize;
        entry(&mut bytes, 3, slot + 1, &ico[off..off + len]);
        group.extend_from_slice(&ico_d[..12]);
        group.extend_from_slice(&(slot + 1).to_le_bytes());
    }
    entry(&mut bytes, 14, 101, &group);
    entry(&mut bytes, 16, 1, &version_info());
    entry(&mut bytes, 24, 1, include_bytes!("assets/glance.manifest"));
    let file = out.join("glance.res");
    fs::write(&file, bytes).unwrap();
    let use_gnu = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu");
    let resource = if use_gnu && env::var("ISLAND_WINDRES").as_deref() != Ok("llvm") {
        let windres = env::var("ISLAND_WINDRES").unwrap_or_else(|_| "windres".into());
        let obj = out.join("glance.o");
        assert!(Command::new(windres)
            .args(["-J", "res", "-O", "coff", "-i"])
            .arg(file)
            .arg("-o")
            .arg(&obj)
            .status()
            .unwrap()
            .success());
        obj
    } else {
        file
    };
    println!(
        "cargo:rustc-link-arg-bin={}={}",
        env!("CARGO_PKG_NAME"),
        resource.display()
    );
}
