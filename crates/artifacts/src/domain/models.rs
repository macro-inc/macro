//! Artifact versions and the requests that make them.

use std::collections::BTreeMap;

use bot_id::BotId;
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

/// A version's number: 1 for the first save, one more for each save after.
pub type VersionNumber = u32;

/// The runtime contract a version pins. The serving edge injects the stub
/// for exactly this contract, so a page keeps the runtime it was written for
/// after a newer one ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactRuntimeVersion)
)]
pub enum RuntimeVersion {
    /// The first contract: `window.macro` with the theme and the frame's
    /// message channel.
    #[serde(rename = "1")]
    V1,
    /// The SDK: `window.macro` is the SDK client over a transport to the
    /// frame, with the viewer, props, shared reads and links.
    #[default]
    #[serde(rename = "2")]
    V2,
}

impl RuntimeVersion {
    /// The contract's name, as stored and as it appears in the stub's path.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V1 => "1",
            Self::V2 => "2",
        }
    }

    /// The contract stored as `name`, if this build knows it.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "1" => Some(Self::V1),
            "2" => Some(Self::V2),
            _ => None,
        }
    }
}

/// One stored file of a version. The bytes live once per artifact, under
/// their SHA-256, so a file unchanged across versions is stored once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactStoredFile)
)]
#[serde(rename_all = "camelCase")]
pub struct StoredFile {
    /// Lowercase hex SHA-256 of the bytes.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
    /// The content type it is served with, chosen from its extension.
    pub content_type: String,
}

/// A named entry point into a version: a page a host can open on its own,
/// such as one screen of a flow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactScene)
)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    /// Slug, unique within the version.
    pub id: String,
    /// What a person sees in the scene picker.
    pub title: String,
    /// The HTML file the scene opens.
    pub path: String,
}

/// The type of a property a host sets when it embeds the artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactPropDeclaration)
)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PropDeclaration {
    /// Free text.
    String,
    /// A number.
    Number,
    /// True or false.
    Boolean,
    /// A Macro entity, such as a project, chosen by whoever embeds it.
    Entity {
        /// The entity type, as Macro names it (`project`, `document`, …).
        // Named again here because the OpenAPI schema ignores
        // `rename_all_fields`, and generated clients must match the wire.
        #[serde(rename = "entityType")]
        entity_type: String,
    },
}

/// What a version declares to Macro before its page runs. It never lists the
/// calls the page makes: those run as the viewer and are limited by the
/// viewer's level, not by a declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactDeclares)
)]
#[serde(rename_all = "camelCase")]
pub struct Declares {
    /// Typed inputs set by whoever embeds the artifact.
    #[serde(default)]
    pub props: BTreeMap<String, PropDeclaration>,
    /// The artifact's own database, when it keeps data.
    #[serde(default)]
    pub database: Option<uuid::Uuid>,
    /// The reads the owner shares with everyone who can open it, by the name
    /// the page asks for. Declaring one shares nothing: it waits until the
    /// artifact's owner approves it.
    #[serde(default)]
    pub shared: BTreeMap<String, SharedReadDeclaration>,
    /// Whether the page asks for model calls billed to the owner.
    #[serde(default)]
    pub model_calls: bool,
}

/// One read a version asks its owner to share: a saved query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactSharedReadDeclaration)
)]
#[serde(rename_all = "camelCase")]
pub struct SharedReadDeclaration {
    /// The saved query whose answer is shared.
    pub saved_query: uuid::Uuid,
}

/// Who saved a version: the person, and the bot acting for them when a bot
/// did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publisher {
    /// The person the version is attributed to.
    pub user_id: MacroUserIdStr<'static>,
    /// The bot that saved it for them.
    pub bot_id: Option<BotId>,
}

/// An immutable saved version of an artifact.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtifactVersion {
    /// The artifact document.
    pub document_id: String,
    /// Its number, 1-based and dense.
    pub number: VersionNumber,
    /// Path → stored file.
    pub files: BTreeMap<String, StoredFile>,
    /// Entry points other than `index.html`.
    pub scenes: Vec<Scene>,
    /// The runtime contract it pins.
    pub runtime: RuntimeVersion,
    /// What it declares.
    pub declares: Declares,
    /// What changed, in the publisher's words.
    pub message: Option<String>,
    /// Who saved it.
    pub publisher: Publisher,
    /// When it was saved.
    pub created_at: DateTime<Utc>,
}

/// A version without its files, for the history list.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionSummary {
    /// Its number.
    pub number: VersionNumber,
    /// What changed.
    pub message: Option<String>,
    /// Who saved it.
    pub publisher: Publisher,
    /// When.
    pub created_at: DateTime<Utc>,
    /// How many files it holds.
    pub file_count: u32,
    /// Their total size.
    pub total_size: u64,
}

/// One file of a version as a caller sends it: new bytes, or the hash of
/// bytes this artifact already stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSource {
    /// New content.
    Bytes(Vec<u8>),
    /// Bytes an earlier version of this artifact already stores.
    Stored {
        /// Their SHA-256.
        sha256: String,
    },
}

/// The page a save describes, before it is validated and stored.
#[derive(Debug, Clone, PartialEq)]
pub struct PageInput {
    /// Path → content.
    pub files: BTreeMap<String, FileSource>,
    /// Entry points other than `index.html`.
    pub scenes: Vec<Scene>,
    /// The runtime contract to pin; the current one when omitted.
    pub runtime: RuntimeVersion,
    /// What the version declares.
    pub declares: Declares,
    /// What changed.
    pub message: Option<String>,
}

/// A request to create an artifact with its first version.
#[derive(Debug, Clone, PartialEq)]
pub struct CreateArtifact {
    /// The document name.
    pub name: String,
    /// The folder to file it in.
    pub project_id: Option<uuid::Uuid>,
    /// Version 1.
    pub page: PageInput,
}

/// An artifact with the version it serves.
#[derive(Debug, Clone, PartialEq)]
pub struct Artifact {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// The served version: the highest number.
    pub current: ArtifactVersion,
}

/// A stored file with its bytes, for reading a version back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileContent {
    /// Its path in the version.
    pub path: String,
    /// The stored file.
    pub file: StoredFile,
    /// Its bytes.
    pub bytes: Vec<u8>,
}

/// What a host needs to show one version of an artifact to one viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactView {
    /// The version shown.
    pub version: VersionNumber,
    /// The scene opened, when one was asked for.
    pub scene: Option<String>,
    /// The Macro frame document that holds the page.
    pub frame_url: String,
    /// The page itself, on the artifact's own origin, carrying the token.
    pub page_url: String,
    /// The content token in `page_url`, for renewing it in place.
    pub token: String,
    /// When the token stops working.
    pub expires_at: DateTime<Utc>,
}

/// A file served from an artifact's origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedFile {
    /// The bytes, with the runtime stub injected into HTML.
    pub bytes: bytes::Bytes,
    /// The content type.
    pub content_type: String,
    /// Its entity tag: the stored file's SHA-256, and for HTML also the
    /// runtime injected into it.
    pub etag: String,
}
