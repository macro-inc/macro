//! Channel (and Macro-authored email) Markdown: placeholders out, translated
//! parts checked against the original block shape, placeholders back in.
//!
//! Mention and link XML tags, code spans and blocks, images, bare URLs and
//! link destinations become `<xN/>`; link labels stay translatable. In email
//! Markdown, quoted history and the `--` signature do too. Parts split at
//! top-level block boundaries.
use std::ops::Range;

use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::tag,
    character::complete::digit1,
    combinator::{opt, recognize},
    sequence::delimited,
};
use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser as Markdown, Tag, TagEnd};

use super::text::{has_letters, slice, url_split};

/// The extensions the app's Markdown import renders.
fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// One part sent to the translator.
#[derive(Debug)]
pub(crate) struct Part {
    /// The payload, with placeholders.
    pub payload: String,
    /// False when nothing outside placeholders has a letter.
    pub has_letters: bool,
    placeholders: Vec<usize>,
    shape: Vec<String>,
    markers: Markers,
}

/// Raw-text markup the client's Markdown import reads before unescaping:
/// `](`, backslash escapes and `<` outside placeholders.
#[derive(Debug, PartialEq, Eq)]
struct Markers {
    links: usize,
    escapes: usize,
    angles: usize,
}

fn markers(text: &str) -> Markers {
    let plain = scan(text, |_| Some(" ".to_owned()))
        .map(|(_, plain)| plain)
        .unwrap_or_default();
    let escapes = plain
        .match_indices('\\')
        .filter(|(index, _)| {
            slice(&plain, index + 1..)
                .chars()
                .next()
                .is_some_and(|next| next.is_ascii_punctuation())
        })
        .count();
    Markers {
        links: plain.matches("](").count(),
        escapes,
        angles: plain.matches('<').count(),
    }
}

/// A prepared Markdown message.
#[derive(Debug)]
pub(crate) struct Prepared {
    /// Parts in order.
    pub parts: Vec<Part>,
    /// Text before the first part, between parts and after the last.
    gaps: Vec<String>,
    originals: Vec<String>,
}

/// Placeholder ranges in `source`, outermost first, never overlapping.
fn protected_ranges(source: &str, email: bool) -> Vec<Range<usize>> {
    let mut ranges = literal_placeholders(source);
    if email && let Some(start) = signature_start(source) {
        ranges.push(start..source.len());
    }
    let mut mention: Option<usize> = None;
    let mut link: Option<(Range<usize>, usize)> = None;
    for (event, range) in Markdown::new_ext(source, options()).into_offset_iter() {
        if let Some((_, inner)) = link.as_mut()
            && !matches!(event, Event::End(TagEnd::Link))
        {
            *inner = (*inner).max(range.end);
        }
        match event {
            Event::Code(_) => ranges.push(range),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_) | CodeBlockKind::Indented))
            | Event::Start(Tag::Image { .. }) => ranges.push(range),
            Event::Start(Tag::BlockQuote(_)) if email => ranges.push(range),
            Event::Start(Tag::Link { link_type, .. }) => match link_type {
                LinkType::Autolink | LinkType::Email => ranges.push(range),
                LinkType::Inline => link = Some((range.clone(), range.start + 1)),
                _ => {}
            },
            Event::End(TagEnd::Link) => {
                // `[label](destination "title")`: the destination and title
                // become one placeholder, the label stays.
                if let Some((outer, inner)) = link.take()
                    && slice(source, ..outer.end).ends_with(')')
                    && let Some(open) = slice(source, inner..outer.end).find("](")
                {
                    let start = inner + open + 2;
                    if start < outer.end - 1 {
                        ranges.push(start..outer.end - 1);
                    }
                }
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                let lower = html.trim_start().to_ascii_lowercase();
                // Markup that reads as a placeholder is protected, so it cannot
                // be taken for one.
                if placeholder(&lower).is_ok() || lower.starts_with("</x") {
                    ranges.push(range);
                } else if lower.starts_with("</m-") {
                    if let Some(start) = mention.take() {
                        ranges.push(start..range.end);
                    }
                } else if lower.starts_with("<m-") {
                    if lower.trim_end().ends_with("/>") {
                        ranges.push(range);
                    } else if mention.is_none() {
                        mention = Some(range.start);
                    }
                }
            }
            Event::Text(_) if mention.is_none() => {
                let text = slice(source, range.clone());
                let mut offset = range.start;
                for (url, part) in url_split(text) {
                    if url {
                        ranges.push(offset..offset + part.len());
                    }
                    offset += part.len();
                }
            }
            _ => {}
        }
    }
    // A trailing line break stays in the text, so the blank line after a
    // protected block still separates it from what follows.
    for range in &mut ranges {
        while range.end > range.start && slice(source, ..range.end).ends_with(['\n', '\r']) {
            range.end -= 1;
        }
    }
    ranges.sort_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
    let mut kept: Vec<Range<usize>> = Vec::new();
    for range in ranges {
        if kept.last().is_none_or(|last| range.start >= last.end) && range.start < range.end {
            kept.push(range);
        }
    }
    kept
}

