//! mj's settings, read once from the process environment at start.

use std::path::{Path, PathBuf};

/// The devbox's OpenTelemetry collector (the `lgtm` compose service), over
/// the tailnet.
pub const COLLECTOR_URL: &str = "http://wolf-macro-google:4318";
/// Points mj at another collector, e.g. `http://localhost:4318`.
pub const COLLECTOR_URL_OVERRIDE_ENV: &str = "OVERRIDE_MJ_COLLECTOR_URL";

pub struct Settings {
    pub collector_url: String,
    /// Where the export backoff and dropped-export count persist.
    pub state_directory: PathBuf,
}

impl Settings {
    pub fn from_env(env: impl Fn(&str) -> Option<String>) -> Settings {
        let collector_url = env(COLLECTOR_URL_OVERRIDE_ENV)
            .filter(|url| !url.is_empty())
            .unwrap_or_else(|| COLLECTOR_URL.to_string());

        Settings {
            collector_url: collector_url.trim_end_matches('/').to_string(),
            state_directory: state_directory(&env),
        }
    }
}

/// `$XDG_STATE_HOME/mj`, else `~/.local/state/mj`, else the temp directory.
fn state_directory(env: &impl Fn(&str) -> Option<String>) -> PathBuf {
    let state_home = env("XDG_STATE_HOME")
        .filter(|directory| !directory.is_empty())
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|home| Path::new(&home).join(".local").join("state")))
        .unwrap_or_else(std::env::temp_dir);
    state_home.join("mj")
}

/// The process environment, as UTF-8 values.
pub fn env(name: &str) -> Option<String> {
    std::env::var_os(name).and_then(|value| value.into_string().ok())
}
