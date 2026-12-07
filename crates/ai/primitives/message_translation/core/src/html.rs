//! Email HTML: protected regions and everything without letters become
//! placeholders, the rest is sent as bare tags with an `i` index, and replies
//! are parsed and rebuilt from the original elements, so a reply can change
//! words but never layout.
//!
//! The payload uses `<tag i="N">` for kept elements and `<xN/>` for
//! placeholders. A reply is parsed with an HTML parser in the context of the
//! part's parent; elements map back to originals by `i` (keeping only the
//! original tag and attributes), unknown elements are unwrapped and script-like
//! ones dropped. Its block elements and block placeholders must keep their
//! order and nesting; inline elements and placeholders may move only within
//! their block.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use ego_tree::{NodeId, NodeRef};
use html5ever::{LocalName, QualName, driver::ParseOpts, namespace_url, ns, tendril::TendrilSink};
use nom::Parser;
use scraper::{Html, Node};

use super::service::TranslationError;
use super::text::{collapse_whitespace, escape_attribute, escape_text, has_letters, url_split};

/// Elements that start a block; everything else is inline.
const BLOCK: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "html",
    "li",
    "main",
    "menu",
    "nav",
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
/// Table structure: kept as an empty indexed element when it has no letters,
/// since a parser moves anything else out of a table.
const TABLE: &[&str] = &[
    "caption", "col", "colgroup", "table", "tbody", "td", "tfoot", "th", "thead", "tr",
];
/// Never translated: sent as placeholders, restored verbatim.
const OPAQUE: &[&str] = &[
    "area", "audio", "br", "button", "canvas", "code", "embed", "hr", "iframe", "img", "input",
    "head", "kbd", "map", "math", "noscript", "object", "picture", "pre", "samp", "script",
    "select", "style", "svg", "template", "textarea", "title", "video", "wbr",
];
/// Dropped from replies with their contents.
const DROP: &[&str] = &[
    "embed", "iframe", "link", "meta", "noscript", "object", "script", "style", "template",
];

/// Elements serialized without a closing tag.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// The original markup of `node`, with protected regions put back.
/// The region number of a lexical-service marker: `<x p="N">`, or a table
/// part emptied and marked `x-p="N"` so the parser keeps it in place.
fn region(element: &scraper::node::Element) -> Option<&str> {
    match element.name() {
        "x" => element.attr("p"),
        _ => element.attr("x-p"),
    }
}

fn original_html(node: NodeRef<'_, Node>, regions: &[String]) -> Option<String> {
    let mut output = String::new();
    write_original(node, regions, &mut output)?;
    Some(output)
}

fn write_original(node: NodeRef<'_, Node>, regions: &[String], output: &mut String) -> Option<()> {
    match node.value() {
        Node::Text(text) => output.push_str(&escape_text(text)),
        Node::Element(element) => {
            let tag = element.name();
            if let Some(region) = region(element) {
                output.push_str(regions.get(region.parse::<usize>().ok()?)?);
                return Some(());
            }
            output.push('<');
            output.push_str(tag);
            for (name, value) in element.attrs() {
                output.push_str(&format!(" {name}=\"{}\"", escape_attribute(value)));
            }
            output.push('>');
            if VOID.contains(&tag) {
                return Some(());
            }
            for child in node.children() {
                write_original(child, regions, output)?;
            }
            output.push_str(&format!("</{tag}>"));
        }
        _ => {}
    }
    Some(())
}

/// Whether each node has a letter outside regions, opaque elements and URLs.
fn count_letters(node: NodeRef<'_, Node>, letters: &mut HashMap<NodeId, bool>) -> bool {
    let found = match node.value() {
        Node::Text(text) => has_letters(text),
        Node::Element(element) if OPAQUE.contains(&element.name()) || region(element).is_some() => {
            false
        }
        _ => {
            let mut found = false;
            for child in node.children() {
                found |= count_letters(child, letters);
            }
            found
        }
    };
    letters.insert(node.id(), found);
    found
}

