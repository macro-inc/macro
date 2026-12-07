//! Long, random-looking strings, masked whole with no hint.
//!
//! The scan finds runs of token characters (`A-Za-z0-9_+/-`, with base64's
//! padding) at least `random.shortest` long that start where a token may
//! start, and judges each; a data URL or a URL up to its query is skipped
//! whole, so a page's links keep working. Where a kept run and a token start
//! at the same place, the kept run wins.

use crate::shapes::{mixed, starts_at};
use crate::table::{Compiled, TABLE};
use crate::{Masked, masked_as, replaced};
use std::borrow::Cow;
use std::ops::Range;

pub(crate) fn token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'+' | b'/' | b'-')
}

/// Bits per character, from how often each character occurs.
pub(crate) fn entropy(text: &str) -> f64 {
    // In the order each character is first seen, as the TypeScript copy sums.
    let mut counts: Vec<(char, usize)> = Vec::new();
    for character in text.chars() {
        match counts.iter_mut().find(|(seen, _)| *seen == character) {
            Some((_, count)) => *count += 1,
            None => counts.push((character, 1)),
        }
    }

    let length = text.encode_utf16().count() as f64;
    counts.iter().fold(0.0, |bits, (_, count)| {
        let share = *count as f64 / length;
        bits - share * share.log2()
    })
}

/// The share of `text`'s letters in words (three lower case letters after an
/// optional capital, or four capitals): high in identifiers, low in random
/// strings.
fn word_share(text: &str) -> f64 {
    let letters = text.bytes().filter(u8::is_ascii_alphabetic).count();
    if letters == 0 {
        return 0.0;
    }

    let words: usize = lazy_regex::regex!(r"[A-Z]?[a-z]{3,}|[A-Z]{4,}")
        .find_iter(text)
        .map(|word| word.len())
        .sum();
    words as f64 / letters as f64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Random,
    Hex,
}

/// What one piece of a token (no `/` in it) looks like: random (upper case,
/// lower case and digits mixed, with high entropy and few words), hex (one
/// case of hex digits and letters, never a UUID, which has dashes), or
/// neither.
fn kind_of(table: &Compiled, piece: &str) -> Option<Kind> {
    let bare = piece.trim_end_matches('=');
    if bare.len() < table.random.shortest {
        return None;
    }

    if bare
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() || byte == b'_' || byte == b'-')
    {
        let one_case = bare
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
            || bare
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase());
        let hex = one_case
            && bare.bytes().any(|byte| byte.is_ascii_digit())
            && bare.bytes().any(|byte| byte.is_ascii_alphabetic())
            && entropy(bare) >= table.random.hex_entropy;
        return hex.then_some(Kind::Hex);
    }

    let random = mixed(bare)
        && entropy(bare) >= table.random.mixed_entropy
        && word_share(bare) <= table.random.most_word_share;
    random.then_some(Kind::Random)
}

/// Whether a secret's label (`Signing Secret`, `api_key=`) is shortly before
/// byte `at`, on its line.
fn labelled(table: &Compiled, text: &str, at: usize) -> bool {
    // `labelReach` UTF-16 units back, as the TypeScript copy slices.
    let before = &text[..at];
    let mut units = 0;
    let mut from = at;
    for (index, character) in before.char_indices().rev() {
        units += character.len_utf16();
        if units > table.random.label_reach {
            break;
        }
        from = index;
    }

    let reach = &before[from..];
    let line = reach.rsplit('\n').next().unwrap_or(reach);
    table.secret_label.is_match(line)
}

