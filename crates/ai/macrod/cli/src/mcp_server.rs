//! Local MCP stdio server (`macrod mcp`), owner-only local IPC transport,
//! deterministic caller/session probing, and daemon auto-start / pairing
//! lifecycle handling.

pub(crate) mod ipc;
pub(crate) mod lifecycle;
pub(crate) mod probe;
pub(crate) mod stdio;

#[cfg(test)]
mod test;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use macrod_core::domain::{DomainError, SocketPath};

use crate::profiles::ProfileName;

/// Default profile identifier used for `~/.macrod/macrod.toml` (`default.sock`).
pub(crate) const DEFAULT_PROFILE_NAME: &str = "default";

/// Options passed to `macrod mcp`.
pub(crate) struct McpOptions {
    /// Optional explicit profile name (`--profile <name>`).
    pub profile: Option<ProfileName>,
}

/// Entry point for `macrod mcp [--profile <name>]`.
pub(crate) async fn run(options: McpOptions) -> rootcause::Result<()> {
    let profile = options.profile.map(|name| name.as_str().to_owned());
    let session_state = Arc::new(lifecycle::McpSessionState::new());
    let mut stdin = tokio::io::BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    stdio::serve_stdio(
        &mut stdin,
        &mut stdout,
        crate::update::VERSION,
        move |call| {
            let cli_profile = profile.clone();
            let session_state = Arc::clone(&session_state);
            async move {
                lifecycle::execute_tool_call(call, cli_profile.as_deref(), &session_state).await
            }
        },
    )
    .await
    .map_err(Into::into)
}

/// Derive the daemon's `(profile_name, SocketPath)` from the config file path
/// it is serving.
///
/// Returns `None` for relative paths (e.g. legacy unit-test fixtures passing
/// `Path::new("macrod.toml")`) so unrelated test invocations never collide on
/// the same socket.
pub(crate) fn ipc_endpoint_for_config(config_path: &Path) -> Option<(String, SocketPath)> {
    if !config_path.is_absolute() {
        return None;
    }
    let parent = config_path.parent()?;
    let file_name = config_path.file_name()?.to_str()?;

    let (macrod_dir, profile_label, socket_segment) =
        if parent.file_name().and_then(|name| name.to_str()) == Some("profiles")
            && let Some(root) = parent.parent()
            && let Some(stem) = config_path.file_stem().and_then(|stem| stem.to_str())
            && stem.parse::<ProfileName>().is_ok()
        {
            (
                root,
                stem.to_owned(),
                socket_segment_for_named_profile(stem),
            )
        } else if file_name == "macrod.toml" {
            (
                parent,
                DEFAULT_PROFILE_NAME.to_owned(),
                DEFAULT_PROFILE_NAME.to_owned(),
            )
        } else {
            let stem = config_path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("custom");
            let seg = sanitize_profile_segment(stem);
            (parent, seg.clone(), seg)
        };

    let socket = ipc_endpoint_for_socket_segment(macrod_dir, &socket_segment).ok()?;
    Some((profile_label, socket))
}

/// Disambiguate a named profile literally called `"default"` (`profiles/default.toml`)
/// from the root default config (`macrod.toml`) so their IPC sockets never collide.
pub(crate) fn socket_segment_for_named_profile(profile_name: &str) -> String {
    if profile_name == DEFAULT_PROFILE_NAME {
        "profile-default".to_owned()
    } else {
        profile_name.to_owned()
    }
}

/// Compute the deterministic owner-only IPC endpoint for `(macrod_dir, socket_segment)`:
/// - Unix: `<macrod_dir>/run/<socket_segment>.sock`
/// - Windows: `\\.\pipe\macrod-mcp-<sid_and_dir_hash>-<socket_segment>`
pub(crate) fn ipc_endpoint_for_socket_segment(
    macrod_dir: &Path,
    socket_segment: &str,
) -> Result<SocketPath, DomainError> {
    #[cfg(unix)]
    {
        SocketPath::for_profile(macrod_dir, socket_segment)
    }
    #[cfg(windows)]
    {
        ipc::windows_pipe_endpoint(macrod_dir, socket_segment)
    }
}

/// Resolve the `<macrod_dir>/macrod.log` path used when auto-starting a
/// detached `macrod service --ignore-stdin-eof` daemon.
pub(crate) fn auto_start_log_path(
    macrod_dir: &Path,
    profile_name: &str,
    is_named: bool,
) -> PathBuf {
    if !is_named && profile_name == DEFAULT_PROFILE_NAME {
        macrod_dir.join("macrod.log")
    } else {
        macrod_dir.join(format!("macrod-{profile_name}.log"))
    }
}

fn sanitize_profile_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "custom".to_owned()
    } else {
        trimmed.to_owned()
    }
}
