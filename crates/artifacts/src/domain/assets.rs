//! Macro's own code on the content domain: the runtime stub every page gets
//! and the frame document that holds each page.

use crate::domain::models::RuntimeVersion;

/// Where the frame document's script is served on the frame origin.
pub const FRAME_SCRIPT_PATH: &str = "/__macro/frame/1.js";

/// The frame document. Its script reads the page URL from the fragment.
pub const FRAME_HTML: &str = include_str!("assets/frame.html");

/// The frame document's script.
pub const FRAME_SCRIPT: &str = include_str!("assets/frame-1.js");

/// The runtime stub for `runtime`, as the page loads it.
pub fn runtime_script(runtime: RuntimeVersion) -> &'static str {
    match runtime {
        RuntimeVersion::V1 => include_str!("assets/runtime-1.js"),
    }
}
