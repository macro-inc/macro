//! The live document a Word document's room holds, read on the server: the
//! document as people and agents edited it in Macro.

use docx_engine::Document;
use docx_engine::collab::loro::shared_state;
use loro::LoroDoc;

use super::word_blocks::{LiveWordBlock, LiveWordBlocks};

/// A room's document saved as a `.docx`.
#[derive(Clone, PartialEq, Eq)]
pub struct RoomDocx {
    /// The file.
    pub docx: Vec<u8>,
    /// The room version it holds, as sync-service names versions (its
    /// state frontiers, `counter@peer` joined by `|`).
    pub version: String,
}

/// Lengths only: document content stays out of logs.
impl std::fmt::Debug for RoomDocx {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RoomDocx")
            .field("docx_len", &self.docx.len())
            .field("version", &self.version)
            .finish()
    }
}

fn import(snapshot: &[u8]) -> anyhow::Result<LoroDoc> {
    let doc = LoroDoc::new();
    doc.import(snapshot)?;
    Ok(doc)
}

/// The `.docx` a room's snapshot holds, or `None` while nobody has seeded
/// the room. Comment marks (`docxMarks`) are Macro's, not the file's, as in
/// the editor's download. CPU-bound: call it off the async workers.
pub fn room_docx(snapshot: &[u8]) -> anyhow::Result<Option<RoomDocx>> {
    let doc = import(snapshot)?;
    let Some(state) = shared_state(&doc)? else {
        return Ok(None);
    };
    let version = doc
        .state_frontiers()
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join("|");
    // Ids of new blocks don't matter to a save; a fixed seed keeps the
    // output the same for the same state.
    let docx = Document::from_collab_state(&state, 0)?.save()?;
    Ok(Some(RoomDocx { docx, version }))
}

/// The text of a room's snapshot, paragraphs in document order separated by
/// blank lines, or `None` while nobody has seeded the room.
pub fn room_text(snapshot: &[u8]) -> anyhow::Result<Option<String>> {
    let doc = import(snapshot)?;
    Ok(shared_state(&doc)?.map(|state| state.paragraph_texts().join("\n\n")))
}

/// The paragraphs of a room's snapshot, or `None` while nobody has seeded
/// the room.
pub fn room_blocks(snapshot: &[u8]) -> anyhow::Result<Option<LiveWordBlocks>> {
    let doc = import(snapshot)?;
    Ok(shared_state(&doc)?.map(|state| LiveWordBlocks {
        blocks: state
            .paragraphs()
            .into_iter()
            .map(|paragraph| LiveWordBlock {
                id: paragraph.id.as_str().to_owned(),
                text: paragraph.text,
            })
            .collect(),
    }))
}
