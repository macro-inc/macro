//! Drive v3's JSON shapes, only the fields the importer asks for.

use serde::Deserialize;

/// `files/root?fields=id`.
#[derive(Debug, Deserialize)]
pub(super) struct WireRoot {
    pub id: String,
}

/// One `files.list` page.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WirePage {
    #[serde(default)]
    pub files: Vec<WireFile>,
    pub next_page_token: Option<String>,
}

/// One listed item.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WireFile {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub mime_type: String,
    #[serde(default)]
    pub parents: Vec<String>,
    /// Drive sends int64 as a decimal string.
    pub size: Option<String>,
    pub created_time: Option<String>,
    pub modified_time: Option<String>,
}
