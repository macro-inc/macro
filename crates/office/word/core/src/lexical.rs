//! Unified Lexical document model shared by Word (`.docx`) and Markdown (`.md`).
//!
//! Provides bidirectional Markdown ↔ [`LexicalDocument`] conversion and standard
//! Lexical serialized JSON (`packages/lexical-core` wire shape) output.

mod markdown;

use opc_core::AssetDescriptor;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::types::{HeadingLevel, TextFormatMask};

/// A contiguous inline text run with Lexical format flags and optional hyperlink target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexicalTextRun {
    /// UTF-8 text content of the run.
    pub text: String,
    /// Lexical bitmask of inline formats (`bold=1`, `italic=2`, `strikethrough=4`,
    /// `underline=8`, `code=16`, `subscript=32`, `superscript=64`).
    pub format: TextFormatMask,
    /// Optional hyperlink URL wrapping this run as a Lexical `link` node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_url: Option<String>,
}

impl LexicalTextRun {
    /// Creates an unformatted text run.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            format: TextFormatMask::NONE,
            link_url: None,
        }
    }

    /// Creates a formatted text run without a hyperlink.
    pub fn formatted(text: impl Into<String>, format: TextFormatMask) -> Self {
        Self {
            text: text.into(),
            format,
            link_url: None,
        }
    }

    /// Creates a hyperlinked text run.
    pub fn link(text: impl Into<String>, format: TextFormatMask, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            format,
            link_url: Some(url.into()),
        }
    }
}

/// Top-level block node in the unified Word + Markdown Lexical document model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LexicalBlock {
    /// Standard body paragraph.
    Paragraph {
        /// Ordered inline text runs.
        runs: Vec<LexicalTextRun>,
    },
    /// Heading block (`h1`..`h6`).
    Heading {
        /// Validated heading level (`1..=6`).
        level: HeadingLevel,
        /// Ordered inline text runs.
        runs: Vec<LexicalTextRun>,
    },
    /// Ordered or unordered list item.
    ListItem {
        /// `true` for numbered/ordered lists (`ol`), `false` for bullet lists (`ul`).
        ordered: bool,
        /// Zero-based nesting depth (`0` = top level).
        indent: u8,
        /// Display marker (for example `"-"` or `"1."`).
        marker: String,
        /// Ordered inline text runs.
        runs: Vec<LexicalTextRun>,
    },
    /// Block quote.
    Quote {
        /// Ordered inline text runs.
        runs: Vec<LexicalTextRun>,
    },
    /// Fenced or styled code block.
    CodeBlock {
        /// Optional language hint (for example `"rust"`).
        language: Option<String>,
        /// Raw code body.
        code: String,
    },
    /// Grid table with plain-text cell rows (row 0 is header when present).
    Table {
        /// Ordered table rows of cell strings.
        rows: Vec<Vec<String>>,
    },
    /// Horizontal thematic divider (`---` / paragraph bottom border).
    HorizontalRule,
    /// Embedded image offloaded through [`opc_core::AssetStore`].
    Image {
        /// Verified offloaded binary asset descriptor.
        asset: AssetDescriptor,
        /// Alternative text / description.
        alt: String,
    },
    /// Unsupported OOXML body block (for example `<w:sdt>`, bookmarks, mid-body `<w:sectPr>`)
    /// preserved verbatim on `.docx` round-trip via [`opc_core::RawGuard`].
    RawOpaque {
        /// Qualified XML tag name of the preserved element.
        tag: String,
        /// Extracted plain text inside the opaque element, if any.
        plain_text: String,
    },
}

impl LexicalBlock {
    /// Extracts the plain text content of this block without formatting markers.
    pub fn plain_text(&self) -> String {
        match self {
            Self::Paragraph { runs }
            | Self::Heading { runs, .. }
            | Self::ListItem { runs, .. }
            | Self::Quote { runs } => runs_plain_text(runs),
            Self::CodeBlock { code, .. } => code.clone(),
            Self::Table { rows } => rows
                .iter()
                .map(|row| row.join("\t"))
                .collect::<Vec<_>>()
                .join("\n"),
            Self::HorizontalRule => String::new(),
            Self::Image { alt, .. } => alt.clone(),
            Self::RawOpaque { plain_text, .. } => plain_text.clone(),
        }
    }
}

