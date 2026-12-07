//! kache (the local Rust compiler cache) hits and misses during a command.
//!
//! `kache stats` is far too slow to run around every command, but kache
//! appends one JSON line per compile to `events.jsonl` in its store. mj notes
//! the file's length at start and reads only what was appended
//! ([`parsers::kache_counts`] counts it).

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::core::measurement::CompileCache;
use crate::core::parsers;
use crate::core::report::CacheCounts;

const EVENTS_FILE: &str = "events.jsonl";

pub struct Snapshot {
    events: PathBuf,
    offset: u64,
}

impl Snapshot {
    /// Only when this shell builds through kache (`RUSTC_WRAPPER`).
    pub fn take(env: &impl Fn(&str) -> Option<String>) -> Option<Snapshot> {
        let wrapper = env("RUSTC_WRAPPER")?;
        if !wrapper.contains("kache") {
            return None;
        }

        let events = store_directory(env)?.join(EVENTS_FILE);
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

        let mut counts = parsers::kache_counts(&appended, worktree);
        counts.partial = rotated;
        Some(counts)
    }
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

/// kache's event log, when this shell builds through kache.
pub struct KacheEvents<Env> {
    env: Env,
}

impl<Env: Fn(&str) -> Option<String>> KacheEvents<Env> {
    pub fn new(env: Env) -> KacheEvents<Env> {
        KacheEvents { env }
    }
}

impl<Env: Fn(&str) -> Option<String>> CompileCache for KacheEvents<Env> {
    type Mark = Snapshot;

    fn mark(&self) -> Option<Snapshot> {
        Snapshot::take(&self.env)
    }

    fn counts_since(&self, mark: &Snapshot, worktree: &Path) -> Option<CacheCounts> {
        mark.counts_since(worktree)
    }
}
