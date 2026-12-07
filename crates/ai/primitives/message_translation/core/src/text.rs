//! Text helpers shared by the Markdown and HTML preparation.
use std::sync::LazyLock;

use linkify::LinkFinder;
use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::tag,
    character::complete::digit1,
    combinator::{opt, recognize},
    sequence::delimited,
};

static LINKS: LazyLock<LinkFinder> = LazyLock::new(LinkFinder::new);

/// `text[range]`, or empty for a range that is out of bounds or splits a
/// character; ranges here come from parsers, so that never happens.
pub(crate) fn slice<R: std::slice::SliceIndex<str, Output = str>>(text: &str, range: R) -> &str {
    text.get(range).unwrap_or_default()
}

/// `(is_link, run)` pairs covering `text`: URLs with a scheme and email
/// addresses, as linkify finds them, and the text between.
pub(crate) fn links(text: &str) -> impl Iterator<Item = (bool, &str)> {
    LINKS
        .spans(text)
        .map(|span| (span.kind().is_some(), span.as_str()))
}

/// True when the text has a letter outside links.
pub(crate) fn has_letters(text: &str) -> bool {
    links(text).any(|(link, run)| !link && run.chars().any(char::is_alphabetic))
}

/// Collapse runs of ASCII whitespace to one space.
pub(crate) fn collapse_whitespace(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    let mut space = false;
    for value in text.chars() {
        if value.is_ascii_whitespace() {
            space = true;
        } else {
            if space {
                collapsed.push(' ');
                space = false;
            }
            collapsed.push(value);
        }
    }
    if space {
        collapsed.push(' ');
    }
    collapsed
}

/// A placeholder token: `<xN/>`, `<xN />` or `<xN></xN>`.
pub(crate) fn placeholder(input: &str) -> IResult<&str, usize> {
    let (rest, digits) = alt((
        delimited(tag("<x"), digit1, (opt(tag(" ")), tag("/>"))),
        delimited(
            tag("<x"),
            digit1,
            (tag("></x"), recognize(digit1), tag(">")),
        ),
    ))
    .parse(input)?;
    digits
        .parse()
        .map(|index| (rest, index))
        .map_err(|_| nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Digit)))
}

/// A run of text, or a placeholder's index and its text.
#[derive(Debug, PartialEq)]
pub(crate) enum Token<'a> {
    Text(&'a str),
    Placeholder(usize, &'a str),
}

/// `text` split into text runs and placeholders.
pub(crate) fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = text;
    let mut start = 0;
    while start < rest.len() {
        if let Ok((next, index)) = placeholder(slice(rest, start..)) {
            if start > 0 {
                tokens.push(Token::Text(slice(rest, ..start)));
            }
            let raw = slice(rest, start..rest.len() - next.len());
            tokens.push(Token::Placeholder(index, raw));
            rest = next;
            start = 0;
        } else {
            start += slice(rest, start..)
                .chars()
                .next()
                .map_or(1, char::len_utf8);
        }
    }
    if !rest.is_empty() {
        tokens.push(Token::Text(rest));
    }
    tokens
}