/// Text that already reads as a placeholder, wherever it is (escaped, in HTML
/// blocks), so it is never taken for one.
fn literal_placeholders(source: &str) -> Vec<Range<usize>> {
    source
        .match_indices("<x")
        .filter_map(|(start, _)| {
            let rest = slice(source, start..);
            placeholder(rest)
                .ok()
                .map(|(after, _)| start..start + rest.len() - after.len())
        })
        .collect()
}

/// Where a plain-text signature starts: a line that is `--` or `-- `.
fn signature_start(source: &str) -> Option<usize> {
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        if matches!(line.trim_end_matches(['\r', '\n']), "--" | "-- ") {
            return Some(offset);
        }
        offset += line.len();
    }
    None
}

/// A placeholder token: `<xN/>`, `<xN />` or `<xN></xN>`.
fn placeholder(input: &str) -> IResult<&str, usize> {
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

/// Placeholders in order, and the text with each replaced by `replace`.
fn scan(
    text: &str,
    mut replace: impl FnMut(usize) -> Option<String>,
) -> Option<(Vec<usize>, String)> {
    let mut found = Vec::new();
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Ok((next, index)) = placeholder(rest) {
            found.push(index);
            output.push_str(&replace(index)?);
            rest = next;
        } else {
            let length = rest.chars().next().map_or(1, char::len_utf8);
            output.push_str(slice(rest, ..length));
            rest = slice(rest, length..);
        }
    }
    Some((found, output))
}

/// The block structure a translation must keep. Each block ends with the
/// sorted inline structure it holds (link and image destinations, inline HTML,
/// placeholders, code, URLs): a reply may reorder it within the block, but not
/// add, drop or move any of it.
fn shape(text: &str) -> Vec<String> {
    let mut shape = Vec::new();
    let mut inline: Vec<Vec<String>> = vec![Vec::new()];
    let push = |inline: &mut Vec<Vec<String>>, token: String| {
        if let Some(tokens) = inline.last_mut() {
            tokens.push(token);
        }
    };
    for event in Markdown::new_ext(text, options()) {
        match event {
            Event::Start(tag) => {
                let name = match tag {
                    Tag::Paragraph => "p".to_owned(),
                    Tag::Heading { level, .. } => format!("{level:?}"),
                    Tag::BlockQuote(_) => "quote".to_owned(),
                    Tag::CodeBlock(_) => "code".to_owned(),
                    Tag::HtmlBlock => "html".to_owned(),
                    Tag::List(start) => if start.is_some() { "ol" } else { "ul" }.to_owned(),
                    Tag::Item => "li".to_owned(),
                    Tag::Table(columns) => format!("table{}", columns.len()),
                    Tag::TableHead => "thead".to_owned(),
                    Tag::TableRow => "tr".to_owned(),
                    Tag::TableCell => "td".to_owned(),
                    Tag::Link {
                        link_type,
                        dest_url,
                        ..
                    } => {
                        push(&mut inline, format!("a{link_type:?}:{dest_url}"));
                        continue;
                    }
                    Tag::Image { dest_url, .. } => {
                        push(&mut inline, format!("img:{dest_url}"));
                        continue;
                    }
                    _ => continue,
                };
                shape.push(name);
                inline.push(Vec::new());
            }
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::BlockQuote(_)
                | TagEnd::CodeBlock
                | TagEnd::HtmlBlock
                | TagEnd::List(_)
                | TagEnd::Item
                | TagEnd::Table
                | TagEnd::TableHead
                | TagEnd::TableRow
                | TagEnd::TableCell,
            ) => {
                let mut tokens = inline.pop().unwrap_or_default();
                tokens.sort_unstable();
                shape.push(format!("/{}", tokens.join("\u{1f}")));
            }
            Event::InlineHtml(html) | Event::Html(html) => {
                for token in html_tokens(&html) {
                    push(&mut inline, token);
                }
            }
            Event::Code(code) => push(&mut inline, format!("code:{code}")),
            Event::Text(text) => {
                for (url, part) in url_split(&text) {
                    if url {
                        push(&mut inline, format!("url:{part}"));
                    }
                }
            }
            Event::Rule => shape.push("hr".to_owned()),
            Event::TaskListMarker(_) => shape.push("task".to_owned()),
            _ => {}
        }
    }
    let mut tokens = inline.pop().unwrap_or_default();
    tokens.sort_unstable();
    shape.push(tokens.join("\u{1f}"));
    shape
}

