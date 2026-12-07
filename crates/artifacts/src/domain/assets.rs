//! Macro's own code on the content domain: the runtime stub every page gets,
//! the stylesheet and components script a page may load, and the frame
//! document that holds each page.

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

/// Macro's components for pages (`<macro-button>`, `<macro-dialog>`, ...),
/// by file name under
/// [`COMPONENTS_PATH_PREFIX`](crate::domain::origins::COMPONENTS_PATH_PREFIX).
/// One classic script that defines every element and carries their styles,
/// built from the web app's own components by
/// `apps/web/scripts/artifact-components/build.ts`, which also writes its
/// gzip: the content domain is served outside the service's compression.
/// Like the stylesheet, each file is a contract with the pages that load it:
/// it only gains elements, attributes and events, and a breaking change is a
/// new file.
pub fn components_script(name: &str) -> Option<ComponentsScript> {
    match name {
        "1.js" => Some(ComponentsScript {
            source: include_str!("assets/components-1.js"),
            gzip: include_bytes!("assets/components-1.js.gz"),
        }),
        _ => None,
    }
}

/// A components script, as written and gzipped.
pub struct ComponentsScript {
    /// The script.
    pub source: &'static str,
    /// The script, gzipped.
    pub gzip: &'static [u8],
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
