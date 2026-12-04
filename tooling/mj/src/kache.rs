//! kache (the local Rust compiler cache) hits and misses during a command.
//!
//! `kache stats` is far too slow to run around every command, but kache
//! appends one JSON line per compile to `events.jsonl` in its store. mj notes
//! the file's length at start and reads only what was appended, counting the
//! compiles whose workspace root is inside this worktree (other worktrees
//! build at the same time on a shared machine).

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::parsers;

const EVENTS_FILE: &str = "events.jsonl";

pub struct Snapshot {
    events: PathBuf,
    offset: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheCounts {
    pub hits: u64,
    pub misses: u64,
    /// Compiles kache did not cache (build scripts, refused, duplicates).
    pub uncached: u64,
    pub errors: u64,
    /// kache rotated its event log during the command, so counts are partial.
    pub partial: bool,
}

#[derive(Deserialize)]
struct Event {
    root: Option<String>,
    result: Option<String>,
}

impl Snapshot {
    /// Only when this shell builds through kache (`RUSTC_WRAPPER`).
    pub fn take(env: impl Fn(&str) -> Option<String>) -> Option<Snapshot> {
        let wrapper = env("RUSTC_WRAPPER")?;
        if !wrapper.contains("kache") {
            return None;
        }

        let events = store_directory(&env)?.join(EVENTS_FILE);
        let offset = std::fs::metadata(&events).ok()?.len();
        Some(Snapshot { events, offset })
    }

    pub fn counts_since(&self, worktree: &Path) -> Option<CacheCounts> {
        let mut file = std::fs::File::open(&self.events).ok()?;
        let length = file.metadata().ok()?.len();

        let rotated = length < self.offset;
        let start = if rotated { 0 } else { self.offset };
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut appended = String::new();
        file.read_to_string(&mut appended).ok()?;

        let mut counts = count(&appended, worktree);
        counts.partial = rotated;
        Some(counts)
    }
}

pub fn count(lines: &str, worktree: &Path) -> CacheCounts {
    let mut counts = CacheCounts::default();

    for line in lines.lines() {
        let Ok(event) = serde_json::from_str::<Event>(line) else {
            continue;
        };
        let (Some(root), Some(result)) = (event.root, event.result) else {
            continue;
        };
        if !Path::new(&root).starts_with(worktree) {
            continue;
        }

        match result.as_str() {
            "miss" => counts.misses += 1,
            "error" => counts.errors += 1,
            result if result.ends_with("hit") => counts.hits += 1,
            _ => counts.uncached += 1,
        }
    }
    counts
}

/// kache's `local_store` from its config, else its default cache directory.
fn store_directory(env: &impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let home = env("HOME").map(PathBuf::from);
    let config_home = env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".config")))?;

    let configured = std::fs::read_to_string(config_home.join("kache").join("config.toml"))
        .ok()
        .and_then(|config| parsers::kache_local_store(&config).map(PathBuf::from));
    if configured.is_some() {
        return configured;
    }

    let cache_home = env("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".cache")))?;
    Some(cache_home.join("kache"))
}
