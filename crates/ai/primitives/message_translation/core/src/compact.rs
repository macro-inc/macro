//! The provider wire format: a validated request block with everything a
//! translator need not see taken out, and the step that puts it back.
//!
//! Text, formatting tags, `<a i='N'>label</a>` for links and empty
//! `<x i='N'/>` placeholders, with no other attribute. Client keys, `span[k]`
//! atoms (mentions, code, line breaks, excluded email parts) and URLs in text
//! become indexed placeholders; whitespace runs collapse (line breaks stay,
//! since plain-text email renders them); formatting wrappers with no text or
//! nested in the same tag drop. Restoring goes by index, never by order, so a
//! translation may reorder words, but each placeholder stays in its link.
use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::{tag, tag_no_case},
    character::complete::digit1,
    combinator::opt,
};
use scraper::Node;

use super::validation::parse;

/// What one index restores.
#[derive(Debug, PartialEq)]
enum Slot {
    /// A placeholder: the original atom or URL text, and its enclosing link's index.
    Placeholder(String, Option<usize>),
    /// A link's opening tag.
    Link(String),
}

/// A block in the provider wire format, with what restores it.
#[derive(Debug)]
pub(crate) struct Compacted {
    /// Compact inline HTML sent to the translator.
    pub html: String,
    /// False when no letter is left outside URLs and placeholders.
    pub has_letters: bool,
    slots: Vec<Slot>,
    link: Option<usize>,
}

/// Compact a block that already passed `source_contains`.
pub(crate) fn compact(block: &str) -> Option<Compacted> {
    let html = parse(block)?;
    let mut compacted = Compacted {
        html: String::new(),
        has_letters: false,
        slots: Vec::new(),
        link: None,
    };
    let mut open = Vec::new();
    for child in html.root_element().children() {
        compacted.node(child, &mut open);
    }
    Some(compacted)
}

