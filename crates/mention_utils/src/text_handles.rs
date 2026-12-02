//! `@handle` written as plain text in Macro Markdown, the way people address
//! someone in Slack or GitHub without picking a mention chip.

use crate::parse::{ParsedXmlText, TextSegment};
use nom::{IResult, Parser, bytes::complete::take_while1, character::complete::char, sequence::preceded};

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
/// Only text counts: not mention chips or other `<m-*>` tags, and not code
/// (between backticks), where `@build` is a name being shown, not someone
/// being addressed. The `@` must start a word, so an email address
/// (`me@build.test`) names no handle, and the handle must end the word.
#[must_use]
pub fn plain_text_handles(content: &str) -> Vec<String> {
    let Ok(parsed) = ParsedXmlText::parse(content) else {
        return Vec::new();
    };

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

    // Splitting on backticks leaves text outside code at even positions,
    // for inline code and fenced blocks alike.
    text.split('`')
        .step_by(2)
        .flat_map(handles_in_prose)
        .map(str::to_owned)
        .collect()
}

fn handles_in_prose(prose: &str) -> impl Iterator<Item = &str> {
    prose.match_indices('@').filter_map(move |(at, _)| {
        let starts_word = prose[..at]
            .chars()
            .next_back()
            .is_none_or(|before| !is_handle_char(before) && before != '.' && before != '@');
        if !starts_word {
            return None;
        }
        let (rest, name) = handle(&prose[at..]).ok()?;
        let ends_word = rest
            .chars()
            .next()
            .is_none_or(|after| after != '@' && !(after == '.' && rest[1..].starts_with(is_handle_char)));
        ends_word.then_some(name)
    })
}
