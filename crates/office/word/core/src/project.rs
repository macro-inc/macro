//! Read-only projection types and projector over a WordprocessingML / Lexical [`loro::LoroDoc`].

use loro::LoroDoc;
use opc_core::{AssetDescriptor, PartPath};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::WordError;
use crate::lexical::{LexicalBlock, LexicalDocument};
use crate::schema::{
    BLOCKS_CONTAINER, BlockSnapshot, KIND_CODE_BLOCK, KIND_HEADING, KIND_HORIZONTAL_RULE,
    KIND_IMAGE, KIND_LIST_ITEM, KIND_PARAGRAPH, KIND_QUOTE, KIND_RAW_OPAQUE, KIND_TABLE,
    OPC_ASSETS_CONTAINER, live_block_ids, read_block_snapshot, read_main_part, read_map,
    read_string,
};
use crate::types::{BlockId, HeadingLevel};

/// Read-only projection of a single top-level block paired with its stable [`BlockId`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordBlockProjection {
    /// Stable block identifier inside the CRDT document.
    pub block_id: BlockId,
    /// Unified Lexical block model.
    pub block: LexicalBlock,
}

/// Deterministic read-only projection of an entire Word / Markdown document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordProjection {
    /// Canonical OPC part path of the main document part (for example `/word/document.xml`).
    pub main_part: PartPath,
    /// Unified Lexical document projection shared with Markdown.
    pub lexical: LexicalDocument,
    /// Ordered blocks paired with their stable [`BlockId`]s.
    pub blocks: Vec<WordBlockProjection>,
    /// Offloaded binary assets sorted deterministically by canonical [`PartPath`].
    pub assets: Vec<(PartPath, AssetDescriptor)>,
}

impl WordProjection {
    /// Looks up a block projection by [`BlockId`].
    pub fn block(&self, block_id: &BlockId) -> Option<&WordBlockProjection> {
        self.blocks.iter().find(|b| &b.block_id == block_id)
    }

    /// Renders the projected document as CommonMark / GFM Markdown.
    pub fn to_markdown(&self) -> String {
        self.lexical.to_markdown()
    }

    /// Serializes the projected document as standard Lexical JSON compatible with
    /// `packages/lexical-core`.
    pub fn to_lexical_json(&self) -> Value {
        self.lexical.to_lexical_json()
    }

    /// Concatenates plain text across all non-empty blocks separated by newlines.
    pub fn plain_text(&self) -> String {
        self.lexical.plain_text()
    }
}

/// Projects a [`WordProjection`] from the current CRDT state in `doc`.
pub fn project_word(doc: &LoroDoc) -> Result<WordProjection, WordError> {
    let main_part = read_main_part(doc)?;

    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let mut asset_keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    asset_keys.sort();

    let mut assets = Vec::with_capacity(asset_keys.len());
    for key in asset_keys {
        let path = PartPath::parse(&key)?;
        let desc_json = read_string(&assets_map, &key)?;
        let desc: AssetDescriptor = serde_json::from_str(&desc_json).map_err(|err| {
            WordError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        assets.push((path, desc));
    }

    let blocks_map = doc.get_map(BLOCKS_CONTAINER);
    let live_ids = live_block_ids(doc)?;
    let mut blocks = Vec::with_capacity(live_ids.len());
    let mut lexical_blocks = Vec::with_capacity(live_ids.len());

    for block_id in live_ids {
        let entry = read_map(&blocks_map, block_id.as_str())?;
        let snapshot = read_block_snapshot(&block_id, &entry)?;
        let lexical_block = snapshot_to_lexical_block(snapshot, &assets);
        lexical_blocks.push(lexical_block.clone());
        blocks.push(WordBlockProjection {
            block_id,
            block: lexical_block,
        });
    }

    Ok(WordProjection {
        main_part,
        lexical: LexicalDocument::new(lexical_blocks),
        blocks,
        assets,
    })
}

fn snapshot_to_lexical_block(
    snapshot: BlockSnapshot,
    assets: &[(PartPath, AssetDescriptor)],
) -> LexicalBlock {
    match snapshot.kind.as_str() {
        KIND_PARAGRAPH => LexicalBlock::Paragraph {
            runs: snapshot.runs,
        },
        KIND_HEADING => LexicalBlock::Heading {
            level: snapshot.heading_level.unwrap_or(HeadingLevel::H1),
            runs: snapshot.runs,
        },
        KIND_LIST_ITEM => LexicalBlock::ListItem {
            ordered: snapshot.list_ordered,
            indent: snapshot.list_indent,
            marker: snapshot.list_marker,
            runs: snapshot.runs,
        },
        KIND_QUOTE => LexicalBlock::Quote {
            runs: snapshot.runs,
        },
        KIND_CODE_BLOCK => LexicalBlock::CodeBlock {
            language: snapshot.code_language,
            code: snapshot.plain_text,
        },
        KIND_TABLE => LexicalBlock::Table {
            rows: snapshot.table_rows,
        },
        KIND_HORIZONTAL_RULE => LexicalBlock::HorizontalRule,
        KIND_IMAGE => {
            if let Some(ref img_path) = snapshot.image_part_path
                && let Some((_, desc)) = assets.iter().find(|(p, _)| p.eq_opc(img_path))
            {
                LexicalBlock::Image {
                    asset: desc.clone(),
                    alt: snapshot.image_alt,
                }
            } else {
                LexicalBlock::RawOpaque {
                    tag: "w:p".to_owned(),
                    plain_text: snapshot.image_alt,
                }
            }
        }
        KIND_RAW_OPAQUE => LexicalBlock::RawOpaque {
            tag: snapshot.opaque_tag,
            plain_text: snapshot.plain_text,
        },
        _ => LexicalBlock::Paragraph {
            runs: snapshot.runs,
        },
    }
}
