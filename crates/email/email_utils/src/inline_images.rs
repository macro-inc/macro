//! Which attachments a message's HTML body shows inline, decided exactly as
//! the email thread decides it when it leaves an attachment out of its list
//! (`apps/web/src/features/email-message/core/inline-images.ts`). Both sides
//! are tested against `inline-images-cases.json` beside the web rule.

use lazy_regex::{Lazy, Regex, lazy_regex};
use std::collections::HashSet;

#[cfg(test)]
mod test;

// The web rule is the JavaScript regex /<img\b[^>]*?\ssrc=["']cid:([^"']+)["']/gi.
// Its `i` flag folds only ASCII letters onto ASCII letters, its `\b` is an
// ASCII word boundary and its `\s` is JavaScript's whitespace set, so each is
// spelled out here: Rust's Unicode defaults would also match `ſrc` or a
// next-line character before `src`, and miss a byte order mark.
static CID_IMAGE: Lazy<Regex> = lazy_regex!(
    r#"(?i-u:<img)(?-u:\b)[^>]*?[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}](?i-u:src=)["'](?i-u:cid:)([^"']+)["']"#
);

/// Whether JavaScript's `String.prototype.trim` removes `c`.
fn is_javascript_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// A Content-ID without the angle brackets its MIME header carries.
fn normalize_content_id(content_id: &str) -> String {
    content_id
        .chars()
        .filter(|c| !matches!(c, '<' | '>'))
        .collect::<String>()
        .trim_matches(is_javascript_whitespace)
        .to_string()
}

/// The Content-IDs an HTML body shows inline through `cid:` images.
pub fn inline_content_ids(html: &str) -> HashSet<String> {
    CID_IMAGE
        .captures_iter(html)
        .filter_map(|image| image.get(1))
        .map(|id| normalize_content_id(id.as_str()))
        .filter(|id| !id.is_empty())
        .collect()
}

/// Whether a body showing `inline` (from [`inline_content_ids`]) shows the
/// attachment with this Content-ID inline. One without a Content-ID never is.
pub fn is_shown_inline(content_id: Option<&str>, inline: &HashSet<String>) -> bool {
    match content_id {
        None | Some("") => false,
        Some(content_id) => inline.contains(&normalize_content_id(content_id)),
    }
}
