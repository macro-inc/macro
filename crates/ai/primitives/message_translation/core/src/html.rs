//! Email HTML: protected regions and everything without letters become
//! placeholders, the rest is sent as bare tags with an `i` index, and replies
//! are parsed and rebuilt from the original elements, so a reply can change
//! words but never layout.
//!
//! The payload uses `<tag i="N">` for kept elements and `<xN/>` for
//! placeholders. A reply is parsed with html5ever in the context of the part's
//! parent; elements map back to originals by `i` (keeping only the original
//! tag and attributes), unknown elements are unwrapped and script-like ones
//! dropped. Every indexed element and placeholder must come back exactly once
//! under the same indexed parent; table parts keep their order and no text may
//! sit directly in table structure. All HTML is written by html5ever's
//! serializer.
use std::collections::HashMap;
use std::io::Write;

use ego_tree::{NodeId, NodeRef};
use html5ever::{
    LocalName, QualName,
    driver::ParseOpts,
    namespace_url, ns,
    serialize::{HtmlSerializer, SerializeOpts, Serializer},
    tendril::TendrilSink,
};
use nom::Parser;
use scraper::{Html, Node};

use super::service::TranslationError;
use super::text::{collapse_whitespace, has_letters, links};

/// Table structure: kept as an empty indexed element when it has no letters,
/// since a parser moves anything else out of a table.
const TABLE: &[&str] = &[
    "caption", "col", "colgroup", "table", "tbody", "td", "tfoot", "th", "thead", "tr",
];
/// Table structure whose text children a parser moves out of the table.
const TABLE_PARENTS: &[&str] = &["colgroup", "table", "tbody", "tfoot", "thead", "tr"];
/// Deepest reply nesting mapped; a deeper reply is rejected.
const MAX_REPLY_DEPTH: usize = 512;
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

/// Writes through html5ever's serializer into a string.
fn serialize(write: impl FnOnce(&mut HtmlSerializer<Vec<u8>>) -> Option<()>) -> Option<String> {
    let mut serializer = HtmlSerializer::new(
        Vec::new(),
        SerializeOpts {
            create_missing_parent: true,
            ..SerializeOpts::default()
        },
    );
    write(&mut serializer)?;
    String::from_utf8(serializer.writer).ok()
}

/// The region number of a lexical-service marker: `<x p="N">`, or a table
/// part emptied and marked `x-p="N"` so the parser keeps it in place.
fn region(element: &scraper::node::Element) -> Option<&str> {
    match element.name() {
        "x" => element.attr("p"),
        _ => element.attr("x-p"),
    }
}

