//! Checks for keyed inline HTML blocks: stored-source membership and model output shape.
use std::collections::HashMap;

use scraper::{ElementRef, Html, Node};

/// Each keyed element: its tag, nearest keyed link ancestor and whether it has content.
type KeyTree = HashMap<String, (String, Option<String>, bool)>;

const MAX_KEY_DIGITS: usize = 12;

pub(crate) fn parse(html: &str) -> Option<Html> {
    let fragment = email_utils::bounded_html::parse_fragment(html);
    (!fragment.clipped).then_some(fragment.html)
}

fn is_atom(element: ElementRef<'_>) -> bool {
    element.value().name() == "span" && element.value().attr("k").is_some()
}

/// Collapse layout whitespace without changing words or punctuation.
pub fn normalized_text(text: &str) -> String {
    text.split(|value: char| value.is_whitespace() || value == '\u{feff}')
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Keys are short decimal ids (Lexical node keys or email indexes), never text.
fn is_key(value: &str) -> bool {
    (1..=MAX_KEY_DIGITS).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// Text, attribute-free formatting tags, empty `span k` and `a k` only, so no comment or attribute
/// carries text past the stored-source check.
fn is_wire_format(html: &Html) -> bool {
    html.root_element()
        .descendants()
        .skip(1)
        .all(|node| match node.value() {
            Node::Text(_) => true,
            Node::Element(element) => {
                let keyed = element.attrs().count() == 1 && element.attr("k").is_some_and(is_key);
                match element.name() {
                    "b" | "strong" | "i" | "em" | "s" | "del" | "strike" | "u" => {
                        element.attrs().next().is_none()
                    }
                    "span" => keyed && !node.has_children(),
                    "a" => keyed,
                    _ => false,
                }
            }
            _ => false,
        })
}

/// A link label with visible text or a placeholder.
fn has_content(element: ElementRef<'_>) -> bool {
    element.text().any(|text| !text.trim().is_empty())
        || element
            .descendants()
            .filter_map(ElementRef::wrap)
            .any(is_atom)
}

/// `None` when a key repeats.
fn key_tree(html: &Html) -> Option<KeyTree> {
    let mut keys = KeyTree::new();
    for element in html
        .root_element()
        .descendants()
        .filter_map(ElementRef::wrap)
    {
        let Some(key) = element.value().attr("k") else {
            continue;
        };
        let link = element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|parent| parent.value().name() == "a")
            .and_then(|parent| parent.value().attr("k"))
            .map(str::to_owned);
        let shape = (
            element.value().name().to_owned(),
            link,
            has_content(element),
        );
        if keys.insert(key.to_owned(), shape).is_some() {
            return None;
        }
    }
    Some(keys)
}

/// Text between placeholders, so prose is never joined across an omitted mention or code span.
fn text_runs(html: &Html) -> Vec<String> {
    let mut runs = Vec::new();
    let mut current = String::new();
    for node in html.root_element().descendants() {
        match node.value() {
            Node::Text(text) => current.push_str(text),
            Node::Element(_) if ElementRef::wrap(node).is_some_and(is_atom) => {
                runs.push(std::mem::take(&mut current));
            }
            _ => {}
        }
    }
    runs.push(current);
    runs.iter()
        .map(|run| normalized_text(run))
        .filter(|run| !run.is_empty())
        .collect()
}

/// A request block is valid when it is in the wire format, its keys are unique and
/// its text runs occur, in order, in one stored source, so the endpoint never
/// translates arbitrary text.
pub fn source_contains(block: &str, sources: &[String]) -> bool {
    let Some(html) = parse(block) else {
        return false;
    };
    let runs = text_runs(&html);
    if runs.is_empty() || !is_wire_format(&html) || key_tree(&html).is_none() {
        return false;
    }
    sources.iter().any(|source| {
        let mut remaining = source.as_str();
        runs.iter().all(|run| match remaining.find(run.as_str()) {
            Some(index) => {
                remaining = &remaining[index + run.len()..];
                true
            }
            None => false,
        })
    })
}

/// Model output keeps every key exactly once, adds none, and keeps each link's
/// children and keyed descendants. The client rebuilds the markup itself.
pub fn valid_translation(block: &str, translation: &str) -> bool {
    let (Some(input), Some(output)) = (parse(block), parse(translation)) else {
        return false;
    };
    let input_keys = key_tree(&input);
    input_keys.is_some() && input_keys == key_tree(&output)
}
