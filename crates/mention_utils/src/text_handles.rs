//! `@handle` written as plain text in Macro Markdown, the way people address
//! someone in Slack or GitHub without picking a mention chip.

use crate::parse::{ParsedXmlText, TextSegment};
use nom::{
    IResult, Parser, bytes::complete::take_while1, character::complete::char, sequence::preceded,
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
/// tags, not code (between backticks) or quoted lines (`> ...`), where
/// `@build` is shown or repeated rather than said. The `@` must start a word
/// and the handle must end it, so an email address (`me@build.test`), a URL
/// (`https://site.test/@build`) or a package scope (`@build/sdk`) names no
/// handle.
#[must_use]
pub fn plain_text_handles(content: &str) -> Vec<String> {
    // Lenient: a coding request often holds a `<` (`Option<T>`) that opens no tag.
    let parsed = ParsedXmlText::parse_lenient(content);

    // Code spans can run across tags, so the text is read as one run, with a
    // tag between two pieces of text keeping them apart.
    let mut pieces: Vec<&str> = Vec::new();
    for segment in &parsed.0 {
        match segment {
            TextSegment::Plain(text) => pieces.push(text),
            TextSegment::Xml(_) => pieces.push(" "),
        }
    }
    let text = pieces.concat();
    let unquoted = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('>'))
        .collect::<Vec<_>>()
        .join("\n");

    // Splitting on backticks leaves text outside code at even positions,
    // for inline code and fenced blocks alike.
    unquoted
        .split('`')
        .step_by(2)
        .flat_map(handles_in_prose)
        .map(str::to_owned)
        .collect()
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
