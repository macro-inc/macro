//! Embeds every `definitions/*.yaml` (and `connect_apps.yaml`) in the crate,
//! so the service never reads a definition from disk at runtime.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let dir = manifest.join("definitions");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("connect_apps.yaml").display()
    );
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("definitions/ is readable")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
        .collect();
    files.sort();
    let mut out = String::from("&[\n");
    for path in files {
        println!("cargo:rerun-if-changed={}", path.display());
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("a UTF-8 file name");
        writeln!(out, "    ({stem:?}, include_str!({:?})),", path.display())
            .expect("writing to a String");
    }
    out.push(']');
    let target = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo"));
    std::fs::write(target.join("definitions.rs"), out).expect("OUT_DIR is writable");
}
