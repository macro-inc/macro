use std::collections::{HashMap, HashSet};

use scraper::{ElementRef, Node};

/// Normalize layout whitespace, without changing any words or punctuation.
pub fn normalized_text(text: &str) -> String {
    text.split(|value: char| value.is_whitespace() || value == '\u{feff}')
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyKind {
    Block,
    Link,
    Atom,
}

struct KeyInfo {
    kind: KeyKind,
    parent_link: Option<String>,
}

struct ParsedBlock {
    key: String,
    keys: HashMap<String, KeyInfo>,
    // Every run is checked separately: joining across an atom would invent adjacency.
    runs: Vec<String>,
    has_text: bool,
}

fn key_kind(key: &str) -> Option<KeyKind> {
    if !key.is_ascii() || key.len() < 2 {
        return None;
    }
    let (prefix, number) = key.split_at(1);
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    match prefix {
        "b" => Some(KeyKind::Block),
        "l" => Some(KeyKind::Link),
        "a" => Some(KeyKind::Atom),
        _ => None,
    }
}

fn block_root<'a>(fragment: &'a scraper::Html) -> Option<ElementRef<'a>> {
    let mut children = fragment.root_element().children();
    let root = ElementRef::wrap(children.next()?)?;
    if children.next().is_some() || root.value().name() != "p" {
        return None;
    }
    Some(root)
}

fn collect_input(
    element: ElementRef<'_>,
    keys: &mut HashMap<String, KeyInfo>,
    parent_link: Option<&str>,
    runs: &mut Vec<String>,
    current: &mut String,
) -> Option<()> {
    let tag = element.value().name();
    let attrs = element.value().attrs().collect::<Vec<_>>();
    let key = element.value().attr("k");
    let next_parent = match tag {
        "b" | "strong" | "i" | "em" | "s" | "u" if attrs.is_empty() => parent_link,
        "a" if attrs.len() == 1 && key.is_some_and(|key| key_kind(key) == Some(KeyKind::Link)) => {
            let key = key?;
            keys.insert(
                key.to_owned(),
                KeyInfo {
                    kind: KeyKind::Link,
                    parent_link: parent_link.map(str::to_owned),
                },
            )
            .is_none()
            .then_some(())?;
            Some(key)
        }
        "span"
            if attrs.len() == 2
                && key.is_some_and(|key| key_kind(key) == Some(KeyKind::Atom))
                && element.value().attr("translate") == Some("no")
                && element.children().next().is_none() =>
        {
            let key = key?;
            keys.insert(
                key.to_owned(),
                KeyInfo {
                    kind: KeyKind::Atom,
                    parent_link: parent_link.map(str::to_owned),
                },
            )
            .is_none()
            .then_some(())?;
            if !current.is_empty() {
                runs.push(std::mem::take(current));
            }
            return Some(());
        }
        _ => return None,
    };
    for child in element.children() {
        match child.value() {
            Node::Text(text) => current.push_str(text),
            Node::Element(_) => {
                collect_input(ElementRef::wrap(child)?, keys, next_parent, runs, current)?
            }
            _ => return None,
        }
    }
    Some(())
}

fn parse_input(block: &str) -> Option<ParsedBlock> {
    let fragment = email_utils::bounded_html::parse_fragment(block);
    if fragment.clipped {
        return None;
    }
    let root = block_root(&fragment.html)?;
    let attrs = root.value().attrs().collect::<Vec<_>>();
    let key = root.value().attr("k")?;
    if attrs.len() != 1 || key_kind(key) != Some(KeyKind::Block) {
        return None;
    }
    let mut keys = HashMap::new();
    keys.insert(
        key.to_owned(),
        KeyInfo {
            kind: KeyKind::Block,
            parent_link: None,
        },
    );
    let mut runs = Vec::new();
    let mut current = String::new();
    for child in root.children() {
        match child.value() {
            Node::Text(text) => current.push_str(text),
            Node::Element(_) => collect_input(
                ElementRef::wrap(child)?,
                &mut keys,
                None,
                &mut runs,
                &mut current,
            )?,
            _ => return None,
        }
    }
    if !current.is_empty() {
        runs.push(current);
    }
    let has_text = runs.iter().any(|run| !normalized_text(run).is_empty());
    Some(ParsedBlock {
        key: key.to_owned(),
        keys,
        runs,
        has_text,
    })
}

