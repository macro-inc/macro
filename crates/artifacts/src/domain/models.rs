//! Artifact versions and the requests that make them.

use std::collections::{BTreeMap, BTreeSet};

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

/// The database a version declares the artifact keeps its own data in.
///
/// On the wire it is `true`, for a database of the artifact's own, created
/// at the first save that declares one, or the id of a database the
/// artifact's owner owns. Either way the choice is fixed once made: every
/// stored version names, by id, the database the artifact keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactDatabaseDeclaration)
)]
#[serde(untagged)]
pub enum DatabaseDeclaration {
    /// The database with this id.
    Id(uuid::Uuid),
    /// `true`: a database of the artifact's own. `false` declares nothing
    /// and is refused; leave the field out instead.
    Own(bool),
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
    pub database: Option<DatabaseDeclaration>,
    /// The reads the owner shares with everyone who can open it, by the name
    /// the page asks for. Declaring one shares nothing: it waits until the
    /// artifact's owner approves it.
    #[serde(default)]
    pub shared: BTreeMap<String, SharedReadDeclaration>,
    /// The owner's routines a page may ask to run now, by the name the page
    /// asks for. Declaring one runs nothing: it waits until the artifact's
    /// owner approves it.
    #[serde(default)]
    pub refresh: BTreeMap<String, RefreshDeclaration>,
    /// The connected apps the page calls as its viewer, by catalog slug.
    /// Macro's frame refuses any other app, names these in the viewer's
    /// consent, and asks a viewer to connect the ones they have not.
    #[serde(default)]
    pub apps: BTreeSet<String>,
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

/// One routine a version asks its owner to let pages run: the routine, and
/// the shortest time between its runs a page may ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "inbound",
    derive(utoipa::ToSchema),
    schema(as = ArtifactRefreshDeclaration)
)]
#[serde(rename_all = "camelCase")]
pub struct RefreshDeclaration {
    /// The routine (scheduled action) a page may ask to run.
    pub routine: uuid::Uuid,
    /// The shortest time between runs, in seconds, measured from the
    /// routine's latest run whatever started it.
    pub gap_seconds: u32,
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
    /// The agent session that made it, if any: a new artifact starts shared
    /// with the channel that session was started in.
    pub origin_session: Option<uuid::Uuid>,
}

/// A request to remix an artifact: a new one, owned by whoever remixes it,
/// with the current version's files and declarations, an empty copy of its
/// database's structure, and none of its approvals, data or sharing.
#[derive(Debug, Clone, PartialEq)]
pub struct RemixArtifact {
    /// The new artifact's name; "<name> remix" when omitted.
    pub name: Option<String>,
    /// The agent session that remixed it, if any: like a new artifact, a
    /// remix starts shared with the channel that session was started in.
    pub origin_session: Option<uuid::Uuid>,
}

/// The artifact and version an artifact was remixed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemixOrigin {
    /// The artifact it was copied from; `None` once that one is deleted.
    pub document_id: Option<String>,
    /// The version copied.
    pub version: VersionNumber,
}

/// An artifact with the version it serves.
#[derive(Debug, Clone, PartialEq)]
pub struct Artifact {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// The database it keeps its own data in, when it has one.
    pub database_id: Option<uuid::Uuid>,
    /// Where it was remixed from, when it is a remix.
    pub remixed_from: Option<RemixOrigin>,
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

/// What a visitor on a public link gets: the artifact's name and its current
/// version, with a content token that names no person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisitorView {
    /// The artifact's name, for the public page's title.
    pub name: String,
    /// The current version, in the frame.
    pub view: ArtifactView,
}

/// How someone who can open an artifact sees it.
///
/// A public link lets anyone open it, but it is not a decision to let a
/// stranger's page read as them. So among the signed in, members of the
/// owner's team (the organization) and people with a grant of their own (by
/// name, channel or team) get their own view, at their level; everyone else
/// who arrived by the public link, and everyone signed out, gets the
/// visitor's view: the page and its shared reads, with nothing run as them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// Their own view, as themselves.
    Viewer,
    /// The visitor's view, the same for everyone.
    Visitor,
}

/// What decides whether an artifact's public link serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicLinkFacts {
    /// Its link is shared with anyone who has it.
    pub link_is_public: bool,
    /// The owner's team allows public artifact links.
    pub team_allows: bool,
}

impl PublicLinkFacts {
    /// Whether the public page serves: the link is public and the owner's
    /// team allows it. Turning the team's switch off stops every page.
    pub fn serves(self) -> bool {
        self.link_is_public && self.team_allows
    }
}

/// A team's artifact policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TeamArtifactSettings {
    /// Whether an artifact its members own may be shared with anyone who has
    /// the link. Off by default.
    pub public_links_enabled: bool,
}

/// A visitor's report of a public page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReport {
    /// The report.
    pub id: uuid::Uuid,
    /// The artifact reported.
    pub document_id: String,
    /// The version the visitor was shown.
    pub version: VersionNumber,
    /// What the visitor said is wrong.
    pub reason: String,
}

/// An open report, as the review queue lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenReport {
    /// The report.
    pub id: uuid::Uuid,
    /// The artifact reported.
    pub document_id: String,
    /// The artifact's name.
    pub name: String,
    /// The version the visitor was shown.
    pub version: VersionNumber,
    /// What the visitor said is wrong.
    pub reason: String,
    /// When it was made.
    pub created_at: DateTime<Utc>,
}

/// What reviewing an artifact's open reports does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportDecision {
    /// Turn the artifact's link off, so its public page stops serving.
    TakeDown,
    /// Leave the page as it is.
    Dismiss,
}
