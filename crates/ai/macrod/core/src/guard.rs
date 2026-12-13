//! Pure checks on what Macro asks this runtime to do, applied before a frame
//! reaches an agent. Macro never legitimately sends a command line to run as
//! an MCP server or a working directory outside the folders this daemon
//! serves, so the daemon refuses both whatever the service says.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf, Prefix};

use serde_json::{Map, Value};

#[cfg(test)]
mod test;

/// ACP methods whose params name the session's working directory and MCP
/// servers.
pub const SESSION_START_METHODS: &[&str] = &["session/new", "session/load", "session/resume"];

/// MCP transports Macro sends: HTTP endpoints of its egress proxy.
const NETWORK_MCP_TRANSPORTS: &[&str] = &["http", "sse"];

/// Remove every `mcpServers` entry that is not a network endpoint from a
/// session start's params, returning the removed entries' names.
///
/// An ACP stdio entry (no `type`) is a command line the agent runs at launch,
/// before any permission dialog. Macro only sends HTTP servers through its
/// egress proxy, so anything else is dropped rather than run.
pub fn drop_command_mcp_servers(params: &mut Map<String, Value>) -> Vec<String> {
    let Some(Value::Array(servers)) = params.get_mut("mcpServers") else {
        return Vec::new();
    };
    let mut dropped = Vec::new();
    servers.retain(|server| {
        let transport = server.get("type").and_then(Value::as_str);
        if transport.is_some_and(|transport| NETWORK_MCP_TRANSPORTS.contains(&transport)) {
            return true;
        }
        let name = server
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("(unnamed)");
        dropped.push(name.to_owned());
        false
    });
    dropped
}

/// Whether `path` is one of `roots` or inside one, judged lexically.
///
/// Both sides should already be canonical where they exist. A path with a
/// `..` component, or a relative one, is never inside anything. Drive letters
/// and Windows verbatim prefixes (`\\?\C:\`) compare equal to their plain
/// form, and names compare ignoring ASCII case on Windows and macOS, whose
/// default filesystems do.
#[must_use]
pub fn is_within_any(path: &Path, roots: &[PathBuf]) -> bool {
    let Some(path) = comparable(path) else {
        return false;
    };
    roots.iter().any(|root| {
        comparable(root).is_some_and(|root| !root.is_empty() && path.starts_with(&root))
    })
}

/// Path components in a form two spellings of one directory share, or
/// `None` when the path is relative or climbs with `..`.
fn comparable(path: &Path) -> Option<Vec<OsString>> {
    if !path.is_absolute() {
        return None;
    }
    let mut parts = Vec::new();
    for component in path.components() {
        let part = match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    OsString::from(format!("{}:", char::from(letter.to_ascii_uppercase())))
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    let mut unc = OsString::from(r"\\");
                    unc.push(server);
                    unc.push(r"\");
                    unc.push(share);
                    unc
                }
                Prefix::Verbatim(_) | Prefix::DeviceNS(_) => prefix.as_os_str().to_owned(),
            },
            Component::RootDir => OsString::from("/"),
            Component::CurDir => continue,
            Component::ParentDir => return None,
            Component::Normal(name) => name.to_owned(),
        };
        parts.push(fold_case(part));
    }
    Some(parts)
}

/// Fold ASCII case where the platform's default filesystem ignores it.
fn fold_case(part: OsString) -> OsString {
    if cfg!(any(windows, target_os = "macos")) {
        part.to_ascii_lowercase()
    } else {
        part
    }
}
