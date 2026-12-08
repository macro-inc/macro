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
    /// Google could not search every corpus; the page may be missing items.
    #[serde(default)]
    pub incomplete_search: bool,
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
    pub capabilities: Option<WireCapabilities>,
}

/// `capabilities(canDownload)`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WireCapabilities {
    pub can_download: Option<bool>,
}

/// `files/{id}?fields=size,trashed,capabilities/canDownload`.
#[derive(Debug, Deserialize)]
pub(super) struct WireCurrent {
    /// Drive sends int64 as a decimal string.
    pub size: Option<String>,
    /// In the trash, its own or inherited from a folder: Drive still
    /// serves it by id until it is deleted for good.
    #[serde(default)]
    pub trashed: bool,
    pub capabilities: Option<WireCapabilities>,
}

impl WireCurrent {
    /// Whether Google lets the user download it; `false` when unsaid.
    pub fn can_download(&self) -> bool {
        self.capabilities
            .as_ref()
            .is_some_and(|capabilities| capabilities.can_download == Some(true))
    }

    /// Its size, when Drive gives one.
    pub fn size(&self) -> Result<Option<u64>, import_drive_core::DriveError> {
        super::size(self.size.as_deref())
    }
}