/// The index of a placeholder element as the parser names it: `x` and digits.
fn placeholder_tag(tag: &str) -> Option<usize> {
    let parsed: nom::IResult<&str, &str> = nom::sequence::preceded(
        nom::bytes::complete::tag("x"),
        nom::character::complete::digit1,
    )
    .parse(tag);
    match parsed {
        Ok(("", digits)) => digits.parse().ok(),
        _ => None,
    }
}

fn is_block(tag: &str) -> bool {
    BLOCK.contains(&tag)
}

/// A node of the prepared tree.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Element(usize, Vec<Item>),
    Text(String),
    Placeholder(usize),
}

#[derive(Debug)]
struct Element {
    tag: String,
    attributes: Vec<(String, String)>,
    /// The whole original subtree, for table structure with no letters.
    verbatim: Option<String>,
    /// Whitespace is significant (`white-space: pre*`).
    pre: bool,
}

#[derive(Debug)]
struct Placeholder {
    html: String,
    block: bool,
}

/// One part sent to the translator: a run of siblings under one parent.
#[derive(Debug)]
pub(crate) struct Part {
    /// The payload.
    pub payload: String,
    /// False when nothing outside placeholders has a letter.
    pub has_letters: bool,
    /// Child positions from the root to the parent.
    path: Vec<usize>,
    parent: Option<usize>,
    start: usize,
    end: usize,
    elements: BTreeSet<usize>,
}

/// A prepared email body.
#[derive(Debug)]
pub(crate) struct Prepared {
    /// Parts in document order.
    pub parts: Vec<Part>,
    root: Vec<Item>,
    elements: Vec<Element>,
    placeholders: Vec<Placeholder>,
}

/// A checked translation of one part.
#[derive(Debug)]
pub(crate) struct Checked(Vec<Item>);

/// Prepare `html` whose protected regions are `<x p="N"></x>` with originals in
/// `regions`. `TooLong` when the parse is clipped; `Preparation` when a region
/// is unknown, lost or doubled.
pub(crate) fn prepare(
    html: &str,
    regions: &[String],
    budget: usize,
) -> Result<Prepared, TranslationError> {
    let fragment = email_utils::bounded_html::parse_fragment(html);
    if fragment.clipped {
        return Err(TranslationError::TooLong);
    }
    let mut prepared = Prepared {
        parts: Vec::new(),
        root: Vec::new(),
        elements: Vec::new(),
        placeholders: Vec::new(),
    };
    // Every region must survive parsing exactly once, or it would be lost or
    // doubled in the rebuild.
    let mut seen = vec![0_u8; regions.len()];
    for node in fragment.html.root_element().descendants() {
        if let Node::Element(element) = node.value()
            && let Some(region) = region(element)
        {
            let count = region
                .parse::<usize>()
                .ok()
                .and_then(|index| seen.get_mut(index))
                .ok_or(TranslationError::Preparation)?;
            *count = count.saturating_add(1);
        }
    }
    if seen.iter().any(|count| *count != 1) {
        return Err(TranslationError::Preparation);
    }
    let mut letters = HashMap::new();
    count_letters(*fragment.html.root_element(), &mut letters);
    let mut root = Vec::new();
    for child in fragment.html.root_element().children() {
        root.extend(
            prepared
                .convert(child, regions, &letters, false, false)
                .ok_or(TranslationError::Preparation)?,
        );
    }
    prepared.root = root;
    let mut parts = Vec::new();
    let mut path = Vec::new();
    prepared.partition(&prepared.root, &mut path, None, budget, &mut parts);
    prepared.parts = parts;
    Ok(prepared)
}

impl Prepared {
    fn placeholder(&mut self, html: String, block: bool) -> Item {
        self.placeholders.push(Placeholder { html, block });
        Item::Placeholder(self.placeholders.len() - 1)
    }

