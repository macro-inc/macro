//! Plain-text projections of stored messages, used only to verify translation requests.
//! Mentions and code may stay in the projection: request blocks replace them with
//! placeholders, and each text run between placeholders is matched separately.
use mention_utils::parse::{ParsedXmlText, TextSegment, XmlTag};
use pulldown_cmark::{Event, Options, Parser};

/// Markdown display text. Composer links (`<m-link>`) become their label, which
/// the client translates in place; other mention tags are omitted.
pub fn markdown_text(source: &str) -> String {
    // The extensions the app's Markdown import renders; smart punctuation,
    // math and footnotes would change the visible text.
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut output = String::new();
    for event in Parser::new_ext(&link_labels(source), options) {
        match event {
            Event::Text(text) | Event::Code(text) => output.push_str(&text),
            Event::Html(html) | Event::InlineHtml(html) => output.push_str(&html_text(&html)),
            Event::SoftBreak | Event::HardBreak => output.push('\n'),
            _ => {}
        }
    }
    output
}

fn link_labels(source: &str) -> String {
    let mut output = String::new();
    for segment in ParsedXmlText::parse_lenient(source).0 {
        match segment {
            TextSegment::Plain(text) => output.push_str(text),
            // Escaped so the label is not parsed as Markdown again.
            TextSegment::Xml(XmlTag::Link(link)) => {
                for value in link.text.chars() {
                    if value.is_ascii_punctuation() {
                        output.push('\\');
                    }
                    output.push(value);
                }
            }
            TextSegment::Xml(_) => {}
        }
    }
    output
}

/// Stored HTML's text; empty when the parse was clipped.
pub fn html_text(source: &str) -> String {
    let document = email_utils::bounded_html::parse_document(source);
    if document.clipped {
        return String::new();
    }
    document.html.root_element().text().collect()
}
