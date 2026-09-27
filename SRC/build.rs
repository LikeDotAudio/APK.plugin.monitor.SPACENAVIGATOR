// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! THE PROBE SIGNS ITS OWN SOURCE (PLAN-856.01), at compile time.
//!
//! The copy on the bus is the one baked into the plugin image, not the one in
//! your checkout, and until the status carried a digest nothing on the wire
//! could say which it was. The Python probe hashed its own file at import; a
//! compiled binary has no file of its own to read, so the same digest is taken
//! here, over every file of this crate, and compiled in as `APK_SOURCE_SHA`.
//! Identical in a checkout build and in an image built from that checkout;
//! different the instant the two diverge.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn main() {
    let root =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for top in ["Cargo.toml", "build.rs", "config.ini", "src"] {
        collect(&root.join(top), &mut files);
        println!("cargo:rerun-if-changed={top}");
    }
    // Sorted by path, so the digest is a property of the tree and not of the
    // order a filesystem happens to list it in.
    files.sort();
    let mut hasher = Sha256::new();
    for path in &files {
        let relative = path.strip_prefix(&root).unwrap_or(path);
        hasher.update(relative.to_string_lossy().as_bytes());
        hasher.update([0]);
        hasher.update(std::fs::read(path).unwrap_or_default());
        hasher.update([0]);
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!("cargo:rustc-env=APK_SOURCE_SHA={}", &digest[..12]);
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        out.push(path.to_path_buf());
    } else if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            collect(&entry.path(), out);
        }
    }
}
