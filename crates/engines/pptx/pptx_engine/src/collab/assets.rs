//! Binary parts offloaded to `opcAssets` (format 3).
//!
//! Media, fonts and embeddings never sit in the shared maps: `opcAssets`
//! holds each one's `AssetDescriptor` JSON, and peers fetch the bytes from
//! private document storage. Which parts count as binary matches
//! `office_assets_core::is_binary_part`, so a server that stores a file's
//! binaries before importing it has stored exactly the ones the import
//! offloads.
//!
//! An engine reports a binary part it created or changed as a pending
//! asset ([`PENDING_ASSET_PREFIX`] and the bytes in base64); the writer
//! stores the bytes and writes the descriptor in its place. With the `loro`
//! feature, [`offload`] does that through an `opc_core::AssetStore`, and
//! [`resolve`] reads stored bytes back for a descriptor.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// Starts a pending asset value: base64 bytes not yet stored.
pub const PENDING_ASSET_PREFIX: &str = "b64:";

/// Anchored lowercase OPC directories whose parts are always binary
/// (`office_assets_core::is_binary_part`).
const BINARY_DIR_PREFIXES: &[&str] = &[
    "/ppt/media/",
    "/ppt/fonts/",
    "/ppt/embeddings/",
    "/word/media/",
    "/word/fonts/",
    "/word/embeddings/",
    "/word/activex/",
    "/xl/media/",
    "/xl/fonts/",
    "/xl/embeddings/",
    "/xl/printersettings/",
];

/// `part` as a part name, with its leading `/`.
pub fn part_name(part: &str) -> String {
    if part.starts_with('/') {
        part.to_owned()
    } else {
        format!("/{part}")
    }
}

/// The extension of a part name's last segment, without the dot.
pub(super) fn extension(name: &str) -> Option<&str> {
    let file = name.rsplit('/').next()?;
    let (_, ext) = file.rsplit_once('.')?;
    (!ext.is_empty()).then_some(ext)
}

/// Whether part `name` (with content type `content_type`) is offloaded to
/// `opcAssets` rather than kept as text in `pptxParts`: media, fonts and
/// embeddings directories, `.bin` parts, image/audio/video/font/OLE/VBA
/// content types, anything not XML, and anything not UTF-8. UTF-8
/// relationships parts and `[Content_Types].xml` never are.
pub fn is_binary_part(name: &str, content_type: &str, bytes: &[u8]) -> bool {
    let name = part_name(name);
    let lower = name.to_ascii_lowercase();
    if lower == "/[content_types].xml" {
        return false;
    }

    let utf8 = std::str::from_utf8(bytes).is_ok();
    if super::decompose::is_rels_part(&lower) && utf8 {
        return false;
    }

    if BINARY_DIR_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
    {
        return true;
    }

    let ext = extension(&lower);
    if ext == Some("bin") {
        return true;
    }

    let media = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if media.starts_with("image/")
        || media.starts_with("audio/")
        || media.starts_with("video/")
        || media.contains("font")
        || media.contains("vbaproject")
        || media.contains("printersettings")
        || media.contains("oleobject")
    {
        return true;
    }

    let looks_like_xml = matches!(ext, Some("xml" | "vml"))
        || media.ends_with("+xml")
        || media == "application/xml"
        || media == "text/xml";
    !looks_like_xml || !utf8
}

/// Whether an `opcAssets` value is a pending asset rather than a descriptor.
pub fn is_pending(value: &str) -> bool {
    value.starts_with(PENDING_ASSET_PREFIX)
}

/// The pending value carrying `bytes`.
pub fn encode_pending(bytes: &[u8]) -> String {
    format!("{PENDING_ASSET_PREFIX}{}", STANDARD.encode(bytes))
}

/// The bytes a pending value carries, or `None` for a descriptor (or
/// undecodable base64).
pub fn decode_pending(value: &str) -> Option<Vec<u8>> {
    STANDARD
        .decode(value.strip_prefix(PENDING_ASSET_PREFIX)?)
        .ok()
}

#[cfg(feature = "loro")]
mod store;
#[cfg(feature = "loro")]
pub use store::{
    PendingAsset, export_package, import_package, migration_changes, offload, pending_assets,
    resolve,
};

#[cfg(test)]
mod test;
