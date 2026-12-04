//! Macro's own code on the content domain: the runtime stub every page gets,
//! the stylesheet a page may link, and the frame document that holds each
//! page.

use crate::domain::models::RuntimeVersion;

#[cfg(test)]
mod test;

/// Where the frame document's script is served on the frame origin.
pub const FRAME_SCRIPT_PATH: &str = "/__macro/frame/1.js";

/// The frame document. Its script reads the page URL from the fragment.
pub const FRAME_HTML: &str = include_str!("assets/frame.html");

/// The frame document's script.
pub const FRAME_SCRIPT: &str = include_str!("assets/frame-1.js");

/// Macro's stylesheet for pages, by file name under
/// [`STYLES_PATH_PREFIX`](crate::domain::origins::STYLES_PATH_PREFIX). Each
/// file is a contract with the pages that link it: it only gains classes and
/// tokens, and a breaking change is a new file.
pub fn stylesheet(name: &str) -> Option<&'static str> {
    match name {
        "1.css" => Some(include_str!("assets/styles-1.css")),
        _ => None,
    }
}

/// The stylesheet's fonts, by file name under
/// [`FONTS_PATH_PREFIX`](crate::domain::origins::FONTS_PATH_PREFIX): Inter's
/// Latin subset (`@fontsource-variable/inter` 5.3.0, SIL Open Font License
/// 1.1), the font the app names in `--font-sans`.
pub fn font(name: &str) -> Option<&'static [u8]> {
    match name {
        "inter-latin-1.woff2" => Some(include_bytes!("assets/inter-latin-1.woff2")),
        _ => None,
    }
}

/// The runtime stub for `runtime`, as the page loads it.
pub fn runtime_script(runtime: RuntimeVersion) -> &'static str {
    match runtime {
        RuntimeVersion::V1 => include_str!("assets/runtime-1.js"),
        // Built from `packages/code-mode-sdk/src/artifact-runtime.ts` with
        // the SDK, as code mode's bundle is.
        RuntimeVersion::V2 => code_mode_assets::ARTIFACT_RUNTIME,
    }
}