/// The tags in an HTML event, placeholders normalized; the text between them
/// (an HTML block runs on over the following lines) is translatable.
fn html_tokens(html: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        let tail = slice(rest, open..);
        if let Ok((after, index)) = placeholder(tail) {
            tokens.push(format!("x:{index}"));
            rest = after;
            continue;
        }
        let tag = tail
            .chars()
            .nth(1)
            .is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?'));
        match tail.find('>') {
            Some(close) if tag => {
                tokens.push(format!("tag:{}", slice(tail, ..=close)));
                rest = slice(tail, close + 1..);
            }
            _ => rest = slice(tail, 1..),
        }
    }
    tokens
}

/// Top-level block ranges of `text`.
fn top_level_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let mut depth = 0_usize;
    for (event, range) in Markdown::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(_) => {
                if depth == 0 {
                    blocks.push(range);
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            Event::Rule | Event::Html(_) if depth == 0 => blocks.push(range),
            _ => {}
        }
    }
    blocks
}

/// Replace protected ranges with placeholders and split into parts of at most
/// `budget` characters at top-level block boundaries (a larger block goes alone).
pub(crate) fn prepare(source: &str, budget: usize, email: bool) -> Prepared {
    let mut payload = String::with_capacity(source.len());
    let mut originals = Vec::new();
    let mut position = 0;
    for range in protected_ranges(source, email) {
        payload.push_str(slice(source, position..range.start));
        payload.push_str(&format!("<x{}/>", originals.len()));
        originals.push(slice(source, range.clone()).to_owned());
        position = range.end;
    }
    payload.push_str(slice(source, position..));

    let mut groups: Vec<Range<usize>> = Vec::new();
    for block in top_level_blocks(&payload) {
        match groups.last_mut() {
            Some(group)
                if slice(&payload, group.start..block.end).chars().count() <= budget
                    && block.start >= group.end =>
            {
                group.end = block.end;
            }
            _ => groups.push(block),
        }
    }
    let mut gaps = Vec::with_capacity(groups.len() + 1);
    let mut parts = Vec::with_capacity(groups.len());
    let mut position = 0;
    for group in &groups {
        gaps.push(slice(&payload, position..group.start).to_owned());
        let text = slice(&payload, group.clone()).to_owned();
        let placeholders = scan(&text, |_| Some(String::new()))
            .map(|(found, _)| found)
            .unwrap_or_default();
        let letters =
            scan(&text, |_| Some(" ".to_owned())).is_some_and(|(_, plain)| has_letters(&plain));
        parts.push(Part {
            shape: shape(&text),
            markers: markers(&text),
            payload: text,
            has_letters: letters,
            placeholders,
        });
        position = group.end;
    }
    gaps.push(slice(&payload, position..).to_owned());
    Prepared {
        parts,
        gaps,
        originals,
    }
}

impl Prepared {
    fn restore(&self, text: &str) -> Option<(Vec<usize>, String)> {
        scan(text, |index| self.originals.get(index).cloned())
    }

    /// The translated part with placeholders restored, when it keeps every
    /// placeholder exactly once and the original block shape.
    pub(crate) fn check(&self, part: usize, reply: &str) -> Option<String> {
        let part = self.parts.get(part)?;
        let (mut found, restored) = self.restore(reply)?;
        found.sort_unstable();
        let mut expected = part.placeholders.clone();
        expected.sort_unstable();
        (found == expected && shape(reply) == part.shape && markers(reply) == part.markers)
            .then_some(restored)
    }

    /// The message with each part replaced by its checked translation, or its
    /// original where `None`.
    pub(crate) fn rebuild(&self, translations: &[Option<String>]) -> Option<String> {
        let mut output = String::new();
        for (index, part) in self.parts.iter().enumerate() {
            output.push_str(&self.restore(self.gaps.get(index)?)?.1);
            match translations.get(index).and_then(Option::as_ref) {
                Some(translation) => output.push_str(translation),
                None => output.push_str(&self.restore(&part.payload)?.1),
            }
        }
        output.push_str(&self.restore(self.gaps.last()?)?.1);
        Some(output)
    }
}
