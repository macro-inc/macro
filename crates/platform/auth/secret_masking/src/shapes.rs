//! Known token shapes: each keeps its hint and loses the rest.
//!
//! The scan walks the places a hint could start (any hint, matched without
//! regard to case, so none is missed). At each: a data URL that doesn't
//! start inside a token is skipped whole; a place inside a word or a token
//! (or right after a backslash that isn't a JSON escape) is passed by,
//! except by shapes that may start in a word; otherwise the shapes are
//! tried there, anchored, in the table's order, and
//! the first that matches is masked, or, when its `holds` check fails, the
//! scan goes on after its hint. A masked shape's hint is kept, so it is
//! scanned too, as the masked text is (a token in a URL's scheme, a key in a
//! private key's label). Right after a mask counts as a start, so
//! masking the masked text again finds nothing new. The TypeScript copy in
//! `packages/teammate/behavior/redaction` walks the same way.

use crate::table::{CompiledSecret, CompiledShape, FollowedBy, Holds, SecretKind, TABLE};
use crate::{Masked, masked_as, replaced};
use std::borrow::Cow;
use std::ops::Range;

/// Whether a shape may start at byte `at`: not in the middle of a word or a
/// token, nor right after a backslash, but right after an escape (`\n`) in
/// JSON text.
pub(crate) fn starts_at(text: &[u8], at: usize, inside: impl Fn(u8) -> bool) -> bool {
    let Some(before) = at.checked_sub(1).and_then(|index| text.get(index)) else {
        return true;
    };
    if !inside(*before) && *before != b'\\' {
        return true;
    }

    let escape = at
        .checked_sub(2)
        .and_then(|index| text.get(index))
        .is_some_and(|backslash| *backslash == b'\\');
    escape && matches!(before, b'n' | b'r' | b't' | b'b' | b'f')
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Has a digit, or both upper and lower case letters.
pub(crate) fn not_prose(text: &str) -> bool {
    let digit = text.bytes().any(|byte| byte.is_ascii_digit());
    let lower = text.bytes().any(|byte| byte.is_ascii_lowercase());
    let upper = text.bytes().any(|byte| byte.is_ascii_uppercase());
    digit || (lower && upper)
}

/// Has upper case, lower case and a digit.
pub(crate) fn mixed(text: &str) -> bool {
    let digit = text.bytes().any(|byte| byte.is_ascii_digit());
    let lower = text.bytes().any(|byte| byte.is_ascii_lowercase());
    let upper = text.bytes().any(|byte| byte.is_ascii_uppercase());
    digit && lower && upper
}

/// A shape's match at the start of `rest`: the hint's length and the
/// secret's, both in bytes.
struct Found {
    hint: usize,
    secret: usize,
}

fn block_end(rest: &str, until: &regex::Regex, stop_before: &str) -> usize {
    // Up to the next block at most, so many cut blocks stay linear.
    let stop = rest.find(stop_before).unwrap_or(rest.len());
    match until.find(&rest[..stop]) {
        Some(end) => end.end(),
        None => stop,
    }
}

/// The start of `rest` up to `units` UTF-16 units long.
fn window(rest: &str, units: usize) -> &str {
    let bytes = rest.len().min(units);
    // In ASCII a byte is a unit; a character never takes fewer bytes than units.
    if rest.as_bytes()[..bytes].is_ascii() {
        return &rest[..bytes];
    }

    let mut counted = 0;
    for (index, character) in rest.char_indices() {
        counted += character.len_utf16();
        if counted > units {
            return &rest[..index];
        }
    }
    rest
}

/// The shape's match at the start of `rest`; `window` is the start of `rest`
/// a pattern shape is matched in.
fn find(shape: &CompiledShape, rest: &str, window: &str) -> Option<Found> {
    let found = match &shape.secret {
        CompiledSecret::Pattern { hint, secret } => {
            let hint_length = hint.find(window)?.len();
            let mut secret_length = secret.find(&window[hint_length..])?.len();
            // A secret that would run past the window goes on to its end
            // once it is known to be one, so a long one is masked whole.
            let reached_end =
                hint_length + secret_length == window.len() && window.len() < rest.len();
            let windowed = &window[hint_length..hint_length + secret_length];
            if reached_end && holds(shape, windowed) {
                secret_length = secret.find(&rest[hint_length..])?.len();
            }
            Found {
                hint: hint_length,
                secret: secret_length,
            }
        }
        CompiledSecret::Block {
            hint,
            until,
            stop_before,
        } => {
            let hint = hint.find(rest)?.len();
            let body = &rest[hint..];
            // A block already masked is not masked again.
            if body.starts_with(crate::ELLIPSIS) {
                return None;
            }
            Found {
                hint,
                secret: block_end(body, until, stop_before),
            }
        }
    };

    if found.secret == 0 {
        return None;
    }

    let after = &rest[found.hint + found.secret..];
    let next = after.as_bytes().first().copied();
    let followed = match shape.followed_by {
        None => true,
        Some(FollowedBy::WordEnd) => !next.is_some_and(|byte| byte.is_ascii_alphanumeric()),
        Some(FollowedBy::At) => next == Some(b'@'),
        Some(FollowedBy::NotMask) => !after.starts_with(crate::ELLIPSIS),
    };
    followed.then_some(found)
}

fn holds(shape: &CompiledShape, secret: &str) -> bool {
    match shape.holds {
        None => true,
        Some(Holds::NotProse) => not_prose(secret),
        Some(Holds::Mixed) => mixed(secret),
    }
}

/// A known token shape found in a text: where it is (its hint and secret),
/// and where its secret starts.
pub(crate) struct ShapeMatch {
    pub(crate) kind: SecretKind,
    pub(crate) range: Range<usize>,
    pub(crate) secret_start: usize,
}

/// Every known token shape in `text`, in order of their secrets, which don't
/// overlap. A shape in another's hint is found too, inside that hint.
pub(crate) fn scan(text: &str) -> Vec<ShapeMatch> {
    let mut found_shapes = Vec::new();
    scan_from(text, 0, None, &mut found_shapes);
    found_shapes
}

/// Appends the shapes in `text` from byte `cursor` on to `found_shapes`.
/// `mask_end` is where a mask ends in the text masked again, which is a
/// start too.
fn scan_from(
    text: &str,
    mut cursor: usize,
    mut mask_end: Option<usize>,
    found_shapes: &mut Vec<ShapeMatch>,
) {
    let table = &*TABLE;
    let bytes = text.as_bytes();

    while let Some(candidate) = table.candidates.find_at(text, cursor) {
        let at = candidate.start();
        let rest = &text[at..];

        // A data URL inside a token is part of the token, as the random scan reads it.
        let data_url = starts_at(bytes, at, crate::random::token)
            .then(|| table.data_url.find(rest))
            .flatten();
        if let Some(data_url) = data_url {
            cursor = at + data_url.end();
            continue;
        }

        // Right after a mask is a start too, as it is when this text is masked again.
        let after_mask = mask_end == Some(at);
        let starts = after_mask || starts_at(bytes, at, word);
        let window = window(rest, table.longest_match);
        let matched = table
            .shapes
            .iter()
            .filter(|shape| starts || shape.starts_in_word)
            .find_map(|shape| find(shape, rest, window).map(|found| (shape, found)));

        let Some((shape, found)) = matched else {
            cursor = at + rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };

        let secret_start = at + found.hint;
        let end = secret_start + found.secret;
        if !holds(shape, &text[secret_start..end]) {
            // The secret's text is scanned on, as it is once what follows in
            // it was masked, when this text is masked again.
            cursor = secret_start;
            continue;
        }

        scan_hint(text, at, secret_start..end, after_mask, found_shapes);
        found_shapes.push(ShapeMatch {
            kind: shape.kind,
            range: at..end,
            secret_start,
        });
        mask_end = Some(end);
        cursor = end;
    }
}

/// Appends the shapes in the hint at `at`, kept before `secret`. They are
/// found as a scan of the masked text finds them, once the shape's secret is
/// a mask and the shape no longer matches there: in the hint followed by
/// that mask, after the bytes `starts_at` reads before it.
fn scan_hint(
    text: &str,
    at: usize,
    secret: Range<usize>,
    after_mask: bool,
    found_shapes: &mut Vec<ShapeMatch>,
) {
    let from = text.floor_char_boundary(at.saturating_sub(2));
    let hint_end = secret.start - from;
    let masked = format!(
        "{}{}",
        &text[from..secret.start],
        masked_as("", &text[secret])
    );

    let mut in_hint = Vec::new();
    scan_from(
        &masked,
        at - from,
        after_mask.then_some(at - from),
        &mut in_hint,
    );
    // No secret holds a mask's start, so none runs on into the mask.
    found_shapes.extend(
        in_hint
            .into_iter()
            .filter(|found| found.range.end <= hint_end)
            .map(|found| ShapeMatch {
                kind: found.kind,
                range: found.range.start + from..found.range.end + from,
                secret_start: found.secret_start + from,
            }),
    );
}

/// `text` with every known token shape in it masked: each secret is, and
/// its hint is kept.
pub(crate) fn mask(text: &str) -> Masked<'_> {
    let replacements: Vec<(Range<usize>, String)> = scan(text)
        .into_iter()
        .map(|found| {
            let secret = &text[found.secret_start..found.range.end];
            (found.secret_start..found.range.end, masked_as("", secret))
        })
        .collect();

    let count = replacements.len();
    if count == 0 {
        return Masked {
            text: Cow::Borrowed(text),
            count,
        };
    }
    Masked {
        text: Cow::Owned(replaced(text, replacements)),
        count,
    }
}