    /// The items for `node`, numbered in document order.
    fn convert(
        &mut self,
        node: NodeRef<'_, Node>,
        regions: &[String],
        letters: &HashMap<NodeId, bool>,
        in_table: bool,
        pre: bool,
    ) -> Option<Vec<Item>> {
        match node.value() {
            Node::Text(text) => {
                if in_table && text.trim().is_empty() {
                    return Some(Vec::new());
                }
                let mut items = Vec::new();
                for (url, part) in url_split(text) {
                    if url {
                        items.push(self.placeholder(escape_text(part), false));
                    } else {
                        items.push(Item::Text(part.to_owned()));
                    }
                }
                Some(items)
            }
            Node::Element(element) => {
                let tag = element.name().to_owned();
                if tag == "x"
                    && let Some(region) = region(element)
                {
                    let html = regions.get(region.parse::<usize>().ok()?)?.clone();
                    return Some(vec![self.placeholder(html, true)]);
                }
                if OPAQUE.contains(&tag.as_str()) {
                    let original = original_html(node, regions)?;
                    return Some(vec![self.placeholder(original, is_block(&tag))]);
                }
                let has_letters = letters.get(&node.id()).copied().unwrap_or(false);
                let table = TABLE.contains(&tag.as_str());
                if !has_letters && !table {
                    // Spacers, image-only blocks and layout wrappers.
                    let original = original_html(node, regions)?;
                    return Some(vec![self.placeholder(original, is_block(&tag))]);
                }
                let pre = pre
                    || element.attr("style").is_some_and(|style| {
                        let style = style.to_ascii_lowercase();
                        style.contains("white-space") && style.contains("pre")
                    });
                let attributes = element
                    .attrs()
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .collect();
                let verbatim = if has_letters {
                    None
                } else {
                    Some(original_html(node, regions)?)
                };
                let index = self.elements.len();
                self.elements.push(Element {
                    tag: tag.clone(),
                    attributes,
                    verbatim,
                    pre,
                });
                let mut children = Vec::new();
                if has_letters {
                    let in_table = matches!(
                        tag.as_str(),
                        "table" | "thead" | "tbody" | "tfoot" | "tr" | "colgroup"
                    );
                    for child in node.children() {
                        children.extend(self.convert(child, regions, letters, in_table, pre)?);
                    }
                }
                Some(vec![Item::Element(index, children)])
            }
            _ => Some(Vec::new()),
        }
    }

    fn write_payload(&self, item: &Item, pre: bool, output: &mut String) {
        match item {
            Item::Element(index, children) => {
                let Some(element) = self.elements.get(*index) else {
                    return;
                };
                output.push_str(&format!("<{} i=\"{index}\">", element.tag));
                for child in children {
                    self.write_payload(child, pre || element.pre, output);
                }
                output.push_str(&format!("</{}>", element.tag));
            }
            Item::Text(text) if pre => output.push_str(&escape_text(text)),
            Item::Text(text) => output.push_str(&escape_text(&collapse_whitespace(text))),
            Item::Placeholder(index) => output.push_str(&format!("<x{index}/>")),
        }
    }

    fn payload(&self, items: &[Item], pre: bool) -> String {
        let mut output = String::new();
        for item in items {
            self.write_payload(item, pre, &mut output);
        }
        output
    }

    fn collect(
        &self,
        items: &[Item],
        elements: &mut BTreeSet<usize>,
        placeholders: &mut BTreeSet<usize>,
    ) -> bool {
        let mut letters = false;
        for item in items {
            match item {
                Item::Element(index, children) => {
                    elements.insert(*index);
                    letters |= self.collect(children, elements, placeholders);
                }
                Item::Text(text) => letters |= has_letters(text),
                Item::Placeholder(index) => {
                    placeholders.insert(*index);
                }
            }
        }
        letters
    }

    fn pre(&self, parent: Option<usize>) -> bool {
        parent
            .and_then(|index| self.elements.get(index))
            .is_some_and(|element| element.pre)
    }

