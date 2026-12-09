//! A Word document's live paragraphs as DSS serves them to search
//! (`GET /internal/documents/{id}/live-word-blocks`). Free of the Word engine,
//! so readers build without it.

/// One paragraph of a Word document's live copy: its block id and text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct LiveWordBlock {
    /// The paragraph's block id, stable while the paragraph exists.
    pub id: String,
    /// Its plain text.
    pub text: String,
}

/// A Word document's live paragraphs in document order.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct LiveWordBlocks {
    /// Body paragraphs, tables' included, in document order.
    pub blocks: Vec<LiveWordBlock>,
}
