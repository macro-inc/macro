//! The first collaborative snapshot of an uploaded DOCX, written exactly as
//! the web editor writes it when it seeds a document
//! (`docx_engine::collab::loro::write_state`). Block ids are assigned in
//! document order, so every peer that seeds the same upload derives the same
//! ids and only one seed is ever stored.

use docx_engine::Document;
use docx_engine::collab::loro::write_state;
use loro::LoroDoc;

/// The Loro snapshot of `docx` as the editor's shared document.
pub fn seed_snapshot(docx: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    let state = Document::open(docx)?.collab_state()?;
    let doc = LoroDoc::new();
    write_state(&doc, &state)?;
    Ok(doc.export(loro::ExportMode::Snapshot)?)
}