/// The mask for a run of token characters at `at`, and how many secrets it
/// holds: a random piece always, hex (a hash, an object id or a secret) only
/// after a secret's label, on the line or as `label`. A run with `/` in it is
/// a path more often than base64: each piece between the slashes is judged on
/// its own, and the whole run is masked only when it reads as base64 (a `+`
/// or `=` padding, not starting at a `/`). Once a piece is masked, the pieces
/// before it are a run of their own, as when the text is masked again, and
/// are judged as one.
fn mask_run(
    table: &Compiled,
    run: &str,
    text: &str,
    at: usize,
    labelled_all: bool,
) -> Option<(String, usize)> {
    // Stripe's public ids are random but no secret; each piece is judged.
    let secret = |piece: &str| {
        if table.public_ids.is_match(piece) {
            return false;
        }
        match kind_of(table, piece) {
            Some(Kind::Random) => true,
            Some(Kind::Hex) => labelled_all || labelled(table, text, at),
            None => false,
        }
    };
    let base64 = |run: &str| {
        !run.starts_with('/')
            && !table.public_ids.is_match(run)
            && (run.contains('+') || run.ends_with('='))
            && kind_of(table, &run.replace('/', "")) == Some(Kind::Random)
    };

    if !run.contains('/') {
        return secret(run).then(|| (masked_as("", run), 1));
    }

    let pieces: Vec<&str> = run.split('/').collect();
    let secrets: Vec<bool> = pieces.iter().map(|piece| secret(piece)).collect();
    let Some(first_secret) = secrets.iter().position(|is_secret| *is_secret) else {
        return base64(run).then(|| (masked_as("", run), 1));
    };
    let masked: Vec<String> = pieces
        .iter()
        .zip(&secrets)
        .map(|(piece, is_secret)| {
            if *is_secret {
                masked_as("", piece)
            } else {
                (*piece).to_owned()
            }
        })
        .collect();
    let count = secrets.iter().filter(|is_secret| **is_secret).count();

    // The pieces before the first secret one, with the `/` after them, end
    // at its mask: a run of their own when the text is masked again.
    let head_length: usize = pieces[..first_secret]
        .iter()
        .map(|piece| piece.len() + 1)
        .sum();
    let head = &run[..head_length];
    if head.len() >= table.random.shortest && base64(head) {
        let tail = masked[first_secret..].join("/");
        return Some((format!("{}{tail}", masked_as("", head)), count + 1));
    }
    Some((masked.join("/"), count))
}

/// The first run of token characters at least `shortest` long that starts
/// at or after `from` where a token may start: its range, with up to two
/// `=` of padding.
fn next_token(text: &[u8], from: usize, shortest: usize) -> Option<Range<usize>> {
    let mut at = from;
    while at < text.len() {
        if !token(text[at]) {
            at += 1;
            continue;
        }

        let run_end = text[at..]
            .iter()
            .position(|byte| !token(*byte))
            .map_or(text.len(), |length| at + length);
        // Inside a run only a JSON escape's end (`\n` then the token) can start one.
        let start = (at..run_end).find(|start| starts_at(text, *start, token));
        if let Some(start) = start
            && run_end - start >= shortest
        {
            let padding = text[run_end..]
                .iter()
                .take(2)
                .take_while(|byte| **byte == b'=')
                .count();
            return Some(start..run_end + padding);
        }
        at = run_end;
    }
    None
}

/// `text` with its random-looking strings masked. `label` names what the
/// text is: when it is a secret's label, hex in the text is masked too.
pub(crate) fn mask<'text>(text: &'text str, label: &str) -> Masked<'text> {
    let table = &*TABLE;
    let bytes = text.as_bytes();
    let labelled_all = table.secret_label.is_match(label);
    let mut replacements: Vec<(Range<usize>, String)> = Vec::new();
    let mut count = 0;
    let mut cursor = 0;
    let mut kept = table.kept_runs.find_at(text, cursor);

    while let Some(run) = next_token(bytes, cursor, table.random.shortest) {
        while kept.is_some_and(|kept| kept.start() < cursor) {
            kept = table.kept_runs.find_at(text, cursor);
        }
        if let Some(skip) = kept
            && skip.start() <= run.start
        {
            cursor = skip.end();
            continue;
        }

        if let Some((replacement, masked)) =
            mask_run(table, &text[run.clone()], text, run.start, labelled_all)
        {
            count += masked;
            replacements.push((run.clone(), replacement));
        }
        cursor = run.end;
    }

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