/// Require text on either side of an atom to occur in order in one stored source.
pub fn source_contains(block: &str, sources: &[String]) -> Option<HashSet<String>> {
    let parsed = parse_input(block)?;
    if !parsed.has_text {
        return None;
    }
    sources
        .iter()
        .any(|source| {
            let mut remaining = source.as_str();
            parsed.runs.iter().all(|run| {
                let run = normalized_text(run);
                if run.is_empty() {
                    return true;
                }
                if let Some(index) = remaining.find(&run) {
                    remaining = &remaining[index + run.len()..];
                    true
                } else {
                    false
                }
            })
        })
        .then(|| parsed.keys.into_keys().collect())
}

fn escape_text(text: &str, output: &mut String) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            _ => output.push(character),
        }
    }
}

fn collect_output(
    element: ElementRef<'_>,
    input: &ParsedBlock,
    seen: &mut HashSet<String>,
    parent_link: Option<&str>,
    output: &mut String,
    prose: &mut bool,
    plain: bool,
) -> Option<()> {
    let tag = element.value().name();
    let key = element.value().attr("k");
    let known = key.and_then(|key| input.keys.get(key));
    if key.is_some() && known.is_none() {
        return None;
    }
    if plain && known.is_some() {
        return None;
    }
    let kind = known.map(|info| info.kind);
    if let Some(info) = known
        && (info.parent_link.as_deref() != parent_link || !seen.insert(key?.to_owned()))
    {
        return None;
    }
    let formatting = matches!(tag, "b" | "strong" | "i" | "em" | "s" | "u");
    match kind {
        Some(KeyKind::Atom) if tag == "span" && element.children().next().is_none() => {
            output.push_str("<span k=\"");
            output.push_str(key?);
            output.push_str("\" translate=\"no\"></span>");
            return Some(());
        }
        Some(KeyKind::Link) if tag == "a" && !plain => {}
        Some(_) => return None,
        None => {}
    }
    let keep = !plain && (formatting || kind == Some(KeyKind::Link));
    if keep {
        output.push('<');
        output.push_str(tag);
        if kind == Some(KeyKind::Link) {
            output.push_str(" k=\"");
            output.push_str(key?);
            output.push('"');
        }
        output.push('>');
    }
    let next_parent = if kind == Some(KeyKind::Link) {
        key
    } else {
        parent_link
    };
    for child in element.children() {
        match child.value() {
            Node::Text(text) => {
                *prose |= text.chars().any(|character| !character.is_whitespace());
                escape_text(text, output);
            }
            Node::Element(_) => collect_output(
                ElementRef::wrap(child)?,
                input,
                seen,
                next_parent,
                output,
                prose,
                plain || !keep,
            )?,
            _ => return None,
        }
    }
    if keep {
        output.push_str("</");
        output.push_str(tag);
        output.push('>');
    }
    Some(())
}

/// Return only allow-listed markup and original inline keys, never provider attributes.
pub fn valid_result(block: &str, text: &str) -> Option<String> {
    let input = parse_input(block)?;
    let fragment = email_utils::bounded_html::parse_fragment(text);
    if fragment.clipped {
        return None;
    }
    let root = block_root(&fragment.html)?;
    if root.value().attr("k") != Some(input.key.as_str()) {
        return None;
    }
    let mut output = format!("<p k=\"{}\">", input.key);
    // Split paragraphs retain their separators even if the model trims them.
    let source_text = input.runs.concat();
    let output_text = root.text().collect::<String>();
    if !output_text.starts_with(char::is_whitespace) {
        escape_text(
            &source_text[..source_text.len() - source_text.trim_start().len()],
            &mut output,
        );
    }
    let mut seen = HashSet::new();
    seen.insert(input.key.clone());
    let mut prose = false;
    for child in root.children() {
        match child.value() {
            Node::Text(text) => {
                prose |= text.chars().any(|character| !character.is_whitespace());
                escape_text(text, &mut output);
            }
            Node::Element(_) => collect_output(
                ElementRef::wrap(child)?,
                &input,
                &mut seen,
                None,
                &mut output,
                &mut prose,
                false,
            )?,
            _ => return None,
        }
    }
    if !prose || seen.len() != input.keys.len() {
        return None;
    }
    if !output_text.ends_with(char::is_whitespace) {
        escape_text(&source_text[source_text.trim_end().len()..], &mut output);
    }
    output.push_str("</p>");
    Some(output)
}
