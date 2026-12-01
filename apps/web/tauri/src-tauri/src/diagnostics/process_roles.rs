//! Classifies the macOS processes a memory sample attributes to the app, and
//! decides how much of the frontend the sample covered. No OS calls, so the
//! tests run on every platform.

use super::{FrontendStatus, ProcessMemory, ProcessRole};

/// The role of a process from its executable path, or `None` when it is not
/// one of the app's web engine helpers.
///
/// WKWebView builds run WebKit's XPC services (`com.apple.WebKit.*`). Chromium
/// (CEF) builds run helper apps the bundler names after the main executable,
/// `<host> Helper (Renderer)` and so on, so `host_name` is that executable's
/// file name. The plain, Plugin and Alerts helpers all host Chromium utility
/// processes (network, storage, audio, notifications).
pub(super) fn role_for_path(path: &str, host_name: &str) -> Option<ProcessRole> {
    let name = path.rsplit('/').next()?;
    if name == "com.apple.WebKit.WebContent" || name.starts_with("com.apple.WebKit.WebContent.") {
        return Some(ProcessRole::WebContent);
    }
    if name == "com.apple.WebKit.GPU" {
        return Some(ProcessRole::Gpu);
    }
    if name == "com.apple.WebKit.Networking" {
        return Some(ProcessRole::Network);
    }

    let helper_kind = name.strip_prefix(host_name)?.strip_prefix(" Helper")?;
    match helper_kind {
        " (Renderer)" => Some(ProcessRole::WebContent),
        " (GPU)" => Some(ProcessRole::Gpu),
        "" | " (Plugin)" | " (Alerts)" => Some(ProcessRole::Utility),
        _ => None,
    }
}

/// The frontend is covered when at least one WebContent (WebKit) or renderer
/// (Chromium) process was measured; a helper that could not be read makes the
/// coverage partial.
pub(super) fn frontend_status(
    processes: &[ProcessMemory],
    helper_read_failed: bool,
) -> FrontendStatus {
    let has_frontend = processes
        .iter()
        .any(|process| process.role == ProcessRole::WebContent);
    match (has_frontend, helper_read_failed) {
        (true, false) => FrontendStatus::Available,
        (true, true) => FrontendStatus::Partial,
        (false, _) => FrontendStatus::Unavailable,
    }
}
