//! An event description as the HTML body Outlook stores.
use std::borrow::Cow;

/// Tags a description holds only when it was written as HTML, as the web
/// app's description sanitizer counts them: plain text legitimately holds
/// angle brackets, such as `<bob@example.com>` or `<TBD>`.
const HTML_TAGS: &[&str] = &[
    "a",
    "abbr",
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "center",
    "cite",
    "code",
    "dd",
    "del",
    "details",
    "div",
    "dl",
    "dt",
    "em",
    "figure",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "ins",
    "li",
    "link",
    "meta",
    "ol",
    "p",
    "pre",
    "s",
    "script",
    "section",
    "small",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "tt",
    "u",
    "ul",
];

/// Tags that start or end a line by themselves, so a line break written next
/// to one only lays out the source.
const LINE_TAGS: &[&str] = &[
    "blockquote",
    "body",
    "br",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "figure",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "html",
    "li",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

/// The body to send Outlook for a description. Outlook reads a body as HTML,
/// where a line break in the text is only a space, while a description keeps
/// Google's reading: its line breaks show, whether it is plain text or plain
/// lines before markup (a booking's text before its Macro call paragraph).
/// A whole HTML document is Exchange's own body coming back through an edit
/// or a booking's relabel, whose line breaks only lay out the source.
pub(super) fn html_body(description: &str) -> Cow<'_, str> {
    if tags(description).any(|tag| tag.is_one_of(&["html", "body"])) {
        return Cow::Borrowed(description);
    }
    if !tags(description).any(|tag| tag.name == "!--" || tag.is_one_of(HTML_TAGS)) {
        return Cow::Owned(break_lines(
            &description.replace('<', "&lt;").replace('>', "&gt;"),
        ));
    }
    let mut body = String::with_capacity(description.len());
    let mut text_from = 0;
    let mut after_line_tag = false;
    for tag in tags(description) {
        let before_line_tag = tag.is_one_of(LINE_TAGS);
        push_text(
            &mut body,
            &description[text_from..tag.start],
            after_line_tag,
            before_line_tag,
        );
        body.push_str(&description[tag.start..tag.end]);
        text_from = tag.end;
        after_line_tag = before_line_tag;
    }
    push_text(&mut body, &description[text_from..], after_line_tag, false);
    Cow::Owned(body)
}

struct Tag<'a> {
    start: usize,
    end: usize,
    name: &'a str,
}

impl Tag<'_> {
    fn is_one_of(&self, names: &[&str]) -> bool {
        names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(self.name))
    }
}

/// Every tag and comment in `html`, in order; a comment's name is `!--`.
fn tags(html: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let start = from + html[from..].find('<')?;
            let rest = &html[start + 1..];
            if rest.starts_with("!--") {
                let end = rest.find("-->").map_or(html.len(), |at| start + 1 + at + 3);
                from = end;
                return Some(Tag {
                    start,
                    end,
                    name: "!--",
                });
            }
            let named = rest.strip_prefix('/').unwrap_or(rest);
            let length = named
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(named.len());
            let is_tag = named.starts_with(|c: char| c.is_ascii_alphabetic())
                && named[length..]
                    .starts_with(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>');
            if !is_tag {
                from = start + 1;
                continue;
            }
            let end = rest.find('>').map_or(html.len(), |at| start + 1 + at + 1);
            from = end;
            return Some(Tag {
                start,
                end,
                name: &named[..length],
            });
        }
    })
}

/// Push a run of text from between two tags, its line breaks as `<br>`,
/// except the blank space next to a tag that already breaks the line.
fn push_text(body: &mut String, text: &str, after_line_tag: bool, before_line_tag: bool) {
    let blank = |c: char| c.is_ascii_whitespace();
    let start = if after_line_tag {
        text.len() - text.trim_start_matches(blank).len()
    } else {
        0
    };
    let end = if before_line_tag {
        text.trim_end_matches(blank).len().max(start)
    } else {
        text.len()
    };
    body.push_str(&text[..start]);
    body.push_str(&break_lines(&text[start..end]));
    body.push_str(&text[end..]);
}

fn break_lines(text: &str) -> String {
    text.replace("\r\n", "<br>").replace(['\r', '\n'], "<br>")
}

#[cfg(test)]
mod test;
