//! Shared name/email/title matching for server directory reads and client cache search.
#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod names;
pub mod ranking;

/// Maximum raw query size accepted by the interactive search interfaces.
pub const MAX_QUERY_BYTES: usize = 512;

/// Collapse whitespace and apply Unicode lowercase, matching cached projection text.
pub fn normalize_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Score one normalized token found as an unbroken run of normalized text:
/// where it occurs whole (1.0 where it starts a word, 0.9 inside one), or where
/// it runs on across the following words from a word's start, their separators
/// skipped (`userzero` in "user zero", 1.0). None means its characters occur
/// only spread out.
pub fn run_score(haystack: &str, needle: &str) -> Option<f64> {
    match haystack.find(needle) {
        Some(start) => Some(if starts_word(haystack, start) {
            1.0
        } else {
            0.9
        }),
        None => runs_across_words(haystack, needle).then_some(1.0),
    }
}

/// Whether `needle` occurs in `haystack` as [`run_score`] accepts it.
pub fn holds_run(haystack: &str, needle: &str) -> bool {
    haystack.contains(needle) || runs_across_words(haystack, needle)
}

fn starts_word(haystack: &str, start: usize) -> bool {
    start == 0
        || haystack.get(..start).is_some_and(|before| {
            before
                .chars()
                .next_back()
                .is_some_and(|character| !character.is_alphanumeric())
        })
}

/// Arabic harakat and Hebrew points. Writing leaves them out at will, so a run
/// skips them in the text and in the typed word alike. The browser's
/// `isPointingMark` lists the same ranges.
fn is_pointing_mark(character: char) -> bool {
    matches!(
        character,
        '\u{0591}'..='\u{05BD}'
            | '\u{05BF}'
            | '\u{05C1}'..='\u{05C2}'
            | '\u{05C4}'..='\u{05C5}'
            | '\u{05C7}'
            | '\u{0610}'..='\u{061A}'
            | '\u{064B}'..='\u{065F}'
            | '\u{0670}'
            | '\u{06D6}'..='\u{06DC}'
            | '\u{06DF}'..='\u{06E4}'
            | '\u{06E7}'..='\u{06E8}'
            | '\u{06EA}'..='\u{06ED}'
    )
}

fn is_run_letter(character: &char) -> bool {
    character.is_alphanumeric() && !is_pointing_mark(*character)
}

/// Whether `needle`, letters and digits only, is the start of `haystack`'s
/// words from some word on, joined without their separators. Only word starts
/// holding the needle's first character are walked.
fn runs_across_words(haystack: &str, needle: &str) -> bool {
    if !needle.chars().all(char::is_alphanumeric) {
        return false;
    }
    let Some(first) = needle.chars().find(is_run_letter) else {
        return false;
    };
    haystack.match_indices(first).any(|(start, _)| {
        starts_word(haystack, start)
            && haystack.get(start..).is_some_and(|rest| {
                let mut wanted = needle.chars().filter(is_run_letter).peekable();
                for letter in rest.chars().filter(is_run_letter) {
                    match wanted.peek() {
                        None => break,
                        Some(next) if *next == letter => {
                            wanted.next();
                        }
                        Some(_) => return false,
                    }
                }
                wanted.peek().is_none()
            })
    })
}

/// Score one normalized token as an ordered subsequence of normalized text.
/// Contiguous word/prefix matches score highest; gaps are measured in characters.
/// None means the token does not match. Freshness/type boosts belong to callers.
pub fn subsequence_score(haystack: &str, needle: &str) -> Option<f64> {
    if let Some(start) = haystack.find(needle) {
        return Some(if starts_word(haystack, start) {
            1.0
        } else {
            0.9
        });
    }
    let mut chars = needle.chars();
    let mut wanted = chars.next()?;
    let mut first = None;
    for (position, character) in haystack.chars().enumerate() {
        if character == wanted {
            first.get_or_insert(position);
            match chars.next() {
                Some(next) => wanted = next,
                None => {
                    let span = position.saturating_sub(first.unwrap_or(position)) + 1;
                    return Some((needle.chars().count() as f64 / span as f64).clamp(0.1, 0.8));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod test;
