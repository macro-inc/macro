//! Compiles this crate's `query!` macros against its own `.sqlx` cache, always:
//! Connect's database is not the workspace's `DATABASE_URL` (MacroDB).
//! `CONNECT_STORE_SQLX_PREPARE=1` turns that off for `cargo sqlx prepare`
//! (see `AGENTS.md`).
use std::hash::{Hash as _, Hasher as _};
use std::path::Path;

/// What the sqlx macros read without telling rustc: the query cache, the
/// migrations `migrate!` embeds, and the files `query_file!` reads.
const INPUTS: [&str; 3] = [".sqlx", "migrations", "queries"];

fn main() {
    println!("cargo:rerun-if-env-changed=CONNECT_STORE_SQLX_PREPARE");
    let Some(manifest_dir) = std::env::var_os("CARGO_MANIFEST_DIR") else {
        return;
    };
    let manifest_dir = Path::new(&manifest_dir);
    // The digest makes a changed input rebuild the crate: cargo and compiler
    // caches see an env change, which a rerun build script alone may not cause.
    let mut hasher = std::hash::DefaultHasher::new();
    for input in INPUTS {
        println!("cargo:rerun-if-changed={input}");
        let Ok(entries) = std::fs::read_dir(manifest_dir.join(input)) else {
            continue;
        };
        let mut files: Vec<_> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        files.sort();
        for file in &files {
            file.file_name().hash(&mut hasher);
            std::fs::read(file).unwrap_or_default().hash(&mut hasher);
        }
    }
    println!(
        "cargo:rustc-env=CONNECT_STORE_SQLX_DIGEST={:016x}",
        hasher.finish()
    );
    if std::env::var_os("CONNECT_STORE_SQLX_PREPARE").is_some() {
        return;
    }
    println!("cargo:rustc-env=SQLX_OFFLINE=true");
    println!(
        "cargo:rustc-env=SQLX_OFFLINE_DIR={}",
        manifest_dir.join(".sqlx").display()
    );
}
