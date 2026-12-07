//! Channel (and Macro-authored email) Markdown: placeholders out, a reply
//! checked against the original blocks, placeholders back in.
//!
//! Mentions, code, images, inline HTML, URLs and link destinations become `<xN/>`;
//! link labels stay translatable. In email Markdown, quoted history and the
//! `--` signature do too. Parts split at top-level block boundaries.
use std::ops::Range;

use mention_utils::parse::{ParsedXmlText, TextSegment};
use nom::{
    Parser as _,
    bytes::complete::{tag, tag_no_case, take_till},
    combinator::{recognize, verify},
};
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

use super::text::{Token, has_letters, links, slice, tokens};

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
    blocks: Vec<Option<Tag<'static>>>,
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

/// Whether `text` opens an `<m-…>` tag, which the client's import reads.
fn opens_tag(text: &str) -> bool {
    tag_no_case::<_, _, nom::error::Error<&str>>("<m-")
        .parse(text)
        .is_ok()
}

/// The length of a self-closing `<m-…/>` tag at the start of `text`, which the
/// client's import (it reads only paired tags) leaves as text.
fn self_closing_tag(text: &str) -> Option<usize> {
    verify(
        recognize::<_, nom::error::Error<&str>, _>((
            tag_no_case("<m-"),
            take_till(|value| value == '<' || value == '>'),
            tag(">"),
        )),
        |tag: &str| tag.ends_with("/>"),
    )
    .parse(text)
    .ok()
    .map(|(_, tag)| tag.len())
}

/// Byte ranges of the message's mention tags. `mention_utils` keeps the rest
/// of the text after a tag it cannot parse: past a self-closing one, parsing
/// starts again; from any other, the rest is protected whole.
fn mention_ranges(source: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut base = 0;
    'parse: while base < source.len() {
        let text = slice(source, base..);
        let mut position = 0;
        for segment in ParsedXmlText::parse_lenient(text).0 {
            if let TextSegment::Plain(plain) = segment {
                // Plain segments borrow from `text`; what lies between them is a tag.
                let start = (plain.as_ptr() as usize).saturating_sub(text.as_ptr() as usize);
                if start > position {
                    ranges.push(base + position..base + start);
                }
                if opens_tag(plain) {
                    match self_closing_tag(plain) {
                        Some(length) => {
                            ranges.push(base + start..base + start + length);
                            base += start + length;
                            continue 'parse;
                        }
                        None => {
                            ranges.push(base + start..source.len());
                            break 'parse;
                        }
                    }
                }
                position = start + plain.len();
            }
        }
        if position < text.len() {
            ranges.push(base + position..source.len());
        }
        break;
    }
    ranges
}