/// Unified Lexical document containing ordered top-level [`LexicalBlock`] nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexicalDocument {
    /// Ordered blocks in document flow order.
    pub blocks: Vec<LexicalBlock>,
}

impl LexicalDocument {
    /// Creates a [`LexicalDocument`] from ordered [`LexicalBlock`]s.
    pub fn new(blocks: Vec<LexicalBlock>) -> Self {
        Self { blocks }
    }

    /// Parses CommonMark / GFM Markdown into a [`LexicalDocument`].
    pub fn from_markdown(md: &str) -> Self {
        markdown::parse_markdown_document(md)
    }

    /// Renders this [`LexicalDocument`] into clean CommonMark / GFM Markdown.
    pub fn to_markdown(&self) -> String {
        markdown::render_markdown_document(self)
    }

    /// Serializes this document into standard Lexical `SerializedEditorState` JSON
    /// compatible with `packages/lexical-core`.
    pub fn to_lexical_json(&self) -> Value {
        let mut children: Vec<Value> = Vec::new();
        let mut idx = 0usize;

        while idx < self.blocks.len() {
            match &self.blocks[idx] {
                LexicalBlock::ListItem { ordered, .. } => {
                    let list_ordered = *ordered;
                    let mut list_items = Vec::new();
                    let mut item_value: u32 = 1;
                    while idx < self.blocks.len() {
                        let LexicalBlock::ListItem {
                            ordered: cur_ord,
                            indent,
                            runs,
                            ..
                        } = &self.blocks[idx]
                        else {
                            break;
                        };
                        if *cur_ord != list_ordered {
                            break;
                        }
                        list_items.push(json!({
                            "type": "listitem",
                            "version": 1,
                            "direction": "ltr",
                            "format": "",
                            "indent": indent,
                            "value": item_value,
                            "children": runs_to_lexical_children(runs),
                        }));
                        item_value += 1;
                        idx += 1;
                    }
                    children.push(json!({
                        "type": "list",
                        "version": 1,
                        "direction": "ltr",
                        "format": "",
                        "indent": 0,
                        "listType": if list_ordered { "number" } else { "bullet" },
                        "start": 1,
                        "tag": if list_ordered { "ol" } else { "ul" },
                        "children": list_items,
                    }));
                }
                LexicalBlock::Paragraph { runs } => {
                    children.push(lexical_paragraph_json(runs_to_lexical_children(runs)));
                    idx += 1;
                }
                LexicalBlock::Heading { level, runs } => {
                    children.push(json!({
                        "type": "heading",
                        "tag": level.lexical_tag(),
                        "version": 1,
                        "direction": "ltr",
                        "format": "",
                        "indent": 0,
                        "children": runs_to_lexical_children(runs),
                    }));
                    idx += 1;
                }
                LexicalBlock::Quote { runs } => {
                    children.push(json!({
                        "type": "quote",
                        "version": 1,
                        "direction": "ltr",
                        "format": "",
                        "indent": 0,
                        "children": runs_to_lexical_children(runs),
                    }));
                    idx += 1;
                }
                LexicalBlock::CodeBlock { language, code } => {
                    let code_children = if code.is_empty() {
                        Vec::new()
                    } else {
                        vec![lexical_text_json(code, TextFormatMask::NONE)]
                    };
                    children.push(json!({
                        "type": "code",
                        "version": 1,
                        "direction": "ltr",
                        "format": "",
                        "indent": 0,
                        "language": language,
                        "children": code_children,
                    }));
                    idx += 1;
                }
                LexicalBlock::Table { rows } => {
                    let row_nodes: Vec<Value> = rows
                        .iter()
                        .enumerate()
                        .map(|(row_idx, row)| {
                            let header_state: u8 = if row_idx == 0 { 1 } else { 0 };
                            let cell_nodes: Vec<Value> = row
                                .iter()
                                .map(|cell| {
                                    let cell_children = if cell.is_empty() {
                                        Vec::new()
                                    } else {
                                        vec![lexical_text_json(cell, TextFormatMask::NONE)]
                                    };
                                    json!({
                                        "type": "tablecell",
                                        "version": 1,
                                        "direction": "ltr",
                                        "format": "",
                                        "indent": 0,
                                        "backgroundColor": Value::Null,
                                        "colSpan": 1,
                                        "headerState": header_state,
                                        "rowSpan": 1,
                                        "children": [lexical_paragraph_json(cell_children)],
                                    })
                                })
                                .collect();
                            json!({
                                "type": "tablerow",
                                "version": 1,
                                "direction": "ltr",
                                "format": "",
                                "indent": 0,
                                "children": cell_nodes,
                            })
                        })
                        .collect();
                    children.push(json!({
                        "type": "table",
                        "version": 1,
                        "direction": "ltr",
                        "format": "",
                        "indent": 0,
                        "children": row_nodes,
                    }));
                    idx += 1;
                }
                LexicalBlock::HorizontalRule => {
                    children.push(json!({
                        "type": "horizontalrule",
                        "version": 1,
                    }));
                    idx += 1;
                }
                LexicalBlock::Image { asset, alt } => {
                    children.push(json!({
                        "type": "image",
                        "version": 1,
                        "altText": alt,
                        "src": asset.blob_ref.as_str(),
                        "contentType": asset.content_type.as_str(),
                        "sha256": asset.sha256.as_str(),
                        "byteLen": asset.byte_len,
                    }));
                    idx += 1;
                }
                LexicalBlock::RawOpaque { plain_text, .. } => {
                    if !plain_text.is_empty() {
                        children.push(lexical_paragraph_json(vec![lexical_text_json(
                            plain_text,
                            TextFormatMask::NONE,
                        )]));
                    }
                    idx += 1;
                }
            }
        }

        json!({
            "root": {
                "type": "root",
                "version": 1,
                "direction": "ltr",
                "format": "",
                "indent": 0,
                "children": children,
            }
        })
    }