    /// Runs of siblings of at most `budget` characters; an element larger than
    /// that is split among its children and stays out of the payload.
    fn partition(
        &self,
        items: &[Item],
        path: &mut Vec<usize>,
        parent: Option<usize>,
        budget: usize,
        parts: &mut Vec<Part>,
    ) {
        let pre = self.pre(parent);
        let mut start = 0;
        let mut size = 0;
        for (position, item) in items.iter().enumerate() {
            let length = self
                .payload(std::slice::from_ref(item), pre)
                .chars()
                .count();
            if length > budget
                && let Item::Element(index, children) = item
                && !children.is_empty()
            {
                self.push_part(items, path, parent, start, position, pre, parts);
                path.push(position);
                self.partition(children, path, Some(*index), budget, parts);
                path.pop();
                start = position + 1;
                size = 0;
                continue;
            }
            if size > 0 && size + length > budget {
                self.push_part(items, path, parent, start, position, pre, parts);
                start = position;
                size = 0;
            }
            size += length;
        }
        self.push_part(items, path, parent, start, items.len(), pre, parts);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one call site, all positional state"
    )]
    fn push_part(
        &self,
        items: &[Item],
        path: &[usize],
        parent: Option<usize>,
        start: usize,
        end: usize,
        pre: bool,
        parts: &mut Vec<Part>,
    ) {
        let Some(run) = items.get(start..end).filter(|run| !run.is_empty()) else {
            return;
        };
        let mut elements = BTreeSet::new();
        let mut placeholders = BTreeSet::new();
        let letters = self.collect(run, &mut elements, &mut placeholders);
        parts.push(Part {
            payload: self.payload(run, pre),
            has_letters: letters,
            path: path.to_vec(),
            parent,
            start,
            end,
            elements,
        });
    }

    fn run(&self, part: &Part) -> Option<&[Item]> {
        let mut items = self.root.as_slice();
        for position in &part.path {
            match items.get(*position)? {
                Item::Element(_, children) => items = children,
                _ => return None,
            }
        }
        items.get(part.start..part.end)
    }

    /// Map a parsed reply node back to items.
    fn reply_items(&self, node: NodeRef<'_, Node>, part: &Part, output: &mut Vec<Item>) {
        match node.value() {
            Node::Text(text) => output.push(Item::Text(text.to_string())),
            Node::Element(element) => {
                let tag = element.name();
                if DROP.contains(&tag) {
                    return;
                }
                // A placeholder written `<xN/>` parses as an open tag that
                // swallows what follows: put those siblings back after it.
                if let Some(index) = placeholder_tag(tag) {
                    output.push(Item::Placeholder(index));
                    for child in node.children() {
                        self.reply_items(child, part, output);
                    }
                    return;
                }
                let known = element
                    .attr("i")
                    .and_then(|value| value.parse::<usize>().ok())
                    .filter(|index| {
                        part.elements.contains(index)
                            && self
                                .elements
                                .get(*index)
                                .is_some_and(|element| element.tag == tag)
                    });
                let mut children = Vec::new();
                for child in node.children() {
                    self.reply_items(child, part, &mut children);
                }
                match known {
                    Some(index)
                        if self
                            .elements
                            .get(index)
                            .is_some_and(|element| element.verbatim.is_some()) =>
                    {
                        output.push(Item::Element(index, Vec::new()));
                    }
                    Some(index) => output.push(Item::Element(index, children)),
                    // Invented elements keep their text, never their markup.
                    None => output.extend(children),
                }
            }
            _ => {}
        }
    }

    fn is_block_item(&self, item: &Item) -> Option<Kid> {
        match item {
            Item::Element(index, _) if is_block(&self.elements.get(*index)?.tag) => {
                Some(Kid::Element(*index))
            }
            Item::Placeholder(index) if self.placeholders.get(*index)?.block => {
                Some(Kid::Placeholder(*index))
            }
            _ => None,
        }
    }

    /// Block children per container, inline items' containers and counts.
    fn structure(&self, items: &[Item], container: Option<usize>, structure: &mut Structure) {
        for item in items {
            let kid = match item {
                Item::Element(index, _) => Kid::Element(*index),
                Item::Placeholder(index) => Kid::Placeholder(*index),
                Item::Text(_) => continue,
            };
            *structure.counts.entry(kid).or_default() += 1;
            if self.is_block_item(item).is_some() {
                structure.blocks.entry(container).or_default().push(kid);
            } else {
                structure.inline.insert(kid, container);
            }
            if let Item::Element(index, children) = item {
                let inner = if self
                    .elements
                    .get(*index)
                    .is_some_and(|element| is_block(&element.tag))
                {
                    Some(*index)
                } else {
                    container
                };
                self.structure(children, inner, structure);
            }
        }
    }

    /// The parsed, mapped and checked reply for `part`.
    pub(crate) fn check(&self, part: usize, reply: &str) -> Option<Checked> {
        let part = self.parts.get(part)?;
        let context = match part.parent {
            Some(index) => self.elements.get(index)?.tag.as_str(),
            None => "body",
        };
        let parsed = html5ever::driver::parse_fragment(
            Html::new_fragment(),
            ParseOpts::default(),
            QualName::new(None, ns!(html), LocalName::from(context)),
            Vec::new(),
        )
        .one(reply);
        let mut items = Vec::new();
        for child in parsed.root_element().children() {
            self.reply_items(child, part, &mut items);
        }
        let mut expected = Structure::default();
        self.structure(self.run(part)?, part.parent, &mut expected);
        let mut actual = Structure::default();
        self.structure(&items, part.parent, &mut actual);
        let once = actual.counts.values().all(|count| *count == 1);
        (once && actual == expected).then_some(Checked(items))
    }

    fn write_output(&self, item: &Item, output: &mut String) {
        match item {
            Item::Element(index, children) => {
                let Some(element) = self.elements.get(*index) else {
                    return;
                };
                if let Some(verbatim) = &element.verbatim {
                    output.push_str(verbatim);
                    return;
                }
                output.push('<');
                output.push_str(&element.tag);
                for (name, value) in &element.attributes {
                    output.push_str(&format!(" {name}=\"{}\"", escape_attribute(value)));
                }
                output.push('>');
                for child in children {
                    self.write_output(child, output);
                }
                output.push_str(&format!("</{}>", element.tag));
            }
            Item::Text(text) => output.push_str(&escape_text(text)),
            Item::Placeholder(index) => {
                if let Some(placeholder) = self.placeholders.get(*index) {
                    output.push_str(&placeholder.html);
                }
            }
        }
    }

    /// The body with each part replaced by its checked translation (or its
    /// original where `None`), sanitized like a stored body.
    pub(crate) fn rebuild(&self, translations: Vec<Option<Checked>>) -> Option<String> {
        let mut root = self.root.clone();
        for (part, translation) in self.parts.iter().zip(translations).rev() {
            let Some(Checked(items)) = translation else {
                continue;
            };
            let mut siblings = &mut root;
            for position in &part.path {
                match siblings.get_mut(*position)? {
                    Item::Element(_, children) => siblings = children,
                    _ => return None,
                }
            }
            if part.start > part.end || part.end > siblings.len() {
                return None;
            }
            siblings.splice(part.start..part.end, items);
        }
        let mut output = String::new();
        for item in &root {
            self.write_output(item, &mut output);
        }
        Some(email_utils::sanitizer::sanitize_html_fragment(&output))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Kid {
    Element(usize),
    Placeholder(usize),
}

#[derive(Debug, Default, PartialEq)]
struct Structure {
    blocks: BTreeMap<Option<usize>, Vec<Kid>>,
    inline: BTreeMap<Kid, Option<usize>>,
    counts: BTreeMap<Kid, usize>,
}