impl Compacted {
    fn node(&mut self, node: ego_tree::NodeRef<'_, Node>, open: &mut Vec<String>) {
        match node.value() {
            Node::Text(text) => self.text(text),
            Node::Element(element) => {
                let key = element.attr("k").unwrap_or_default();
                match element.name() {
                    "span" => self.placeholder(format!("<span k=\"{key}\"></span>")),
                    "a" => {
                        let index = self.slots.len();
                        self.slots.push(Slot::Link(format!("<a k=\"{key}\">")));
                        self.html.push_str(&format!("<a i='{index}'>"));
                        let outer = self.link.replace(index);
                        for child in node.children() {
                            self.node(child, open);
                        }
                        self.link = outer;
                        self.html.push_str("</a>");
                    }
                    name => {
                        let name = name.to_owned();
                        if open.contains(&name) {
                            for child in node.children() {
                                self.node(child, open);
                            }
                            return;
                        }
                        let start = self.html.len();
                        open.push(name.clone());
                        for child in node.children() {
                            self.node(child, open);
                        }
                        open.pop();
                        let inner = &self.html[start..];
                        // Formatting on nothing or on spaces alone carries nothing.
                        if inner.contains('<') || !inner.trim().is_empty() {
                            let inner = self.html.split_off(start);
                            self.html.push_str(&format!("<{name}>{inner}</{name}>"));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn placeholder(&mut self, original: String) {
        let index = self.slots.len();
        self.slots.push(Slot::Placeholder(original, self.link));
        self.html.push_str(&format!("<x i='{index}'/>"));
    }

    /// Collapse ASCII whitespace runs to their line breaks, or else one space,
    /// and lift URLs out as placeholders.
    fn text(&mut self, text: &str) {
        let mut collapsed = String::with_capacity(text.len());
        let mut run = None;
        for value in text.chars().chain(std::iter::once('\0')) {
            if value.is_ascii_whitespace() {
                let breaks = run.get_or_insert(0_usize);
                *breaks += usize::from(value == '\n');
                continue;
            }
            match run.take() {
                Some(0)
                    if !(collapsed.ends_with(' ')
                        || collapsed.is_empty() && self.html.ends_with(' ')) =>
                {
                    collapsed.push(' ');
                }
                Some(breaks) => collapsed.extend(std::iter::repeat_n('\n', breaks)),
                None => {}
            }
            if value != '\0' {
                collapsed.push(value);
            }
        }
        for (url, part) in url_split(&collapsed) {
            if url {
                self.placeholder(escape(part));
            } else {
                self.has_letters |= part.chars().any(char::is_alphabetic);
                self.html.push_str(&escape(part));
            }
        }
    }

    /// Put the originals back into a reply. `None` unless every index appears
    /// exactly once in its own kind of element, each placeholder in its link.
    pub(crate) fn restore(&self, reply: &str) -> Option<String> {
        let mut used = vec![false; self.slots.len()];
        let mut links = Vec::new();
        let mut output = String::with_capacity(reply.len() * 2);
        let mut rest = reply;
        while !rest.is_empty() {
            if let Ok((next, token)) = token(rest) {
                let restored = match token {
                    // Source blocks never nest links, so neither may a reply.
                    Token::Close => {
                        links.pop()?;
                        "</a>"
                    }
                    Token::Link(index) | Token::Placeholder(index) => {
                        if std::mem::replace(used.get_mut(index)?, true) {
                            return None;
                        }
                        match (self.slots.get(index)?, token) {
                            (Slot::Link(open), Token::Link(_)) if links.is_empty() => {
                                links.push(index);
                                open.as_str()
                            }
                            (Slot::Placeholder(original, link), Token::Placeholder(_))
                                if *link == links.last().copied() =>
                            {
                                original.as_str()
                            }
                            _ => return None,
                        }
                    }
                };
                output.push_str(restored);
                rest = next;
            } else if stray_link(rest) {
                // Any other spelling of a link tag would parse differently
                // from what the checks above tracked.
                return None;
            } else {
                let length = rest.chars().next().map_or(1, char::len_utf8);
                output.push_str(&rest[..length]);
                rest = &rest[length..];
            }
        }
        (links.is_empty() && used.iter().all(|used| *used)).then_some(output)
    }
}

/// An element in a reply that restoring maps or tracks.
#[derive(Clone, Copy)]
enum Token {
    Placeholder(usize),
    Link(usize),
    Close,
}

/// `<x i='N'/>`, `<x i='N'></x>`, `<a i='N'>` (either quote) or `</a>`.
fn token(input: &str) -> IResult<&str, Token> {
    if let Ok((rest, _)) = tag::<_, _, nom::error::Error<&str>>("</a>").parse(input) {
        return Ok((rest, Token::Close));
    }
    let quoted = || {
        alt(((tag("'"), digit1, tag("'")), (tag("\""), digit1, tag("\""))))
            .map(|(_, index, _)| index)
    };
    let placeholder = (
        tag("<x i="),
        quoted(),
        opt(tag(" ")),
        alt((tag("/>"), tag("></x>"))),
    )
        .map(|(_, index, _, _)| (false, index));
    let link = (tag("<a i="), quoted(), tag(">")).map(|(_, index, _)| (true, index));
    let (rest, (link, index)) = alt((placeholder, link)).parse(input)?;
    match index.parse::<usize>() {
        Ok(index) if link => Ok((rest, Token::Link(index))),
        Ok(index) => Ok((rest, Token::Placeholder(index))),
        Err(_) => Err(nom::Err::Error(nom::error::Error::new(
            input,
            nom::error::ErrorKind::Digit,
        ))),
    }
}

/// A link tag in any spelling: `<a`, `</a`, either case, then no name character.
fn stray_link(input: &str) -> bool {
    alt((
        tag_no_case::<_, _, nom::error::Error<&str>>("</a"),
        tag_no_case("<a"),
    ))
    .parse(input)
    .is_ok_and(|(rest, _)| {
        !rest
            .chars()
            .next()
            .is_some_and(|value| value.is_ascii_alphanumeric() || value == '-')
    })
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
fn url_split(text: &str) -> Vec<(bool, &str)> {
    let mut parts = Vec::new();
    let mut plain = 0;
    let mut position = 0;
    while position < text.len() {
        let word_end = text[position..]
            .find(|value: char| value.is_ascii_whitespace())
            .map_or(text.len(), |offset| position + offset);
        let start = text[position..word_end]
            .find(|value: char| !matches!(value, '(' | '[' | '<' | '"' | '\''))
            .map_or(word_end, |offset| position + offset);
        let run = text[start..word_end]
            .find(|value: char| {
                !value.is_ascii_graphic() || matches!(value, '<' | '>' | '"' | '\'' | '`')
            })
            .map_or(word_end, |offset| start + offset);
        let end = text[start..run]
            .trim_end_matches(|value: char| ".,;:!?)]>\"'".contains(value))
            .len()
            + start;
        if start < end && url_start(&text[start..end]).is_ok_and(|(rest, _)| !rest.is_empty()) {
            if plain < start {
                parts.push((false, &text[plain..start]));
            }
            parts.push((true, &text[start..end]));
            plain = end;
        }
        position = text[word_end..]
            .find(|value: char| !value.is_ascii_whitespace())
            .map_or(text.len(), |offset| word_end + offset);
    }
    if plain < text.len() {
        parts.push((false, &text[plain..]));
    }
    parts
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
