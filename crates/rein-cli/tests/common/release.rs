//! Files as a release has them, made of whatever a test wants.

use std::process::Command;

pub const EXE: &str = if cfg!(windows) { "rein.exe" } else { "rein" };

pub fn archive_name() -> String {
    let cpu = std::env::consts::ARCH;
    match std::env::consts::OS {
        "macos" => format!("rein-{cpu}-apple-darwin.tar.gz"),
        "windows" => "rein-x86_64-pc-windows-msvc.zip".to_string(),
        _ => format!("rein-{cpu}-unknown-linux-musl.tar.gz"),
    }
}

pub fn this_build() -> Vec<u8> {
    std::fs::read(env!("CARGO_BIN_EXE_rein")).unwrap()
}

/// The archive of a release for this system.
pub fn pack(name: &str, program: &[u8]) -> Vec<u8> {
    if cfg!(windows) {
        zip(&[("LICENSE", b"MIT"), (name, program)])
    } else {
        tar_gz(&[("LICENSE", b"MIT"), (name, program)])
    }
}

pub fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
    let folder = tempfile::tempdir().unwrap();
    for (name, bytes) in files {
        std::fs::write(folder.path().join(name), bytes).unwrap();
    }
    let mut command = Command::new("tar");
    command.arg("-C").arg(folder.path()).args(["-czf", "-"]);
    command.args(files.iter().map(|(name, _)| name));
    let out = command.output().unwrap();
    assert!(out.status.success(), "tar failed");
    out.stdout
}

/// Without compression, so that no tool is needed to make one.
pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut archive, mut index) = (vec![], vec![]);
    for (name, bytes) in files {
        let offset = u32::try_from(archive.len()).unwrap();
        let size = u32::try_from(bytes.len()).unwrap().to_le_bytes();
        let mut about = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        about.extend(crc32(bytes).to_le_bytes());
        about.extend([size, size].concat());
        about.extend(u16::try_from(name.len()).unwrap().to_le_bytes());
        about.extend([0, 0]);
        archive.extend([b"PK\x03\x04".as_slice(), &about, name.as_bytes(), bytes].concat());
        index.extend([b"PK\x01\x02\x14\x00".as_slice(), &about, &[0; 10]].concat());
        index.extend([&offset.to_le_bytes(), name.as_bytes()].concat());
    }
    let count = u16::try_from(files.len()).unwrap().to_le_bytes();
    let start = u32::try_from(archive.len()).unwrap().to_le_bytes();
    let size = u32::try_from(index.len()).unwrap().to_le_bytes();
    archive.extend(index);
    archive.extend([b"PK\x05\x06\0\0\0\0".as_slice(), &count, &count].concat());
    archive.extend([&size, &start, [0, 0].as_slice()].concat());
    archive
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
        })
    })
}
