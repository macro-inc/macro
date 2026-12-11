#![deny(missing_docs)]
//! Part of `import_drive`: the Drive's typed items and the read port.
//!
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
            Err(DriveError::Decode("a Drive file id is malformed"))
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
    /// Size in bytes as Drive lists it; uploaded files have one,
    /// Google-native items may.
    pub size: Option<u64>,
    /// Whether Google lets the user download or export it
    /// (`capabilities.canDownload`); `false` when Drive does not say.
    pub can_download: bool,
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
    /// Items of the user's corpus (`corpora=user`, which leaves shared drives
    /// out) that are not under My Drive's root, such as files shared with
    /// the user but never added: counted, not imported.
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
}

/// Reading a Drive failed. Nothing partial is returned. Every variant's text
/// is Macro's own: no file name, id or Google message is ever carried, so the
/// error is safe in rows, spans and logs.
#[derive(Debug, thiserror::Error)]
pub enum DriveError {
    /// The user has no enabled Google Drive connection, or it needs reconnecting.
    #[error("Google Drive is not connected")]
    NotConnected,
    /// The connection's grant does not cover reading the Drive.
    #[error("The Google Drive connection may not read files; reconnect it with Drive access")]
    MissingScope,
    /// Google no longer accepts the connection's credentials (401): it
    /// needs reconnecting.
    #[error("The Google Drive connection stopped working; reconnect it")]
    AccessLost,
    /// Google refused a value the request sent (400 `invalid`). During a
    /// listing's continuation, unless Google located it elsewhere, it is the
    /// paging token: the listing starts over.
    #[error("Google Drive refused a value in the request")]
    InvalidValue {
        /// Where Google located it: `Some(true)` at the paging token,
        /// `Some(false)` elsewhere, `None` unsaid.
        page_token: Option<bool>,
    },
    /// Google's daily quota for Macro's project ran out
    /// (`dailyLimitExceeded`); it resets the next day.
    #[error("Macro's daily Google Drive quota is used up; try again tomorrow")]
    ProjectQuota,
    /// The listing could not be completed: Google kept rejecting its paging
    /// token or marking pages incomplete after every fresh start.
    #[error("Google Drive could not list the whole Drive; try again later")]
    ListingIncomplete,
    /// Google refuses this item to the user (403 without a quota or scope
    /// reason).
    #[error("Google Drive does not let this account read the file")]
    AccessDenied,
    /// The item is gone or no longer visible to the user.
    #[error("The file is no longer in Google Drive")]
    NotFound,
    /// The owner turned off downloading and copying for the file
    /// (`capabilities.canDownload` is false).
    #[error("The file's owner does not allow downloading it")]
    Restricted,
    /// The item was moved to the trash in Drive after it was planned.
    #[error("It was moved to the trash in Google Drive")]
    Trashed,
    /// Google would not export the item because it is too large.
    #[error("Google Drive would not export this file because it is too large")]
    ExportTooLarge,
    /// The item is larger than the import allows.
    #[error("The file is over the {limit}-byte import limit")]
    TooLarge {
        /// The limit it broke.
        limit: u64,
    },
    /// Drive does not say how large the file is, so it is not downloaded.
    #[error("Google Drive does not say how large the file is")]
    SizeUnknown,
    /// The account's Drive quota stayed exhausted after every retry.
    #[error("Google Drive's quota for this account is used up; try again later")]
    RateLimited,
    /// Drive kept failing (5xx) or could not be reached after every retry,
    /// or kept giving partial listings.
    #[error("Google Drive is unavailable; try again later")]
    Unavailable,
    /// Drive rejected a fixed read with another status.
    #[error("Google Drive request failed ({status})")]
    Upstream {
        /// HTTP status.
        status: u16,
    },
    /// A malformed response or a repeating cursor.
    #[error("Invalid Google Drive response: {0}")]
    Decode(&'static str),
    /// The connection lookup failed. Its report is kept for debugging only.
    #[error("Google Drive could not be reached")]
    Transport(rootcause::Report),
}

/// Reads a user's connected Google Drive. Object-safe so the durable import
/// engine can hold it without a type parameter.
#[async_trait]
pub trait DriveConnections: Send + Sync + 'static {
    /// Whether the user has a Google Drive connection to read through. Reads
    /// nothing from Drive; checked for the user before a job starts.
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, DriveError>;

    /// List every item in the user's My Drive, reporting counts as pages
    /// arrive. Here and below, calls are audited as made by import job `job`.
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Inventory, DriveError>;

    /// Export a Google-native item, after checking with Drive that the user
    /// may still download it ([`DriveError::Restricted`] otherwise). An
    /// export longer than `limit` bytes is never held
    /// ([`DriveError::ExportTooLarge`]).
    async fn export(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        file: &FileId,
        format: ExportFormat,
        limit: u64,
    ) -> Result<Vec<u8>, DriveError>;

    /// Download an uploaded file's bytes, after checking with Drive that the
    /// user may still download it and that its current size is known and at
    /// most `limit`. The body is read only up to `limit` bytes, so a file that
    /// grows past it is refused ([`DriveError::TooLarge`]) without being held.
    async fn download(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        file: &FileId,
        limit: u64,
    ) -> Result<Vec<u8>, DriveError>;
}
