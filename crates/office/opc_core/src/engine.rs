//! Shared zero-I/O format engine contract built on `LoroDoc` CRDT state.

use std::error::Error;

use loro::LoroDoc;
use serde::{Deserialize, Serialize};

use crate::asset::AssetStore;
use crate::types::PartPath;

/// Generic summary returned by [`OfficeEngine::apply_edit`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditSummary {
    /// Canonical OPC parts touched by the edit.
    pub touched_parts: Vec<PartPath>,
    /// Opaque engine/document version identifier after applying the edit.
    pub version: String,
}

/// Pure, zero-I/O contract implemented by OOXML format engines (`.docx`, `.pptx`, `.xlsx`).
///
/// Implementations convert between OPC archive bytes and collaborative [`LoroDoc`] state,
/// apply typed format edits, and project read views without performing network or disk I/O.
pub trait OfficeEngine {
    /// Format-specific edit operation type.
    type EditOp;
    /// Format-specific read projection derived from a [`LoroDoc`].
    type Projection;
    /// Format-specific error type.
    type Error: Error + Send + Sync + 'static;

    /// Stable format identifier (for example `"docx"`, `"pptx"`, `"xlsx"`).
    fn format_id(&self) -> &'static str;

    /// Imports an OPC package into a new [`LoroDoc`], offloading binary assets to `assets`.
    fn import(
        &self,
        package_bytes: &[u8],
        assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error>;

    /// Exports a [`LoroDoc`] back to valid OPC archive bytes, materializing assets from `assets`.
    fn export(&self, doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error>;

    /// Applies a single edit operation to `doc` and returns which parts were affected.
    fn apply_edit(
        &self,
        doc: &LoroDoc,
        op: &Self::EditOp,
        assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error>;

    /// Projects a read-only view from the current CRDT state in `doc`.
    fn project(&self, doc: &LoroDoc) -> Result<Self::Projection, Self::Error>;
}

#[cfg(test)]
mod test;
