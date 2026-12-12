//! Resource limits and deterministic ASCII-safe upload filename generation for Office assets.

use std::num::NonZeroUsize;

use opc_core::{ContentType, Sha256Hex};

/// Default maximum size for a single Office binary asset (50 MiB).
pub const DEFAULT_MAX_ASSET_BYTES: usize = 50 * 1024 * 1024;

/// Default maximum aggregate size for a single import/export asset batch (256 MiB).
pub const DEFAULT_MAX_BATCH_BYTES: usize = 256 * 1024 * 1024;

/// Default maximum concurrent asset upload/download operations.
pub const DEFAULT_MAX_CONCURRENCY: usize = 8;

/// Prefix applied to all generated upload filenames.
const FILENAME_PREFIX: &str = "office-asset";

/// Number of lowercase hex characters from the SHA-256 digest included in upload filenames.
const FILENAME_HASH_PREFIX_LEN: usize = 16;

/// Maximum sanitized stem length retained from a caller filename hint.
const MAX_HINT_STEM_LEN: usize = 48;

/// Maximum length of a fallback extension accepted from a caller hint.
const MAX_HINT_EXT_LEN: usize = 10;

/// Allowlist of safe, non-scriptable binary/media/font extensions accepted from untrusted
/// filename hints when `content_type` does not map to a known extension.
const ALLOWED_FALLBACK_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "emf", "wmf", "wdp", "ico", "avif",
    "heic", "heif", "mp3", "m4a", "wav", "ogg", "aac", "flac", "mp4", "webm", "mov", "m4v", "avi",
    "wmv", "ttf", "otf", "woff", "woff2", "odttf", "eot", "bin", "pdf", "docx", "pptx", "xlsx",
    "doc", "ppt", "xls", "vsdx", "vdx", "ole", "dat", "zip",
];

/// Validation error returned when constructing an invalid [`AssetPolicy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AssetPolicyError {
    /// `max_asset_bytes` was zero.
    #[error("max_asset_bytes must be greater than zero")]
    ZeroMaxAssetBytes,
    /// `max_batch_bytes` was zero.
    #[error("max_batch_bytes must be greater than zero")]
    ZeroMaxBatchBytes,
    /// `max_concurrency` was zero.
    #[error("max_concurrency must be greater than zero")]
    ZeroMaxConcurrency,
}

/// Validated byte budgets and concurrency limit for Office binary asset operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssetPolicy {
    max_asset_bytes: NonZeroUsize,
    max_batch_bytes: NonZeroUsize,
    max_concurrency: NonZeroUsize,
}

impl Default for AssetPolicy {
    fn default() -> Self {
        Self {
            max_asset_bytes: NonZeroUsize::new(DEFAULT_MAX_ASSET_BYTES)
                .expect("DEFAULT_MAX_ASSET_BYTES is non-zero"),
            max_batch_bytes: NonZeroUsize::new(DEFAULT_MAX_BATCH_BYTES)
                .expect("DEFAULT_MAX_BATCH_BYTES is non-zero"),
            max_concurrency: NonZeroUsize::new(DEFAULT_MAX_CONCURRENCY)
                .expect("DEFAULT_MAX_CONCURRENCY is non-zero"),
        }
    }
}

impl AssetPolicy {
    /// Constructs a validated policy, rejecting zero values for any limit.
    pub fn new(
        max_asset_bytes: usize,
        max_batch_bytes: usize,
        max_concurrency: usize,
    ) -> Result<Self, AssetPolicyError> {
        let max_asset_bytes =
            NonZeroUsize::new(max_asset_bytes).ok_or(AssetPolicyError::ZeroMaxAssetBytes)?;
        let max_batch_bytes =
            NonZeroUsize::new(max_batch_bytes).ok_or(AssetPolicyError::ZeroMaxBatchBytes)?;
        let max_concurrency =
            NonZeroUsize::new(max_concurrency).ok_or(AssetPolicyError::ZeroMaxConcurrency)?;

        Ok(Self {
            max_asset_bytes,
            max_batch_bytes,
            max_concurrency,
        })
    }

    /// Returns a copy of this policy with an updated per-asset byte limit.
    pub fn with_max_asset_bytes(
        mut self,
        max_asset_bytes: usize,
    ) -> Result<Self, AssetPolicyError> {
        self.max_asset_bytes =
            NonZeroUsize::new(max_asset_bytes).ok_or(AssetPolicyError::ZeroMaxAssetBytes)?;
        Ok(self)
    }

    /// Returns a copy of this policy with an updated batch byte budget.
    pub fn with_max_batch_bytes(
        mut self,
        max_batch_bytes: usize,
    ) -> Result<Self, AssetPolicyError> {
        self.max_batch_bytes =
            NonZeroUsize::new(max_batch_bytes).ok_or(AssetPolicyError::ZeroMaxBatchBytes)?;
        Ok(self)
    }