/// Writes `node` as stored, with protected regions put back.
fn write_source(
    node: NodeRef<'_, Node>,
    regions: &[String],
    output: &mut HtmlSerializer<Vec<u8>>,
) -> Option<()> {
    match node.value() {
        Node::Text(text) => output.write_text(text).ok()?,
        Node::Element(element) => {
            if let Some(region) = region(element) {
                let html = regions.get(region.parse::<usize>().ok()?)?;
                return output.writer.write_all(html.as_bytes()).ok();
            }
            let attributes = element.attrs.iter().map(|(name, value)| (name, &**value));
            output.start_elem(element.name.clone(), attributes).ok()?;
            for child in node.children() {
                write_source(child, regions, output)?;
            }
            output.end_elem(element.name.clone()).ok()?;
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

/// A node of the prepared tree.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    Element(usize, Vec<Item>),
    Text(String),
    Placeholder(usize),
}

#[derive(Debug)]
struct Element {
    name: QualName,
    attributes: Vec<(QualName, String)>,
    /// The whole original subtree, for table structure with no letters.
    verbatim: Option<String>,
    /// Whitespace is significant (`white-space: pre*`).
    pre: bool,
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
}

/// A prepared email body.
#[derive(Debug)]
pub(crate) struct Prepared {
    /// Parts in document order.
    pub parts: Vec<Part>,
    root: Vec<Item>,
    elements: Vec<Element>,
    /// Each placeholder's original HTML.
    placeholders: Vec<String>,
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
    let mut prepared = Prepared {
        parts: Vec::new(),
        root: Vec::new(),
        elements: Vec::new(),
        placeholders: Vec::new(),
    };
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
    prepared.partition(&prepared.root, &mut Vec::new(), None, budget, &mut parts);
    prepared.parts = parts;
    Ok(prepared)
}

/// What a reply must keep: each element and placeholder with its indexed
/// parent (sorted), table parts in order, no text directly in table structure,
/// and letters directly in a cell or beside a table only where they were (a
/// parser moves text out of a table to just before it).
#[derive(Debug, Default, PartialEq)]
struct Census {
    elements: Vec<(usize, Option<usize>)>,
    placeholders: Vec<(usize, Option<usize>)>,
    table: Vec<usize>,
    stray_text: bool,
    beside_table: Vec<Option<usize>>,
}

fn letters_in(items: &[Item]) -> bool {
    items.iter().any(|item| match item {
        Item::Element(_, children) => letters_in(children),
        Item::Text(text) => has_letters(text),
        Item::Placeholder(_) => false,
    })
}

impl Prepared {
    fn tag(&self, index: usize) -> &str {
        self.elements
            .get(index)
            .map_or("", |element| element.name.local.as_ref())
    }

    fn census(&self, items: &[Item], parent: Option<usize>, census: &mut Census) {
        let in_table = parent.is_some_and(|index| TABLE_PARENTS.contains(&self.tag(index)));
        let table_child = items.iter().any(
            |item| matches!(item, Item::Element(index, _) if TABLE.contains(&self.tag(*index))),
        );
        let letters = items
            .iter()
            .any(|item| matches!(item, Item::Text(text) if has_letters(text)));
        // Cells and the parents of tables keep text exactly where they had it.
        let cell = parent.is_some_and(|index| TABLE.contains(&self.tag(index)));
        if letters && (table_child || cell) {
            census.beside_table.push(parent);
        }
        for item in items {
            match item {
                Item::Element(index, children) => {
                    census.elements.push((*index, parent));
                    if TABLE.contains(&self.tag(*index)) {
                        census.table.push(*index);
                    }
                    self.census(children, Some(*index), census);
                }
                Item::Placeholder(index) => census.placeholders.push((*index, parent)),
                Item::Text(text) => census.stray_text |= in_table && !text.trim().is_empty(),
            }
        }
    }

    fn sorted_census(&self, items: &[Item], parent: Option<usize>) -> Census {
        let mut census = Census::default();
        self.census(items, parent, &mut census);
        census.elements.sort_unstable();
        census.placeholders.sort_unstable();
        census.beside_table.sort_unstable();
        census
    }

    fn placeholder(&mut self, html: String) -> Item {
        self.placeholders.push(html);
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
                for (link, run) in links(text) {
                    if link {
                        let html = serialize(|output| output.write_text(run).ok())?;
                        items.push(self.placeholder(html));
                    } else {
                        items.push(Item::Text(run.to_owned()));
                    }
                }
                Some(items)
            }
            Node::Element(element) => {
                let tag = element.name();
                let has_letters = letters.get(&node.id()).copied().unwrap_or(false);
                let table = TABLE.contains(&tag);
                if region(element).is_some_and(|_| tag == "x")
                    || OPAQUE.contains(&tag)
                    || (!has_letters && !table)
                {
                    // Regions, opaque elements, spacers, image-only blocks.
                    let html = serialize(|output| write_source(node, regions, output))?;
                    return Some(vec![self.placeholder(html)]);
                }
                let verbatim = if has_letters {
                    None
                } else {
                    Some(serialize(|output| write_source(node, regions, output))?)
                };
                let pre = pre
                    || element.attr("style").is_some_and(|style| {
                        let style = style.to_ascii_lowercase();
                        style.contains("white-space") && style.contains("pre")
                    });
                let index = self.elements.len();
                self.elements.push(Element {
                    name: element.name.clone(),
                    attributes: element
                        .attrs
                        .iter()
                        .map(|(name, value)| (name.clone(), value.to_string()))
                        .collect(),
                    verbatim,
                    pre,
                });
                let mut children = Vec::new();
                if has_letters {
                    let in_table = TABLE_PARENTS.contains(&tag);
                    for child in node.children() {
                        children.extend(self.convert(child, regions, letters, in_table, pre)?);
                    }
                }
                Some(vec![Item::Element(index, children)])
            }
            _ => Some(Vec::new()),
        }
    }

    /// Writes `items` as the payload (`<tag i="N">`, `<xN/>`, collapsed text)
    /// or as the output (original elements and placeholders).
    fn write(
        &self,
        items: &[Item],
        payload: bool,
        pre: bool,
        output: &mut HtmlSerializer<Vec<u8>>,
    ) -> Option<()> {
        let index_name = QualName::new(None, ns!(), LocalName::from("i"));
        for item in items {
            match item {
                Item::Element(index, children) => {
                    let element = self.elements.get(*index)?;
                    if let (false, Some(verbatim)) = (payload, &element.verbatim) {
                        output.writer.write_all(verbatim.as_bytes()).ok()?;
                        continue;
                    }
                    let name = element.name.clone();
                    if payload {
                        let value = index.to_string();
                        let attributes = std::iter::once((&index_name, value.as_str()));
                        output.start_elem(name.clone(), attributes).ok()?;
                    } else {
                        let attributes = element
                            .attributes
                            .iter()
                            .map(|(name, value)| (name, value.as_str()));
                        output.start_elem(name.clone(), attributes).ok()?;
                    }
                    self.write(children, payload, pre || element.pre, output)?;
                    output.end_elem(name).ok()?;
                }
                Item::Text(text) if payload && !pre => {
                    output.write_text(&collapse_whitespace(text)).ok()?;
                }
                Item::Text(text) => output.write_text(text).ok()?,
                Item::Placeholder(index) if payload => {
                    write!(output.writer, "<x{index}/>").ok()?;
                }
                Item::Placeholder(index) => {
                    let html = self.placeholders.get(*index)?;
                    output.writer.write_all(html.as_bytes()).ok()?;
                }
            }
        }
        Some(())
    }

    fn payload(&self, items: &[Item], pre: bool) -> String {
        serialize(|output| self.write(items, true, pre, output)).unwrap_or_default()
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
        let push = |start: usize, end: usize, path: &[usize], parts: &mut Vec<Part>| {
            if let Some(run) = items.get(start..end).filter(|run| !run.is_empty()) {
                parts.push(Part {
                    payload: self.payload(run, pre),
                    has_letters: letters_in(run),
                    path: path.to_vec(),
                    parent,
                    start,
                    end,
                });
            }
        };
        for (position, item) in items.iter().enumerate() {
            let length = self
                .payload(std::slice::from_ref(item), pre)
                .chars()
                .count();
            if length > budget
                && let Item::Element(index, children) = item
                && !children.is_empty()
            {
                push(start, position, path, parts);
                path.push(position);
                self.partition(children, path, Some(*index), budget, parts);
                path.pop();
                start = position + 1;
                size = 0;
                continue;
            }
            if size > 0 && size + length > budget {
                push(start, position, path, parts);
                start = position;
                size = 0;
            }
            size += length;
        }
        push(start, items.len(), path, parts);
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
    fn reply_items(
        &self,
        node: NodeRef<'_, Node>,
        depth: usize,
        output: &mut Vec<Item>,
    ) -> Option<()> {
        if depth > MAX_REPLY_DEPTH {
            return None;
        }
        match node.value() {
            Node::Text(text) => output.push(Item::Text(text.to_string())),
            Node::Element(element) => {
                let tag = element.name();
                if DROP.contains(&tag) {
                    return Some(());
                }
                // A placeholder written `<xN/>` parses as an open tag that
                // swallows what follows, so a run of them nests: walk that
                // chain without recursing and put the siblings back after each.
                if let Some(mut index) = placeholder_tag(tag) {
                    let mut current = node;
                    loop {
                        output.push(Item::Placeholder(index));
                        let mut next = None;
                        for child in current.children() {
                            let chained = child
                                .next_sibling()
                                .is_none()
                                .then(|| child.value().as_element())
                                .flatten()
                                .and_then(|element| placeholder_tag(element.name()));
                            match chained {
                                Some(following) => next = Some((child, following)),
                                None => self.reply_items(child, depth + 1, output)?,
                            }
                        }
                        let Some((child, following)) = next else {
                            return Some(());
                        };
                        current = child;
                        index = following;
                    }
                }
                let known = element
                    .attr("i")
                    .and_then(|value| value.parse::<usize>().ok())
                    .and_then(|index| Some((index, self.elements.get(index)?)))
                    .filter(|(_, original)| original.name.local.as_ref() == tag);
                let mut children = Vec::new();
                if known.is_none_or(|(_, original)| original.verbatim.is_none()) {
                    for child in node.children() {
                        self.reply_items(child, depth + 1, &mut children)?;
                    }
                }
                match known {
                    Some((index, _)) => output.push(Item::Element(index, children)),
                    // Invented elements keep their text, never their markup.
                    None => output.extend(children),
                }
            }
            _ => {}
        }
        Some(())
    }

    /// The parsed and mapped reply for `part`, when every element and
    /// placeholder of the part came back exactly once under the same parent,
    /// table parts in order and no text directly in table structure.
    pub(crate) fn check(&self, part: usize, reply: &str) -> Option<Checked> {
        let part = self.parts.get(part)?;
        let context = match part.parent {
            Some(index) => self.elements.get(index)?.name.clone(),
            None => QualName::new(None, ns!(html), LocalName::from("body")),
        };
        let parsed = html5ever::driver::parse_fragment(
            Html::new_fragment(),
            ParseOpts::default(),
            context,
            Vec::new(),
        )
        .one(reply);
        let mut items = Vec::new();
        for child in parsed.root_element().children() {
            self.reply_items(child, 0, &mut items)?;
        }
        (self.sorted_census(&items, part.parent)
            == self.sorted_census(self.run(part)?, part.parent))
        .then_some(Checked(items))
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
        let output = serialize(|output| self.write(&root, false, false, output))?;
        Some(email_utils::sanitizer::sanitize_html_fragment(&output))
    }
}
