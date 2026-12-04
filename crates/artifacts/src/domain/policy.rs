//! The rules every response from the content domain carries.
//!
//! The page is code its viewer did not write, running beside data that will
//! later be the viewer's. These headers keep it to its own origin: it can load
//! and fetch only its own files, cannot submit forms, open popups, navigate
//! its frame anywhere else, or be shown anywhere but inside Macro's frame
//! document. See `docs/architecture/artifacts.md` for what they cannot stop.

#[cfg(test)]
mod test;

use crate::domain::models::RuntimeVersion;
use crate::domain::origins::{ContentOrigins, RUNTIME_PATH_PREFIX};

/// The page's sandbox, as the frame document sets it on the page's iframe and
/// as the page's own responses repeat it. Scripts run on the artifact's own
/// origin, so it keeps its storage. There is no `allow-forms`,
/// `allow-popups`, `allow-top-navigation`, `allow-modals` or
/// `allow-downloads`.
pub const PAGE_SANDBOX: &str = "allow-scripts allow-same-origin";

/// Features a page never gets, whatever the frame's `allow` attribute says.
const PERMISSIONS_POLICY: &str = "accelerometer=(), ambient-light-sensor=(), autoplay=(), bluetooth=(), camera=(), display-capture=(), encrypted-media=(), fullscreen=(), gamepad=(), geolocation=(), gyroscope=(), hid=(), identity-credentials-get=(), idle-detection=(), local-fonts=(), magnetometer=(), microphone=(), midi=(), otp-credentials=(), payment=(), picture-in-picture=(), publickey-credentials-create=(), publickey-credentials-get=(), screen-wake-lock=(), serial=(), storage-access=(), usb=(), web-share=(), window-management=(), xr-spatial-tracking=()";

/// A response header.
pub type Header = (&'static str, String);

fn common() -> Vec<Header> {
    vec![
        ("x-content-type-options", "nosniff".to_owned()),
        ("referrer-policy", "no-referrer".to_owned()),
        ("x-dns-prefetch-control", "off".to_owned()),
        ("permissions-policy", PERMISSIONS_POLICY.to_owned()),
        ("cross-origin-opener-policy", "same-origin".to_owned()),
    ]
}

/// The policy on an artifact's files. `connect-src 'self'` and the
/// image, font and media rules mean the page reaches nothing but its own
/// origin, which serves only its own files. `frame-src 'none'` keeps it from
/// nesting anything, `form-action 'none'` from submitting anywhere, and
/// `frame-ancestors` lets only Macro's frame document show it, inside the
/// Macro app: a browser checks the directive against every ancestor, not
/// just the parent, so the app's origins are listed too.
pub fn page_headers(origins: &ContentOrigins) -> Vec<Header> {
    let policy = format!(
        "default-src 'self'; \
         script-src 'self' 'unsafe-inline' 'unsafe-eval' blob:; \
         style-src 'self' 'unsafe-inline'; \
         img-src 'self' data: blob:; \
         font-src 'self' data:; \
         media-src 'self' data: blob:; \
         connect-src 'self'; \
         worker-src 'self' blob:; \
         frame-src 'none'; \
         object-src 'none'; \
         manifest-src 'none'; \
         base-uri 'none'; \
         form-action 'none'; \
         frame-ancestors {} {}; \
         sandbox {PAGE_SANDBOX}",
        origins.frame_origin(),
        origins.app_origins().join(" ")
    );
    let mut headers = common();
    headers.push(("content-security-policy", policy));
    headers.push(("cross-origin-resource-policy", "same-origin".to_owned()));
    headers
}

/// The policy on the frame document. Its `frame-src` names only this
/// artifact's origin, and an embedder's `frame-src` governs every navigation
/// of the frames it embeds, including ones the page starts itself: the page
/// cannot take its frame to any other origin. Only the Macro app may embed it.
pub fn frame_headers(origins: &ContentOrigins, document_id: &str) -> Vec<Header> {
    let policy = format!(
        "default-src 'none'; \
         script-src 'self'; \
         style-src 'self'; \
         frame-src {}; \
         base-uri 'none'; \
         form-action 'none'; \
         frame-ancestors {}",
        origins.artifact_origin(document_id),
        origins.app_origins().join(" ")
    );
    let mut headers = common();
    headers.push(("content-security-policy", policy));
    headers
}

/// The policy on Macro's own scripts and styles served from the content
/// domain: the runtime stub and the frame document's script.
pub fn asset_headers() -> Vec<Header> {
    let mut headers = common();
    headers.push(("content-security-policy", "default-src 'none'".to_owned()));
    headers
}

/// Put the runtime stub ahead of every script in an HTML page: after the
/// opening `<head>` tag when there is one, otherwise after the doctype (a
/// script before it would put the page in quirks mode), otherwise at the
/// very start.
pub fn inject_runtime(html: &[u8], runtime: RuntimeVersion) -> Vec<u8> {
    let tag = format!(
        "<script src=\"{RUNTIME_PATH_PREFIX}{}.js\"></script>",
        runtime.as_str()
    );

    let position = find_head_end(html)
        .or_else(|| find_doctype_end(html))
        .unwrap_or(0);
    let mut out = Vec::with_capacity(html.len() + tag.len());
    out.extend_from_slice(&html[..position]);
    out.extend_from_slice(tag.as_bytes());
    out.extend_from_slice(&html[position..]);
    out
}

/// The byte after the first `<head …>` tag, matched without regard to case.
fn find_head_end(html: &[u8]) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(offset) = find(&lower[from..], b"<head") {
        let start = from + offset;
        let after = start + b"<head".len();
        // `<header>` is not `<head>`.
        match lower.get(after) {
            Some(b'>') => return Some(after + 1),
            Some(byte) if byte.is_ascii_whitespace() => {
                return find(&lower[after..], b">").map(|end| after + end + 1);
            }
            _ => from = after,
        }
    }
    None
}

/// The byte after a leading `<!doctype …>`.
fn find_doctype_end(html: &[u8]) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let start = lower.iter().position(|byte| !byte.is_ascii_whitespace())?;
    if !lower[start..].starts_with(b"<!doctype") {
        return None;
    }
    find(&lower[start..], b">").map(|end| start + end + 1)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
