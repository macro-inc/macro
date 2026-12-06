//! Plain-text projections of stored messages, used only to verify translation requests.
//! Mentions and code stay in the projection: request blocks replace them with
//! placeholders, and each text run between placeholders is matched separately.
use pulldown_cmark::{Event, Options, Parser};

/// Markdown display text, with inline HTML (such as mention tags) reduced to its text.
pub fn markdown_text(source: &str) -> String {
    let mut output = String::new();
    for event in Parser::new_ext(source, Options::all()) {
        match event {
            Event::Text(text) | Event::Code(text) => output.push_str(&text),
            Event::Html(html) | Event::InlineHtml(html) => output.push_str(&html_text(&html)),
            Event::SoftBreak | Event::HardBreak => output.push('\n'),
            _ => {}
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
