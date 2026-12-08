//! An event description as the HTML body Outlook stores.
use std::borrow::Cow;

/// Tags a description holds only when it was written as HTML, as the web
/// app's description sanitizer counts them, and Google's `html-blob` wrapper:
/// plain text legitimately holds angle brackets, such as `<bob@example.com>`
/// or `<TBD>`.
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
    "html-blob",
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
    let mut raw_text = false;
    for tag in tags(description) {
        let text = &description[text_from..tag.start];
        let before_line_tag = tag.is_one_of(LINE_TAGS);
        if raw_text {
            body.push_str(text);
        } else {
            push_text(&mut body, text, after_line_tag, before_line_tag);
        }
        body.push_str(&description[tag.start..tag.end]);
        text_from = tag.end;
        after_line_tag = before_line_tag;
        raw_text = tag.opens_raw_text();
    }
    let text = &description[text_from..];
    if raw_text {
        body.push_str(text);
    } else {
        push_text(&mut body, text, after_line_tag, false);
    }
    Cow::Owned(body)
}

/// Elements whose contents are source, not markup or text.
const RAW_TEXT_TAGS: &[&str] = &["script", "style"];

struct Tag<'a> {
    start: usize,
    end: usize,
    name: &'a str,
    closing: bool,
}

impl Tag<'_> {
    fn is_one_of(&self, names: &[&str]) -> bool {
        names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(self.name))
    }

    fn opens_raw_text(&self) -> bool {
        !self.closing && self.is_one_of(RAW_TEXT_TAGS)
    }
}

/// Every tag and comment in `html`, in order; a comment's name is `!--`. The
/// contents of a script or style are skipped, as HTML reads them: the tag
/// after one that opens is the one that closes it.
fn tags(html: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut from = 0;
    let mut raw: Option<&str> = None;
    std::iter::from_fn(move || {
        if let Some(name) = raw.take() {
            from = closing_tag(html, from, name).unwrap_or(html.len());
        }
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
                    closing: false,
                });
            }
            let named = rest.strip_prefix('/').unwrap_or(rest);
            let length = named
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .unwrap_or(named.len());
            let is_tag = named.starts_with(|c: char| c.is_ascii_alphabetic())
                && named[length..]
                    .starts_with(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>');
            if !is_tag {
                from = start + 1;
                continue;
            }
            let end = tag_end(html, html.len() - named.len() + length);
            from = end;
            let tag = Tag {
                start,
                end,
                name: &named[..length],
                closing: rest.starts_with('/'),
            };
            if tag.opens_raw_text() {
                raw = Some(tag.name);
            }
            return Some(tag);
        }
    })
}

/// Where the tag closing a `name` element starts, at or after `from`.
fn closing_tag(html: &str, from: usize, name: &str) -> Option<usize> {
    html[from..]
        .match_indices("</")
        .map(|(at, _)| from + at)
        .find(|&at| {
            let after = at + 2 + name.len();
            html.get(at + 2..after)
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name))
                && html[after..]
                    .chars()
                    .next()
                    .is_none_or(|c| c.is_ascii_whitespace() || c == '/' || c == '>')
        })
}

/// Just past the `>` that ends a tag whose name ends at `from`, skipping a
/// `>` inside a quoted attribute value; the end of `html` if none does.
fn tag_end(html: &str, from: usize) -> usize {
    let mut quote = None;
    let mut after_equals = false;
    for (at, c) in html[from..].char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '>' => return from + at + 1,
            None if after_equals && (c == '"' || c == '\'') => quote = Some(c),
            None => {}
        }
        if !c.is_ascii_whitespace() {
            after_equals = quote.is_none() && c == '=';
        }
    }
    html.len()
}

/// Push a run of text from between two tags, its line breaks as `<br>`,
/// except the blank space next to a tag that already breaks the line. An
/// angle bracket that opens no tag is text.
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
    body.push_str(&break_lines(&text[start..end].replace('<', "&lt;")));
    body.push_str(&text[end..]);
}

fn break_lines(text: &str) -> String {
    text.replace("\r\n", "<br>").replace(['\r', '\n'], "<br>")
}

#[cfg(test)]
mod test;
