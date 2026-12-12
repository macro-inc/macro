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

/// Written before a domain's last label in search text: a typed word never
/// starts in that label, so `com` doesn't match every `.com` address, while
/// `acme` and `acme.com` still do. The browser's `TOP_LEVEL_MARK` is the same
/// character.
pub const TOP_LEVEL_MARK: char = '\u{2060}';

/// `domain` with [`TOP_LEVEL_MARK`] before its last label (`acme.com` →
/// `acme.⁠com`), unchanged when it has a single label.
pub fn mark_top_level_label(domain: &str) -> String {
    match domain.rfind('.') {
        Some(dot) => {
            let (head, label) = domain.split_at(dot + 1);
            format!("{head}{TOP_LEVEL_MARK}{label}")
        }
        None => domain.to_string(),
    }
}

/// The parts of `haystack` a run may start in, with their byte offsets: all
/// of it but each marked last label, from its mark to the next whitespace. A
/// typed word never holds the mark, so it never occurs across one.
fn run_segments(haystack: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut rest = Some((0, haystack));
    std::iter::from_fn(move || {
        let (offset, text) = rest.take()?;
        let Some(mark) = text.find(TOP_LEVEL_MARK) else {
            return Some((offset, text));
        };
        let label = mark + TOP_LEVEL_MARK.len_utf8();
        let after = text
            .get(label..)
            .and_then(|tail| tail.find(char::is_whitespace))
            .map_or(text.len(), |end| label + end);
        rest = text.get(after..).map(|tail| (offset + after, tail));
        text.get(..mark).map(|head| (offset, head))
    })
}

/// Where `needle` first occurs in `haystack` as a run may start: anywhere but
/// inside a marked last label. A needle holding a dot also runs across the
/// mark (`acme.com` in `acme.⁠com`), and then starts before the label.
fn find_run(haystack: &str, needle: &str) -> Option<usize> {
    let Some(first) = haystack.find(needle) else {
        return across_top_level_mark(haystack, needle);
    };
    if haystack
        .get(..first)
        .is_some_and(|before| !before.contains(TOP_LEVEL_MARK))
        && !haystack[first..].starts_with(TOP_LEVEL_MARK)
    {
        return Some(first);
    }
    run_segments(haystack)
        .find_map(|(offset, segment)| segment.find(needle).map(|start| offset + start))
        .or_else(|| across_top_level_mark(haystack, needle))
}

/// Whether `needle` occurs in `haystack` where a run may start: [`find_run`]
/// without the position, through `contains`' faster search. Most texts miss
/// the needle, so one search of the whole text rules them out first.
fn occurs_as_run(haystack: &str, needle: &str) -> bool {
    (haystack.contains(needle)
        && run_segments(haystack).any(|(_, segment)| segment.contains(needle)))
        || across_top_level_mark(haystack, needle).is_some()
}

/// Where `needle` starts when it runs across a mark: its part through one of
/// its dots ends just before a mark, and the rest follows the mark.
fn across_top_level_mark(haystack: &str, needle: &str) -> Option<usize> {
    if !needle.contains('.') {
        return None;
    }
    haystack
        .match_indices(TOP_LEVEL_MARK)
        .find_map(|(mark, _)| {
            let before = haystack.get(..mark)?;
            let after = haystack.get(mark + TOP_LEVEL_MARK.len_utf8()..)?;
            needle.match_indices('.').find_map(|(dot, _)| {
                let (head, rest) = needle.split_at(dot + 1);
                (before.ends_with(head) && after.starts_with(rest)).then(|| mark - head.len())
            })
        })
}

/// Score one normalized token found as an unbroken run of normalized text:
/// where it occurs whole (1.0 where it starts a word, 0.9 inside one), or where
/// it runs on across the following words from a word's start, their separators
/// skipped (`userzero` in "user zero", 1.0). None means its characters occur
/// only spread out.
pub fn run_score(haystack: &str, needle: &str) -> Option<f64> {
    match find_run(haystack, needle) {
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
    occurs_as_run(haystack, needle) || runs_across_words(haystack, needle)
}

fn starts_word(haystack: &str, start: usize) -> bool {
    start == 0
        || haystack.get(..start).is_some_and(|before| {
            before.chars().next_back().is_some_and(|character| {
                !character.is_alphanumeric() && character != TOP_LEVEL_MARK
            })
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
