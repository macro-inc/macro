//! What a version may hold: paths, sizes, types and scenes.

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::error::ArtifactError;
use crate::domain::models::{DatabaseDeclaration, Declares, FileSource, PageInput, Scene};

/// The page every version must have; a host opens it when no scene is named.
pub const INDEX: &str = "index.html";

/// Paths under this prefix belong to the serving edge (the runtime stub),
/// never to an artifact's files.
pub const RESERVED_PREFIX: &str = "__macro/";

/// At most this many files in a version.
pub const MAX_FILES: usize = 255;

/// At most this many bytes in one file.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// At most this many bytes across a version's files.
pub const MAX_VERSION_BYTES: u64 = 64 * 1024 * 1024;

const MAX_PATH_CHARS: usize = 512;
const MAX_SCENES: usize = 64;
const MAX_SCENE_TITLE_CHARS: usize = 200;
const MAX_MESSAGE_CHARS: usize = 2000;
const MAX_PROPS: usize = 32;

/// The most reads a version may ask its owner to share.
const MAX_SHARED_READS: usize = 20;

/// The most routines a version may ask its owner to let pages run.
const MAX_REFRESHES: usize = 10;

/// The most connected apps a version may call as its viewer.
const MAX_APPS: usize = 10;

/// The shortest gap between runs a page may ask for, in seconds.
pub const MIN_REFRESH_GAP_SECONDS: u32 = 60;

/// The longest gap between runs a version may declare, in seconds.
pub const MAX_REFRESH_GAP_SECONDS: u32 = 86_400;

/// The content type a file is served with, from its extension. A file whose
/// extension is not here cannot be published: a page has no reason to ship
/// anything a browser would not render or run.
pub fn content_type_for(path: &str) -> Option<&'static str> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    let content_type = match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => return None,
    };
    Some(content_type)
}

/// Whether a file at `path` is a page the serving edge injects the runtime
/// into.
pub fn is_html(path: &str) -> bool {
    content_type_for(path).is_some_and(|content_type| content_type.starts_with("text/html"))
}

/// A relative, `/`-separated path whose segments use only letters, digits,
/// `.`, `_`, `-` and `~`, so it never needs escaping in a URL and resolves the
/// same in the browser as in the manifest.
pub fn validate_path(path: &str) -> Result<(), ArtifactError> {
    let invalid = |reason: &str| ArtifactError::InvalidPage(format!("file path {path:?} {reason}"));

    if path.is_empty() || path.chars().count() > MAX_PATH_CHARS {
        return Err(invalid("must have 1 to 512 characters"));
    }
    if path.starts_with(RESERVED_PREFIX) {
        return Err(invalid("is reserved for Macro's runtime"));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(invalid(
                "must be relative, without empty, `.` or `..` segments",
            ));
        }
        let allowed = segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '~'));
        if !allowed {
            return Err(invalid(
                "may use only letters, digits, `.`, `_`, `-`, `~` and `/`",
            ));
        }
    }
    if content_type_for(path).is_none() {
        return Err(invalid("has a file type a page cannot use"));
    }
    Ok(())
}

/// Whether `sha256` is a lowercase hex SHA-256.
pub fn is_sha256(sha256: &str) -> bool {
    sha256.len() == 64
        && sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn validate_scenes(scenes: &[Scene], files: &BTreeSet<&str>) -> Result<(), ArtifactError> {
    if scenes.len() > MAX_SCENES {
        return Err(ArtifactError::InvalidPage(format!(
            "a version has at most {MAX_SCENES} scenes"
        )));
    }

    let mut ids = BTreeSet::new();
    for scene in scenes {
        let id_ok = (1..=64).contains(&scene.id.len())
            && scene.id.bytes().enumerate().all(|(index, byte)| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || (byte == b'-' && index > 0)
            });
        if !id_ok {
            return Err(ArtifactError::InvalidPage(format!(
                "scene id {:?} must be 1 to 64 lowercase letters, digits or `-`, not starting with `-`",
                scene.id
            )));
        }
        if !ids.insert(scene.id.as_str()) {
            return Err(ArtifactError::InvalidPage(format!(
                "scene id {:?} is used twice",
                scene.id
            )));
        }

        let title_chars = scene.title.trim().chars().count();
        if title_chars == 0 || title_chars > MAX_SCENE_TITLE_CHARS {
            return Err(ArtifactError::InvalidPage(format!(
                "scene {:?} needs a title of 1 to {MAX_SCENE_TITLE_CHARS} characters",
                scene.id
            )));
        }
        if !files.contains(scene.path.as_str()) || !is_html(&scene.path) {
            return Err(ArtifactError::InvalidPage(format!(
                "scene {:?} must open an HTML file of the version",
                scene.id
            )));
        }
    }
    Ok(())
}

/// Whether `name` can name a shared read: the key a page asks for, also in
/// the read's URL.
pub fn is_shared_read_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        })
}

