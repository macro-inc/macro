//! `@handle` written as plain text in Macro Markdown, the way people address
//! someone in Slack or GitHub without picking a mention chip.

use crate::parse::{ParsedXmlText, TextSegment};
use nom::{
    IResult, Parser,
    bytes::complete::{tag_no_case, take_until, take_while1},
    character::complete::char,
    combinator::recognize,
    sequence::preceded,
};

#[cfg(test)]
mod test;

/// A handle's characters: what `bots` accepts in a handle, in either case.
fn is_handle_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'
}

fn handle(input: &str) -> IResult<&str, &str> {
    preceded(char('@'), take_while1(is_handle_char)).parse(input)
}

/// Every handle written as `@handle` in plain text, in order, as written.
///
/// Only someone being addressed counts: not mention chips or other `<m-*>`
/// tags (broken ones included), not code (inline, or fenced with ``` or
/// `~~~`) or quoted lines (`> ...`), where `@build` is shown or repeated
/// rather than said. The `@` must start a word and the handle must end it,
/// so an email address (`me@build.test`), a URL (`https://site.test/@build`)
/// or a package scope (`@build/sdk`) names no handle.
#[must_use]
pub fn plain_text_handles(content: &str) -> Vec<String> {
    // Lenient: a coding request often holds a `<` (`Option<T>`) that opens no
    // tag. A tag between two pieces of text keeps them apart.
    let mut text = String::new();
    for segment in &ParsedXmlText::parse_lenient(content).0 {
        match segment {
            TextSegment::Plain(plain) => text.push_str(plain),
            TextSegment::Xml(_) => text.push(' '),
        }
    }
    let text = without_raw_tags(&text);

    let mut handles = Vec::new();
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();

        // A fenced block runs from its opening fence to the next fence of
        // the same kind.
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            continue;
        }
        if let Some(marker) = FENCES
            .into_iter()
            .find(|marker| trimmed.starts_with(marker))
        {
            // A fence closed on its own line (```x```) is one line of code.
            if !trimmed[marker.len()..].contains(marker) {
                fence = Some(marker);
            }
            continue;
        }

        // A quoted line repeats someone else's words.
        if trimmed.starts_with('>') {
            continue;
        }

        for prose in outside_inline_code(line) {
            handles.extend(handles_in_prose(prose).map(str::to_owned));
        }
    }
    handles
}

const FENCES: [&str; 2] = ["```", "~~~"];

/// A `<m-*>` tag lenient parsing kept as text because it could not read it,
/// from its start through its closing `</m-*>`, or to the end when it has none.
fn raw_tag(input: &str) -> IResult<&str, &str> {
    recognize((
        tag_no_case("<m-"),
        take_until("</m-"),
        take_until(">"),
        char('>'),
    ))
    .parse(input)
}

/// `text` without the tags lenient parsing left raw (a broken chip), whose
/// JSON is not something anyone typed.
fn without_raw_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    // ASCII lowercasing keeps byte offsets, so the match indexes `rest`.
    while let Some(start) = rest.to_ascii_lowercase().find("<m-") {
        out.push_str(&rest[..start]);
        out.push(' ');
        rest = raw_tag(&rest[start..]).map_or("", |(after, _)| after);
    }
    out.push_str(rest);
    out
}

/// The parts of a line outside inline code. A backtick with nothing to
/// close it is a literal backtick, so the text after it is still prose.
fn outside_inline_code(line: &str) -> Vec<&str> {
    let unpaired = line.matches('`').count() % 2 == 1;
    let (paired, tail) = match line.rfind('`') {
        Some(last) if unpaired => (&line[..last], &line[last + 1..]),
        _ => (line, ""),
    };

    // Splitting on backticks leaves the text outside code at even positions.
    paired.split('`').step_by(2).chain([tail]).collect()
}

/// What may sit right before the `@` of a handle: not part of a word, an
/// address (`a.b@`, `a@@`) or a URL path (`/@`, `:@`).
fn can_precede(ch: char) -> bool {
    !is_handle_char(ch) && !matches!(ch, '.' | '@' | '/' | ':')
}

fn handles_in_prose(prose: &str) -> impl Iterator<Item = &str> {
    prose.match_indices('@').filter_map(move |(at, _)| {
        let starts_word = prose[..at].chars().next_back().is_none_or(can_precede);
        if !starts_word {
            return None;
        }
        let (rest, name) = handle(&prose[at..]).ok()?;

        // A handle ends its word: not a domain (`@build.test`), a package
        // path (`@build/sdk`) or another address.
        let mut after = rest.chars();
        let ends_word = match after.next() {
            None => true,
            Some('@' | '/') => false,
            Some('.') => !after.next().is_some_and(is_handle_char),
            Some(_) => true,
        };
        ends_word.then_some(name)
    })
}
