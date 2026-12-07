//! Text helpers shared by the Markdown and HTML preparation.
use nom::{IResult, Parser, branch::alt, bytes::complete::tag_no_case};

/// Escape text for HTML element content.
/// `text[range]`, or empty for a range that is out of bounds or splits a
/// character; ranges here come from parsers, so that never happens.
pub(crate) fn slice<R: std::slice::SliceIndex<str, Output = str>>(text: &str, range: R) -> &str {
    text.get(range).unwrap_or_default()
}

pub(crate) fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Escape an attribute value for a double-quoted attribute.
pub(crate) fn escape_attribute(value: &str) -> String {
    value.replace('&', "&amp;").replace('"', "&quot;")
}

/// True when the text has a letter outside URLs.
pub(crate) fn has_letters(text: &str) -> bool {
    url_split(text)
        .into_iter()
        .any(|(url, part)| !url && part.chars().any(char::is_alphabetic))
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

fn url_start(input: &str) -> IResult<&str, &str> {
    alt((
        tag_no_case("https://"),
        tag_no_case("http://"),
        tag_no_case("www."),
        tag_no_case("mailto:"),
    ))
    .parse(input)
}

/// Split text into `(is_url, part)` runs. A URL starts a word, after opening
/// punctuation, with a scheme or `www.`, and runs over printable ASCII other
/// than quotes and angle brackets, minus closing punctuation, so text joined
/// to it (as in CJK) stays visible.
pub(crate) fn url_split(text: &str) -> Vec<(bool, &str)> {
    let mut parts = Vec::new();
    let mut plain = 0;
    let mut position = 0;
    while position < text.len() {
        let word_end = slice(text, position..)
            .find(|value: char| value.is_ascii_whitespace())
            .map_or(text.len(), |offset| position + offset);
        let start = slice(text, position..word_end)
            .find(|value: char| !matches!(value, '(' | '[' | '<' | '"' | '\''))
            .map_or(word_end, |offset| position + offset);
        let run = slice(text, start..word_end)
            .find(|value: char| {
                !value.is_ascii_graphic() || matches!(value, '<' | '>' | '"' | '\'' | '`')
            })
            .map_or(word_end, |offset| start + offset);
        let end = slice(text, start..run)
            .trim_end_matches(|value: char| ".,;:!?)]>\"'".contains(value))
            .len()
            + start;
        if start < end && url_start(slice(text, start..end)).is_ok_and(|(rest, _)| !rest.is_empty())
        {
            if plain < start {
                parts.push((false, slice(text, plain..start)));
            }
            parts.push((true, slice(text, start..end)));
            plain = end;
        }
        position = slice(text, word_end..)
            .find(|value: char| !value.is_ascii_whitespace())
            .map_or(text.len(), |offset| word_end + offset);
    }
    if plain < text.len() {
        parts.push((false, slice(text, plain..)));
    }
    parts
}