/// Declarations Macro does not act on yet are refused rather than stored, so
/// nothing records an artifact's model calls before the code that enforces
/// their rules exists. Each later phase lifts its own line here together with
/// that code. A declared database is resolved when the version is saved
/// (`service::database`): only one its owner owns, fixed once made. A shared
/// read is accepted: declaring one shares nothing until the owner approves it
/// (`domain/shared_reads.rs`), and so is a routine a page may run: it runs
/// nothing until the owner approves it (`domain/refresh.rs`).
fn validate_declares(declares: &Declares) -> Result<(), ArtifactError> {
    if declares.props.len() > MAX_PROPS {
        return Err(ArtifactError::InvalidPage(format!(
            "a version declares at most {MAX_PROPS} properties"
        )));
    }
    for name in declares.props.keys() {
        let name_ok = (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        if !name_ok {
            return Err(ArtifactError::InvalidPage(format!(
                "property name {name:?} must be 1 to 64 letters, digits or `_`"
            )));
        }
    }
    if declares.database == Some(DatabaseDeclaration::Own(false)) {
        return Err(ArtifactError::InvalidPage(
            "`database: false` declares nothing; leave it out".to_owned(),
        ));
    }
    if declares.shared.len() > MAX_SHARED_READS {
        return Err(ArtifactError::InvalidPage(format!(
            "a version declares at most {MAX_SHARED_READS} shared reads"
        )));
    }
    for name in declares.shared.keys() {
        if !is_shared_read_name(name) {
            return Err(ArtifactError::InvalidPage(format!(
                "shared read name {name:?} must be 1 to 64 lowercase letters, digits, `_` or `-`"
            )));
        }
    }
    if declares.refresh.len() > MAX_REFRESHES {
        return Err(ArtifactError::InvalidPage(format!(
            "a version declares at most {MAX_REFRESHES} routines to refresh"
        )));
    }
    for (name, refresh) in &declares.refresh {
        if !is_shared_read_name(name) {
            return Err(ArtifactError::InvalidPage(format!(
                "refresh name {name:?} must be 1 to 64 lowercase letters, digits, `_` or `-`"
            )));
        }
        // An artifact's approvals share one name space.
        if declares.shared.contains_key(name) {
            return Err(ArtifactError::InvalidPage(format!(
                "{name:?} names both a shared read and a refresh; give them different names"
            )));
        }
        if !(MIN_REFRESH_GAP_SECONDS..=MAX_REFRESH_GAP_SECONDS).contains(&refresh.gap_seconds) {
            return Err(ArtifactError::InvalidPage(format!(
                "refresh {name:?} needs a gap of {MIN_REFRESH_GAP_SECONDS} to {MAX_REFRESH_GAP_SECONDS} seconds"
            )));
        }
    }
    validate_apps(&declares.apps)?;
    if declares.model_calls {
        return Err(ArtifactError::NotYetSupported("model calls"));
    }
    Ok(())
}

/// Check connected apps a version calls, or a person allows a page: at most
/// [`MAX_APPS`], each shaped like a catalog slug (`stripe`, `google_sheets`).
pub fn validate_apps(apps: &BTreeSet<String>) -> Result<(), ArtifactError> {
    if apps.len() > MAX_APPS {
        return Err(ArtifactError::InvalidPage(format!(
            "a page calls at most {MAX_APPS} connected apps"
        )));
    }
    for app in apps {
        let slug_ok = (1..=64).contains(&app.len())
            && app
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !slug_ok {
            return Err(ArtifactError::InvalidPage(format!(
                "app {app:?} must be a connected app's slug: 1 to 64 lowercase letters, digits or `_`"
            )));
        }
    }
    Ok(())
}

/// Check a save's shape before anything is stored: paths, `index.html`, the
/// file count, sizes of new content, scenes, the message and declarations.
/// Sizes of reused files are checked once they are looked up.
pub fn validate_page(page: &PageInput) -> Result<(), ArtifactError> {
    if page.files.is_empty() || page.files.len() > MAX_FILES {
        return Err(ArtifactError::InvalidPage(format!(
            "a version has 1 to {MAX_FILES} files"
        )));
    }
    if !page.files.contains_key(INDEX) {
        return Err(ArtifactError::InvalidPage(format!(
            "a version needs an {INDEX}"
        )));
    }

    let mut new_bytes: u64 = 0;
    for (path, source) in &page.files {
        validate_path(path)?;
        match source {
            FileSource::Bytes(bytes) => {
                let size = bytes.len() as u64;
                if size > MAX_FILE_BYTES {
                    return Err(ArtifactError::InvalidPage(format!(
                        "{path} is larger than {MAX_FILE_BYTES} bytes"
                    )));
                }
                new_bytes += size;
            }
            FileSource::Stored { sha256 } => {
                if !is_sha256(sha256) {
                    return Err(ArtifactError::InvalidPage(format!(
                        "{path} names {sha256:?}, which is not a lowercase hex SHA-256"
                    )));
                }
            }
        }
    }
    if new_bytes > MAX_VERSION_BYTES {
        return Err(ArtifactError::InvalidPage(format!(
            "a version holds at most {MAX_VERSION_BYTES} bytes"
        )));
    }

    let paths: BTreeSet<&str> = page.files.keys().map(String::as_str).collect();
    validate_scenes(&page.scenes, &paths)?;

    if page
        .message
        .as_ref()
        .is_some_and(|message| message.chars().count() > MAX_MESSAGE_CHARS)
    {
        return Err(ArtifactError::InvalidPage(format!(
            "a version message has at most {MAX_MESSAGE_CHARS} characters"
        )));
    }

    validate_declares(&page.declares)
}

/// The total size of a version's stored files, refused above the version
/// limit.
pub fn check_total_size(
    files: &BTreeMap<String, crate::domain::models::StoredFile>,
) -> Result<(), ArtifactError> {
    let total: u64 = files.values().map(|file| file.size).sum();
    if total > MAX_VERSION_BYTES {
        return Err(ArtifactError::InvalidPage(format!(
            "a version holds at most {MAX_VERSION_BYTES} bytes"
        )));
    }
    Ok(())
}