    /// Concatenates plain text from all non-empty blocks separated by newlines.
    pub fn plain_text(&self) -> String {
        self.blocks
            .iter()
            .map(LexicalBlock::plain_text)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Concatenates the UTF-8 text of all inline runs.
pub fn runs_plain_text(runs: &[LexicalTextRun]) -> String {
    let total_len: usize = runs.iter().map(|r| r.text.len()).sum();
    let mut out = String::with_capacity(total_len);
    for run in runs {
        out.push_str(&run.text);
    }
    out
}

fn lexical_paragraph_json(children: Vec<Value>) -> Value {
    json!({
        "type": "paragraph",
        "version": 1,
        "direction": "ltr",
        "format": "",
        "indent": 0,
        "textFormat": 0,
        "textStyle": "",
        "children": children,
    })
}

fn lexical_text_json(text: &str, format: TextFormatMask) -> Value {
    json!({
        "type": "text",
        "version": 1,
        "text": text,
        "format": format.bits(),
        "detail": 0,
        "mode": "normal",
        "style": "",
    })
}

fn runs_to_lexical_children(runs: &[LexicalTextRun]) -> Vec<Value> {
    let mut out = Vec::with_capacity(runs.len());
    let mut idx = 0usize;
    while idx < runs.len() {
        let run = &runs[idx];
        if run.text.is_empty() {
            idx += 1;
            continue;
        }
        if let Some(ref url) = run.link_url {
            let mut link_children = vec![lexical_text_json(&run.text, run.format)];
            idx += 1;
            while idx < runs.len() {
                let next = &runs[idx];
                if next.text.is_empty() {
                    idx += 1;
                    continue;
                }
                if next.link_url.as_deref() == Some(url.as_str()) {
                    link_children.push(lexical_text_json(&next.text, next.format));
                    idx += 1;
                } else {
                    break;
                }
            }
            out.push(json!({
                "type": "link",
                "version": 1,
                "url": url,
                "direction": "ltr",
                "format": "",
                "indent": 0,
                "children": link_children,
            }));
        } else {
            out.push(lexical_text_json(&run.text, run.format));
            idx += 1;
        }
    }
    out
}

#[cfg(test)]
mod test;
