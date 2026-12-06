//! Display-text projections used only to verify translation requests.
use std::ops::Range;

use mention_utils::parse::{ParsedXmlText, TextSegment, XmlTag};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use scraper::ElementRef;

/// Keep visible Markdown text while omitting decorative, dynamically resolved mentions.
/// Code and link labels remain literal; neither is reparsed as Markdown.
pub fn markdown_text(source: &str) -> String {
    let mut protected = Vec::<Range<usize>>::new();
    let mut code_start = None;
    for (event, range) in Parser::new_ext(source, Options::all()).into_offset_iter() {
        match event {
            Event::Code(_) if code_start.is_none() => protected.push(range),
            Event::Start(Tag::CodeBlock(_)) => code_start = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = code_start.take() {
                    protected.push(start..range.end);
                }
            }
            _ => {}
        }
    }
    let mut projected = String::new();
    let mut offset = 0;
    for range in protected {
        project_mentions(&source[offset..range.start], &mut projected);
        projected.push_str(&source[range.clone()]);
        offset = range.end;
    }
    project_mentions(&source[offset..], &mut projected);
    let mut output = String::new();
    let mut image = false;
    for event in Parser::new_ext(&projected, Options::all()) {
        match event {
            Event::Start(Tag::Image { .. }) => image = true,
            Event::End(TagEnd::Image) => image = false,
            Event::Text(text) | Event::Code(text) if !image => output.push_str(&text),
            Event::SoftBreak | Event::HardBreak => output.push('\n'),
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock,
            )
            | Event::Rule => output.push('\n'),
            Event::Html(html) | Event::InlineHtml(html) if !image => {
                output.push_str(&html_text(&html))
            }
            _ => {}
        }
    }
    output
}

fn project_mentions(source: &str, output: &mut String) {
    for segment in ParsedXmlText::parse_lenient(source).0 {
        match segment {
            TextSegment::Plain(text) => output.push_str(text),
            TextSegment::Xml(XmlTag::Link(link)) => {
                for value in link.text.chars() {
                    if value.is_ascii_punctuation() {
                        output.push('\\');
                    }
                    output.push(value);
                }
            }
            TextSegment::Xml(
                XmlTag::Document(_)
                | XmlTag::User(_)
                | XmlTag::Contact(_)
                | XmlTag::Date(_)
                | XmlTag::Group(_)
                | XmlTag::AgentSession(_)
                | XmlTag::PullRequest(_)
                | XmlTag::BookingLink(_),
            ) => {}
        }
    }
}

/// Extract stored HTML text without markup, resources, or hidden preview text.
pub fn html_text(source: &str) -> String {
    let document = email_utils::bounded_html::parse_document(source);
    if document.clipped {
        return String::new();
    }
    let mut output = String::new();
    append_element(
        document.html.root_element(),
        &mut output,
        TextVisibility::default(),
    );
    output
}

#[derive(Clone, Copy, Default)]
struct TextVisibility {
    hidden: bool,
    zero_font: bool,
}

fn append_element(element: ElementRef<'_>, output: &mut String, inherited: TextVisibility) {
    let value = element.value();
    let tag = value.name();
    if matches!(tag, "script" | "style" | "svg" | "math" | "textarea")
        || value.attr("hidden").is_some()
        || value.attr("aria-hidden") == Some("true")
    {
        return;
    }
    let Some(visibility) = style_visibility(value.attr("style").unwrap_or_default(), inherited)
    else {
        return;
    };
    let block = matches!(
        tag,
        "p" | "div"
            | "li"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "td"
            | "th"
            | "blockquote"
            | "section"
            | "article"
            | "figcaption"
            | "dt"
            | "dd"
            | "br"
    );
    if block {
        output.push('\n');
    }
    for child in element.children() {
        if let Some(element) = ElementRef::wrap(child) {
            append_element(element, output, visibility);
        } else if let Some(text) = child.value().as_text()
            && !visibility.hidden
            && !visibility.zero_font
        {
            output.push_str(text);
        }
    }
    if block {
        output.push('\n');
    }
}

fn style_visibility(style: &str, mut inherited: TextVisibility) -> Option<TextVisibility> {
    let style = style.to_ascii_lowercase();
    let declarations = style
        .split(';')
        .filter_map(|declaration| declaration.split_once(':'))
        .collect::<Vec<_>>();
    let property = |name: &str| {
        declarations
            .iter()
            .rev()
            .find(|(key, _)| key.trim() == name)
            .map(|(_, value)| value.trim().trim_end_matches("!important").trim())
    };
    let zero = |value: Option<&str>| {
        value.and_then(|value| {
            value
                .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%')
                .parse::<f64>()
                .ok()
        }) == Some(0.0)
    };
    if property("display") == Some("none")
        || zero(property("opacity"))
        || (zero(property("max-height")) && property("overflow") == Some("hidden"))
    {
        return None;
    }
    match property("visibility") {
        Some("hidden" | "collapse") => inherited.hidden = true,
        Some("visible" | "initial") => inherited.hidden = false,
        _ => {}
    }
    if let Some(size) = property("font-size")
        && !matches!(size, "inherit" | "unset")
    {
        let relative = size.ends_with('%') || (size.ends_with("em") && !size.ends_with("rem"));
        inherited.zero_font = zero(Some(size)) || (relative && inherited.zero_font);
    }
    Some(inherited)
}
