//! Strict inline MIME allowlist and defensive HTTP security headers for serving private
//! document-scoped Office binary assets.

use opc_core::ContentType;

/// Immediate revocation cache control for authenticated private Office assets.
pub const ASSET_CACHE_CONTROL: &str = "private, no-store";

/// Prevent MIME sniffing on served Office assets.
pub const ASSET_NOSNIFF: &str = "nosniff";

/// Sandbox CSP preventing script execution even if a client renders an asset directly.
pub const ASSET_CONTENT_SECURITY_POLICY: &str = "default-src 'none'; sandbox";

/// Strict inline MIME allowlist: ONLY safe raster images and safe audio/video formats may be
/// served inline. `image/svg+xml`, HTML, PDF, fonts, OLE, EMF/WMF, ActiveX, and all other
/// content types MUST be forced to `application/octet-stream` + `Content-Disposition: attachment`.
const SAFE_INLINE_MEDIA_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/bmp",
    "image/avif",
    "image/x-icon",
    "audio/mpeg",
    "audio/mp4",
    "audio/wav",
    "audio/ogg",
    "video/mp4",
    "video/webm",
];

/// Resolved safe `Content-Type` and `Content-Disposition` values for serving an Office asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssetResponsePolicy {
    /// Canonical safe `Content-Type` header value to emit.
    pub content_type: &'static str,
    /// `Content-Disposition` header value (`"inline"` or `"attachment"`).
    pub content_disposition: &'static str,
}

/// Evaluates `stored_content_type` against the strict inline allowlist.
///
/// Allowlisted raster images and audio/video types are served inline with their canonical
/// parameter-free MIME type; every other type (including `image/svg+xml`, `text/html`,
/// `application/xhtml+xml`, `application/pdf`, fonts, OLE, EMF/WMF, and ActiveX) is forced
/// to `application/octet-stream` with `Content-Disposition: attachment`.
pub fn resolve_asset_response_policy(stored_content_type: &ContentType) -> AssetResponsePolicy {
    let media = stored_content_type.media_type();
    if let Some(&canonical) = SAFE_INLINE_MEDIA_TYPES
        .iter()
        .find(|allowed| allowed.eq_ignore_ascii_case(media))
    {
        return AssetResponsePolicy {
            content_type: canonical,
            content_disposition: "inline",
        };
    }

    AssetResponsePolicy {
        content_type: "application/octet-stream",
        content_disposition: "attachment",
    }
}

#[cfg(test)]
mod test;
