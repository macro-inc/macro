//! Normalized task content, the identity the pipeline's short-circuits and
//! caches key on.

#[cfg(test)]
mod test;

use sha2::{Digest, Sha256};

/// Separates the folded title from the folded body in the hashed bytes, so a
/// title/body split can't collide with a different split of the same text.
const FIELD_SEPARATOR: u8 = 0x1f;

/// A digest of a task's title and body after folding case and whitespace, so
/// tasks that differ only in case or spacing share one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ContentKey([u8; 32]);

impl ContentKey {
    /// The key of a task with `title` and `body`.
    pub(crate) fn of(title: &str, body: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(fold(title).as_bytes());
        hasher.update([FIELD_SEPARATOR]);
        hasher.update(fold(body).as_bytes());
        Self(hasher.finalize().into())
    }
}

/// Lowercases `text` and collapses every whitespace run to one space, trimmed.
fn fold(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}