    /// Returns a copy of this policy with an updated concurrency limit.
    pub fn with_max_concurrency(
        mut self,
        max_concurrency: usize,
    ) -> Result<Self, AssetPolicyError> {
        self.max_concurrency =
            NonZeroUsize::new(max_concurrency).ok_or(AssetPolicyError::ZeroMaxConcurrency)?;
        Ok(self)
    }

    /// Maximum permitted byte length of a single binary asset.
    pub fn max_asset_bytes(&self) -> usize {
        self.max_asset_bytes.get()
    }

    /// Maximum permitted aggregate byte length across one import/export batch.
    pub fn max_batch_bytes(&self) -> usize {
        self.max_batch_bytes.get()
    }

    /// Maximum number of concurrent upload or download operations.
    pub fn max_concurrency(&self) -> usize {
        self.max_concurrency.get()
    }
}

/// Builds a deterministic, ASCII-safe upload filename from an asset's SHA-256 digest,
/// content type, and optional filename or OPC part-path hint.
///
/// Path separators, `..` traversal sequences, control characters, and non-ASCII characters
/// are stripped from `hint`. Extensions are derived primarily from `content_type`, falling
/// back to a sanitized alphanumeric hint extension or `"bin"`.
pub fn asset_upload_filename(
    sha256: &Sha256Hex,
    content_type: &ContentType,
    hint: Option<&str>,
) -> String {
    let short_hash = &sha256.as_str()[..FILENAME_HASH_PREFIX_LEN];
    let (hint_stem, hint_ext) = hint.map(parse_hint).unwrap_or((String::new(), None));
    let ext = extension_from_content_type(content_type)
        .map(str::to_owned)
        .or(hint_ext)
        .unwrap_or_else(|| "bin".to_owned());

    if hint_stem.is_empty() {
        format!("{FILENAME_PREFIX}-{short_hash}.{ext}")
    } else {
        format!("{FILENAME_PREFIX}-{hint_stem}-{short_hash}.{ext}")
    }
}

/// Extracts a sanitized ASCII stem and optional lowercase ASCII extension from `hint`.
fn parse_hint(hint: &str) -> (String, Option<String>) {
    // Take only the final path segment across both POSIX and Windows separators so directory
    // prefixes and `..` traversal segments can never survive into the filename.
    let last_segment = hint
        .split(['/', '\\'])
        .rfind(|segment| !segment.is_empty())
        .unwrap_or("");

    let trimmed = last_segment.trim_matches('.');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return (String::new(), None);
    }

    let (raw_stem, raw_ext) = match trimmed.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, Some(ext)),
        _ => (trimmed, None),
    };

    let stem = sanitize_stem(raw_stem);
    let ext = raw_ext.and_then(sanitize_ext);
    (stem, ext)
}

fn sanitize_stem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_HINT_STEM_LEN));
    let mut prev_sep = false;

    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() {
            out.push(byte.to_ascii_lowercase() as char);
            prev_sep = false;
        } else if matches!(byte, b'-' | b'_' | b' ' | b'.') && !out.is_empty() && !prev_sep {
            out.push('-');
            prev_sep = true;
        }
        // Control characters, path separators, quotes, and non-ASCII bytes are dropped.

        if out.len() >= MAX_HINT_STEM_LEN {
            break;
        }
    }

    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn sanitize_ext(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.len() > MAX_HINT_EXT_LEN {
        return None;
    }
    if !raw.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    ALLOWED_FALLBACK_EXTENSIONS
        .contains(&lower.as_str())
        .then_some(lower)
}

fn extension_from_content_type(content_type: &ContentType) -> Option<&'static str> {
    match content_type.media_type().to_ascii_lowercase().as_str() {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/svg+xml" => Some("svg"),
        "image/bmp" | "image/x-ms-bmp" => Some("bmp"),
        "image/tiff" => Some("tiff"),
        "image/x-emf" | "image/emf" => Some("emf"),
        "image/x-wmf" | "image/wmf" => Some("wmf"),
        "image/vnd.ms-photo" => Some("wdp"),
        "image/x-icon" | "image/vnd.microsoft.icon" => Some("ico"),
        "audio/mpeg" => Some("mp3"),
        "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/wav" | "audio/x-wav" => Some("wav"),
        "audio/ogg" => Some("ogg"),
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "video/quicktime" => Some("mov"),
        "font/ttf" | "application/x-font-ttf" => Some("ttf"),
        "font/otf" | "application/x-font-opentype" | "application/vnd.ms-opentype" => Some("otf"),
        "font/woff" => Some("woff"),
        "font/woff2" => Some("woff2"),
        "application/vnd.openxmlformats-officedocument.obfuscatedfont" => Some("odttf"),
        "application/pdf" => Some("pdf"),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => Some("xlsx"),
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => Some("docx"),
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => Some("pptx"),
        "application/vnd.openxmlformats-officedocument.oleobject" => Some("bin"),
        _ => None,
    }
}

#[cfg(test)]
mod test;