/// Placeholder ranges in `source`, outermost first, never overlapping.
fn protected_ranges(source: &str, email: bool) -> Vec<Range<usize>> {
    let mut ranges = mention_ranges(source);
    // Text that already reads as a placeholder is protected, so it is never taken for one.
    let mut offset = 0;
    for token in tokens(source) {
        match token {
            Token::Text(text) => offset += text.len(),
            Token::Placeholder(_, raw) => {
                ranges.push(offset..offset + raw.len());
                offset += raw.len();
            }
        }
    }
    if email && let Some(start) = signature_start(source) {
        ranges.push(start..source.len());
    }
    // An inline link's range and the end of its label so far.
    let mut link: Option<(Range<usize>, usize)> = None;
    for (event, range) in Parser::new_ext(source, options()).into_offset_iter() {
        if let Some((_, label)) = link.as_mut()
            && !matches!(event, Event::End(TagEnd::Link))
        {
            *label = (*label).max(range.end);
        }
        match event {
            Event::Start(Tag::Link {
                link_type: LinkType::Inline,
                ..
            }) => link = Some((range.clone(), range.start + 1)),
            Event::Start(
                Tag::Link {
                    link_type: LinkType::Autolink | LinkType::Email,
                    ..
                }
                | Tag::Image { .. }
                | Tag::CodeBlock(_),
            )
            | Event::Code(_)
            | Event::InlineHtml(_) => ranges.push(range),
            Event::Start(Tag::BlockQuote(_)) if email => ranges.push(range),
            // `[label](destination "title")`: everything after the label's `]`.
            Event::End(TagEnd::Link) => {
                if let Some((outer, label)) = link.take()
                    && slice(source, label..).starts_with(']')
                {
                    ranges.push(label + 1..outer.end);
                }
            }
            Event::Text(_) | Event::Html(_) => {
                let mut offset = range.start;
                for (link, run) in links(slice(source, range)) {
                    if link {
                        ranges.push(offset..offset + run.len());
                    }
                    offset += run.len();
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

/// The block elements of `text` in order (`None` for a thematic break).
fn blocks(text: &str) -> Vec<Option<Tag<'static>>> {
    Parser::new_ext(text, options())
        .filter_map(|event| match event {
            Event::Start(
                tag @ (Tag::Paragraph
                | Tag::Heading { .. }
                | Tag::BlockQuote(_)
                | Tag::CodeBlock(_)
                | Tag::HtmlBlock
                | Tag::List(_)
                | Tag::Item
                | Tag::Table(_)
                | Tag::TableHead
                | Tag::TableRow),
            ) => Some(Some(tag.into_static())),
            Event::Rule => Some(None),
            _ => None,
        })
        .collect()
}

/// Top-level block ranges of `text`.
fn top_level_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let mut depth = 0_usize;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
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

/// The placeholders of `text`, sorted.
fn placeholders(text: &str) -> Vec<usize> {
    let mut found: Vec<usize> = tokens(text)
        .into_iter()
        .filter_map(|token| match token {
            Token::Placeholder(index, _) => Some(index),
            Token::Text(_) => None,
        })
        .collect();
    found.sort_unstable();
    found
}

/// Model text made inert where it could add markup: every original mention,
/// link and image is a placeholder, so any here is invented. Parsed mention
/// tags are dropped and any other `<m-` loses its `<`; links keep their text
/// with `.`, `:` and `@` escaped, so neither CommonMark nor the client links
/// them; `](` and `![` are escaped (the client's import reads them before
/// unescaping).
fn clean(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for segment in ParsedXmlText::parse_lenient(text).0 {
        if let TextSegment::Plain(run) = segment {
            plain.push_str(run);
        }
    }
    // Until stable: dropping one `<` of `<<m-` leaves another opener.
    let mut inert = plain;
    loop {
        let mut next = String::with_capacity(inert.len());
        for (index, value) in inert.char_indices() {
            if !(value == '<' && opens_tag(slice(&inert, index..))) {
                next.push(value);
            }
        }
        if next.len() == inert.len() {
            break;
        }
        inert = next;
    }
    links(&inert)
        .into_iter()
        .map(|(link, run)| {
            if link {
                run.replace('.', "\\.")
                    .replace(':', "\\:")
                    .replace('@', "\\@")
            } else {
                run.to_owned()
            }
        })
        .collect::<String>()
        .replace("](", "]\\(")
        .replace("![", "!\\[")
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
        parts.push(Part {
            has_letters: tokens(&text).iter().any(|token| match token {
                Token::Text(text) => has_letters(text),
                Token::Placeholder(..) => false,
            }),
            placeholders: placeholders(&text),
            blocks: Vec::new(),
            payload: text,
        });
        position = group.end;
    }
    gaps.push(slice(&payload, position..).to_owned());
    let mut prepared = Prepared {
        parts: Vec::new(),
        gaps,
        originals,
    };
    for part in &mut parts {
        part.blocks = blocks(&prepared.restore(&part.payload, false).unwrap_or_default());
    }
    prepared.parts = parts;
    prepared
}

impl Prepared {
    /// `text` with its placeholders restored; model text is cleaned first.
    fn restore(&self, text: &str, model: bool) -> Option<String> {
        let mut output = String::with_capacity(text.len());
        for token in tokens(text) {
            match token {
                Token::Text(run) if model => output.push_str(&clean(run)),
                Token::Text(run) => output.push_str(run),
                Token::Placeholder(index, _) => output.push_str(self.originals.get(index)?),
            }
        }
        Some(output)
    }

    /// The translated part with placeholders restored, when it keeps every
    /// placeholder exactly once and, restored, the original blocks.
    pub(crate) fn check(&self, part: usize, reply: &str) -> Option<String> {
        let part = self.parts.get(part)?;
        if placeholders(reply) != part.placeholders {
            return None;
        }
        let restored = self.restore(reply, true)?;
        (blocks(&restored) == part.blocks).then_some(restored)
    }

    /// The message with each part replaced by its checked translation, or its
    /// original where `None`.
    pub(crate) fn rebuild(&self, translations: &[Option<String>]) -> Option<String> {
        let mut output = String::new();
        for (index, part) in self.parts.iter().enumerate() {
            output.push_str(&self.restore(self.gaps.get(index)?, false)?);
            match translations.get(index).and_then(Option::as_ref) {
                Some(translation) => output.push_str(translation),
                None => output.push_str(&self.restore(&part.payload, false)?),
            }
        }
        output.push_str(&self.restore(self.gaps.last()?, false)?);
        Some(output)
    }
}
