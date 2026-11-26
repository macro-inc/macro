//! A user's Google Drive (My Drive) as a reviewed import reads it.

use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

/// A Drive file or folder id: Google's URL-safe base64-like token.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FileId(String);

impl FileId {
    /// The id as Drive writes it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for FileId {
    type Error = DriveError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if !value.is_empty()
            && value.len() <= 128
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            Ok(Self(value))
        } else {
            Err(DriveError::Decode("a Drive file id is malformed".into()))
        }
    }
}

impl From<FileId> for String {
    fn from(value: FileId) -> Self {
        value.0
    }
}

impl std::fmt::Display for FileId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a Drive item is, from its MIME type.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::AsRefStr, strum::Display,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ItemKind {
    /// A folder.
    Folder,
    /// A Google Doc.
    Document,
    /// A Google Sheet.
    Spreadsheet,
    /// A Google Slides deck.
    Presentation,
    /// A shortcut to another item.
    Shortcut,
    /// Any other Google-native type (Forms, Drawings, Sites, Maps, Jamboards):
    /// no file to download and no export the importer uses.
    OtherGoogle,
    /// An uploaded file with bytes of its own (PDF, image, docx, zip, …).
    File,
}

impl ItemKind {
    /// The kind of an item with this MIME type.
    pub fn from_mime_type(mime_type: &str) -> Self {
        match mime_type {
            "application/vnd.google-apps.folder" => Self::Folder,
            "application/vnd.google-apps.document" => Self::Document,
            "application/vnd.google-apps.spreadsheet" => Self::Spreadsheet,
            "application/vnd.google-apps.presentation" => Self::Presentation,
            "application/vnd.google-apps.shortcut" => Self::Shortcut,
            other if other.starts_with("application/vnd.google-apps.") => Self::OtherGoogle,
            _ => Self::File,
        }
    }
}

/// One item under My Drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Drive id; globally unique, so it is the item's ledger key.
    pub id: FileId,
    /// The name Drive shows.
    pub name: String,
    /// What it is.
    pub kind: ItemKind,
    /// Its MIME type as Drive reports it.
    pub mime_type: String,
    /// The folder it is in; `None` for an item directly in My Drive.
    pub parent: Option<FileId>,
    /// Size in bytes, for uploaded files only (Google-native items have none).
    pub size: Option<u64>,
    /// Created, RFC 3339.
    pub created: Option<String>,
    /// Last modified, RFC 3339.
    pub modified: Option<String>,
}

/// Everything in the user's My Drive tree, parents before children.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    /// The id of My Drive's root folder. Not itself an item.
    pub root: FileId,
    /// Items reachable from the root, breadth first, siblings by name.
    pub items: Vec<Item>,
    /// Items the account can see that are not in My Drive (shared with the
    /// user but never added, or in shared drives): counted, not imported.
    pub outside_my_drive: usize,
    /// Items skipped, with a reason. Never names.
    pub warnings: Vec<String>,
}

/// Items listed so far, for planning progress.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadProgress {
    /// Items listed.
    pub items: usize,
}

/// The format a Google-native item is exported to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ExportFormat {
    /// Markdown, for Docs.
    Markdown,
    /// An Excel workbook, for Sheets.
    Xlsx,
    /// A PowerPoint deck, for Slides.
    Pptx,
}

impl ExportFormat {
    /// The MIME type Drive's export takes.
    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Markdown => "text/markdown",
            Self::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Pptx => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
        }
    }

    /// The format an item of `kind` is exported to, if it is exported.
    pub fn for_kind(kind: ItemKind) -> Option<Self> {
        match kind {
            ItemKind::Document => Some(Self::Markdown),
            ItemKind::Spreadsheet => Some(Self::Xlsx),
            ItemKind::Presentation => Some(Self::Pptx),
            ItemKind::Folder | ItemKind::Shortcut | ItemKind::OtherGoogle | ItemKind::File => None,
        }
    }
}

/// Reading a Drive failed. Nothing partial is returned.
#[derive(Debug, thiserror::Error)]
pub enum DriveError {
    /// The user has no enabled Google Drive connection, or it needs reconnecting.
    #[error("Google Drive is not connected")]
    NotConnected,
    /// The connection's grant does not cover reading the Drive.
    #[error("The Google Drive connection may not read files; reconnect it with Drive access")]
    MissingScope,
    /// Google would not export the item because it is too large.
    #[error("Google Drive would not export this file because it is too large")]
    ExportTooLarge,
    /// The item is larger than the import allows.
    #[error("The file is {bytes} bytes, over the {limit}-byte import limit")]
    TooLarge {
        /// Its size.
        bytes: u64,
        /// The limit it broke.
        limit: u64,
    },
    /// Drive kept answering 429, 403 rate limits or 5xx after every retry.
    #[error("Google Drive is unavailable or rate limited; try again later")]
    Unavailable,
    /// Drive rejected a fixed read.
    #[error("Google Drive request failed ({status}): {message}")]
    Upstream {
        /// HTTP status.
        status: u16,
        /// Bounded provider explanation.
        message: String,
    },
    /// A malformed response or a repeating cursor.
    #[error("Invalid Google Drive response: {0}")]
    Decode(String),
    /// The connection lookup or the call through it failed.
    #[error("Google Drive transport failed: {0}")]
    Transport(rootcause::Report),
}

/// Reads a user's connected Google Drive. Object-safe so the durable import
/// engine can hold it without a type parameter.
#[async_trait]
pub trait DriveConnections: Send + Sync + 'static {
    /// Whether the user has a Google Drive connection to read through. Reads
    /// nothing from Drive.
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, DriveError>;

    /// List every item in the user's My Drive, reporting counts as pages arrive.
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Inventory, DriveError>;

    /// Export a Google-native item.
    async fn export(
        &self,
        user: &MacroUserIdStr<'static>,
        file: &FileId,
        format: ExportFormat,
    ) -> Result<Vec<u8>, DriveError>;

    /// Download an uploaded file's bytes, refusing more than `limit` bytes.
    async fn download(
        &self,
        user: &MacroUserIdStr<'static>,
        file: &FileId,
        limit: u64,
    ) -> Result<Vec<u8>, DriveError>;
}
