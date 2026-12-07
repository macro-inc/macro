//! Secrets known by value: each copy replaced by `…[redacted NAME]`.

use crate::table::TABLE;
use crate::{KnownSecret, MASK_START, Masked, replaced};
use std::borrow::Cow;

/// `known` without values too short to tell from text, longest first, so a
/// secret containing another is masked whole.
pub(crate) fn prepare<'secret>(
    known: impl IntoIterator<Item = KnownSecret<'secret>>,
) -> Vec<KnownSecret<'secret>> {
    let shortest = TABLE.known.shortest;
    let mut known: Vec<_> = known
        .into_iter()
        .filter(|secret| secret.value.encode_utf16().count() >= shortest)
        .collect();
    known.sort_by_key(|secret| std::cmp::Reverse(secret.value.encode_utf16().count()));
    known
}

fn masked(secret: &KnownSecret<'_>) -> String {
    match secret.name {
        Some(name) => format!("{MASK_START} {name}]"),
        None => format!("{MASK_START}]"),
    }
}

/// `text` with every copy of each of `known` (prepared) masked, one secret
/// after another.
pub(crate) fn mask<'text>(text: &'text str, known: &[KnownSecret<'_>]) -> Masked<'text> {
    let mut text = Cow::Borrowed(text);
    let mut count = 0;
    for secret in known {
        let found: Vec<_> = text
            .match_indices(secret.value)
            .map(|(at, value)| (at..at + value.len(), masked(secret)))
            .collect();
        if found.is_empty() {
            continue;
        }

        count += found.len();
        text = Cow::Owned(replaced(&text, found));
    }
    Masked { text, count }
}
