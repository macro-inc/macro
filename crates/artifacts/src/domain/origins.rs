//! The content domain: one origin per artifact for its page, and one origin
//! for Macro's frame document that holds every page.
//!
//! With content host `artifacts.example.com`:
//!
//! - `https://<document id>.artifacts.example.com/t/<token>/<path>` serves an
//!   artifact's files. One origin per artifact keeps storage, service workers
//!   and cookies apart between artifacts and stable across versions.
//! - `https://frame.artifacts.example.com/<document id>` serves the frame
//!   document: Macro's code, which the app embeds and which embeds the page.
//!   It is a different origin from every page, so a page cannot script it.

#[cfg(test)]
mod test;

use crate::domain::models::VersionNumber;

/// The label of the frame document's host under the content host. Document
/// ids are UUIDs, so no artifact can have it.
pub const FRAME_LABEL: &str = "frame";

/// Paths on an artifact's origin that serve the runtime stub, outside any
/// token.
pub const RUNTIME_PATH_PREFIX: &str = "/__macro/runtime/";

/// Paths on an artifact's origin that serve Macro's stylesheet for pages,
/// outside any token. A page links `/__macro/styles/1.css` to opt in.
pub const STYLES_PATH_PREFIX: &str = "/__macro/styles/";

/// Paths on an artifact's origin that serve Macro's components script,
/// outside any token. A page loads `/__macro/components/1.js` to opt in.
pub const COMPONENTS_PATH_PREFIX: &str = "/__macro/components/";

/// Paths on an artifact's origin that serve the stylesheet's fonts.
pub const FONTS_PATH_PREFIX: &str = "/__macro/fonts/";

/// What a request's host names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentHost {
    /// The frame document's origin.
    Frame,
    /// An artifact's origin.
    Artifact(String),
}

/// The content domain and the origins of the Macro app that may frame it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentOrigins {
    scheme: String,
    /// The content host, lowercase, with its port when it has one.
    host: String,
    app_origins: Vec<String>,
}

impl ContentOrigins {
    /// The content domain at `scheme://host[:port]`, framed only by
    /// `app_origins`.
    pub fn new(scheme: &str, host_with_port: &str, app_origins: Vec<String>) -> Self {
        Self {
            scheme: scheme.to_ascii_lowercase(),
            host: host_with_port.to_ascii_lowercase(),
            app_origins,
        }
    }

    /// The origin that serves `document_id`'s files.
    pub fn artifact_origin(&self, document_id: &str) -> String {
        format!("{}://{}.{}", self.scheme, document_id, self.host)
    }

    /// The frame document's origin.
    pub fn frame_origin(&self) -> String {
        format!("{}://{FRAME_LABEL}.{}", self.scheme, self.host)
    }

    /// The Macro app origins allowed to embed the frame document.
    pub fn app_origins(&self) -> &[String] {
        &self.app_origins
    }

    /// The page URL for one version's `path`, carrying `token`.
    pub fn page_url(&self, document_id: &str, token: &str, path: &str) -> String {
        format!("{}/t/{token}/{path}", self.artifact_origin(document_id))
    }

    /// The frame document for `document_id`, with the page it should load in
    /// its fragment, which never reaches a server or a log.
    pub fn frame_url(&self, document_id: &str, version: VersionNumber, page_url: &str) -> String {
        format!(
            "{}/{document_id}?v={version}#{}",
            self.frame_origin(),
            encode_fragment(page_url)
        )
    }

    /// What `host` (a request's `Host`, possibly with a port or a trailing
    /// dot) names, or `None` when it is not under the content host.
    pub fn classify(&self, host: &str) -> Option<ContentHost> {
        let host = host.to_ascii_lowercase();
        let (name, _) = split_port(&host);
        let (content_name, _) = split_port(&self.host);
        let name = name.strip_suffix('.').unwrap_or(name);
        let label = name.strip_suffix(content_name)?.strip_suffix('.')?;
        if label == FRAME_LABEL {
            return Some(ContentHost::Frame);
        }
        uuid::Uuid::parse_str(label)
            .ok()
            .filter(|id| id.hyphenated().to_string() == label)
            .map(|_| ContentHost::Artifact(label.to_owned()))
    }

    /// Whether `host` is the content host or under it, on any port: such a
    /// request must reach only the content router.
    pub fn owns(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        let (name, _) = split_port(&host);
        let (content_name, _) = split_port(&self.host);
        let name = name.strip_suffix('.').unwrap_or(name);
        name == content_name || name.ends_with(&format!(".{content_name}"))
    }
}

fn split_port(host: &str) -> (&str, Option<&str>) {
    match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => (name, Some(port)),
        _ => (host, None),
    }
}

/// Escape a URL for a fragment so the frame reads it back exactly.
fn encode_fragment(url: &str) -> String {
    let mut encoded = String::with_capacity(url.len());
    for byte in url.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/' | b':') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}
