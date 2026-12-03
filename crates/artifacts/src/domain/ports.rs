//! What the artifact service needs from the outside.

use std::future::Future;

use bot_id::BotId;
use databases::domain::models::{AppliedOps, OpBatch, Viewer};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::CreationPrincipal;

use models_permissions::share_permission::access_level::AccessLevel;

use crate::domain::error::ArtifactError;
use crate::domain::models::{
    ArtifactVersion, NewReport, OpenReport, PublicLinkFacts, RemixOrigin, TeamArtifactSettings,
    VersionNumber, VersionSummary,
};

/// Told of every version saved, after it is stored: shared reads tell the
/// owner when someone else asks to share data.
pub trait VersionSaved: Send + Sync + 'static {
    /// `version` was saved from `base` (`None` for an artifact's first
    /// version). Failures are the listener's to log: the save stands.
    fn saved(
        &self,
        base: Option<&ArtifactVersion>,
        version: &ArtifactVersion,
    ) -> impl Future<Output = ()> + Send;
}

impl<T: VersionSaved> VersionSaved for std::sync::Arc<T> {
    async fn saved(&self, base: Option<&ArtifactVersion>, version: &ArtifactVersion) {
        T::saved(self, base, version).await
    }
}

/// Both listen, one after the other: shared reads and refreshes each tell
/// the owner what waits for them.
impl<A: VersionSaved, B: VersionSaved> VersionSaved for (A, B) {
    async fn saved(&self, base: Option<&ArtifactVersion>, version: &ArtifactVersion) {
        self.0.saved(base, version).await;
        self.1.saved(base, version).await;
    }
}

/// Nobody listens.
impl VersionSaved for () {
    async fn saved(&self, _base: Option<&ArtifactVersion>, _version: &ArtifactVersion) {}
}

/// The saved versions of artifacts.
pub trait ArtifactVersions: Send + Sync + 'static {
    /// The highest version number of `document_id`, or `None` before its
    /// first save.
    fn current_number(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<VersionNumber>, ArtifactError>> + Send;

    /// Version `number` of `document_id`.
    fn version(
        &self,
        document_id: &str,
        number: VersionNumber,
    ) -> impl Future<Output = Result<Option<ArtifactVersion>, ArtifactError>> + Send;

    /// Every version of `document_id`, newest first.
    fn summaries(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<VersionSummary>, ArtifactError>> + Send;

    /// Save `version` when `version.number - 1` is the current number (0
    /// before the first save). Returns false, storing nothing, when another
    /// save got there first.
    fn insert_next(
        &self,
        version: &ArtifactVersion,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;
}

/// The bytes of artifact files, stored once per artifact under their hash.
pub trait ArtifactObjects: Send + Sync + 'static {
    /// Store `bytes` as `sha256` for `document_id`. Storing the same content
    /// again is harmless.
    fn put(
        &self,
        document_id: &str,
        sha256: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The bytes stored as `sha256` for `document_id`.
    fn get(
        &self,
        document_id: &str,
        sha256: &str,
    ) -> impl Future<Output = Result<bytes::Bytes, ArtifactError>> + Send;

    /// Store the bytes `from_document_id` stores as `sha256` for
    /// `to_document_id` too, as a remix copies its files. Copying the same
    /// content again is harmless.
    fn copy(
        &self,
        from_document_id: &str,
        to_document_id: &str,
        sha256: &str,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}

/// The document an artifact is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactDocument {
    /// Its id.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// The person who owns it; `None` when a team does. Only this person may
    /// share data through it, and its own database is theirs.
    pub owner: Option<MacroUserIdStr<'static>>,
    /// Whether it is in the trash. Access through it to its database ends
    /// there, and its public link stops serving.
    pub trashed: bool,
}

/// The documents domain, for an artifact's document.
pub trait ArtifactDocuments: Send + Sync + 'static {
    /// Create an artifact document for `principal`, with link sharing off
    /// whatever the team's default, recording its creation as every created
    /// document records it.
    fn create(
        &self,
        principal: &CreationPrincipal,
        name: &str,
        project_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<ArtifactDocument, ArtifactError>> + Send;

    /// Remove a document whose first version could not be saved, so a failed
    /// create leaves nothing behind.
    fn discard(&self, document_id: &str) -> impl Future<Output = ()> + Send;

    /// The artifact document `document_id`, or `None` when it does not exist
    /// or is another kind of document.
    fn get(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<ArtifactDocument>, ArtifactError>> + Send;

    /// The highest level `user` holds on `document_id` from grants alone (to
    /// them, a channel or a team), as `ArtifactAccess::granted_level` reads
    /// it; `None` when only the link lets them in.
    fn granted_level(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, ArtifactError>> + Send;

    /// Turn off `document_id`'s link sharing, as its owner would in the share
    /// dialog. The caller has decided it may.
    fn turn_off_link(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}

/// What attaching a database to an artifact found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attached {
    /// The database is now the artifact's.
    Now,
    /// The artifact already keeps this database; nothing changed.
    Already(uuid::Uuid),
    /// Another artifact keeps that database.
    ToAnother,
}

/// The `artifacts` table: one row per artifact, for what a document does not
/// hold.
pub trait ArtifactRecords: Send + Sync + 'static {
    /// Record a new artifact, and the artifact and version it was remixed
    /// from when it is a remix. Recording one again changes nothing.
    fn insert(
        &self,
        document_id: &str,
        remixed_from: Option<&RemixOrigin>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Where `document_id` was remixed from, when it is a remix.
    fn remix_origin(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<RemixOrigin>, ArtifactError>> + Send;

    /// Share new artifact `document_id` at "Can use" with the channel agent
    /// session `session_id` was started in, and return that channel. A
    /// private chat with one's own agent, or a session started outside a
    /// channel, shares nothing (`None`).
    fn share_with_origin_channel(
        &self,
        document_id: &str,
        session_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, ArtifactError>> + Send;

    /// The database `document_id` keeps its own data in, if any.
    fn database(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<uuid::Uuid>, ArtifactError>> + Send;

    /// Make `database_id` the artifact's database when it has none. An
    /// artifact never changes its database once it has one.
    fn attach_database(
        &self,
        document_id: &str,
        database_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Attached, ArtifactError>> + Send;
}

/// Team policy for artifacts and what decides whether a public link serves.
pub trait ArtifactPolicies: Send + Sync + 'static {
    /// Whether `document_id`'s link is public and its owner's team allows
    /// public links, or `None` when it is not an artifact.
    fn public_link(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<PublicLinkFacts>, ArtifactError>> + Send;

    /// `team_id`'s settings; the defaults when it has never changed them.
    fn team_settings(
        &self,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<TeamArtifactSettings, ArtifactError>> + Send;

    /// Store `team_id`'s settings.
    fn set_team_settings(
        &self,
        team_id: uuid::Uuid,
        settings: TeamArtifactSettings,
    ) -> impl Future<Output = Result<TeamArtifactSettings, ArtifactError>> + Send;

    /// Whether `user` belongs to the team artifact `document_id`'s owner
    /// belongs to: the owner's organization.
    fn in_owner_team(
        &self,
        document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Whether artifact `document_id`'s owner belongs to `team_id`.
    fn owned_in_team(
        &self,
        document_id: &str,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;
}

/// Reports of public pages, and the queue they wait in.
pub trait ArtifactReports: Send + Sync + 'static {
    /// Store a report.
    fn insert_report(
        &self,
        report: &NewReport,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The open reports of artifacts owned in `team_id`, newest first.
    fn open_reports(
        &self,
        team_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Vec<OpenReport>, ArtifactError>> + Send;

    /// Close every open report of `document_id`, by `resolved_by`. Returns
    /// how many it closed.
    fn resolve_reports(
        &self,
        document_id: &str,
        resolved_by: &str,
    ) -> impl Future<Output = Result<u64, ArtifactError>> + Send;
}

/// The databases artifacts keep their own data in. Writes are the artifact's
/// own: the caller has checked the viewer's level on the artifact, and the
/// database's sharing is not consulted.
pub trait ArtifactDatabases: Send + Sync + 'static {
    /// Create a database for `owner`, made for them by `acting_bot` when a
    /// bot acts. Returns its id.
    fn create(
        &self,
        owner: &MacroUserIdStr<'static>,
        acting_bot: Option<BotId>,
        name: &str,
    ) -> impl Future<Output = Result<uuid::Uuid, ArtifactError>> + Send;

    /// Create a database for `owner` shaped like `source`: its tables,
    /// columns, options and views, with no rows. `acting_bot` is the bot
    /// acting for the owner, if any. Returns its id. The caller has decided
    /// the owner may read `source`'s structure.
    fn duplicate_structure(
        &self,
        source: uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
        acting_bot: Option<BotId>,
        name: &str,
    ) -> impl Future<Output = Result<uuid::Uuid, ArtifactError>> + Send;

    /// Copy each of `queries` saved against `source` into `copy`, saved by
    /// `owner`, who must be able to see `copy`. Returns each copied query
    /// with its copy; a query saved against another database, or gone, is
    /// left out. The caller has decided the owner may read `source`'s
    /// queries.
    fn duplicate_queries(
        &self,
        source: uuid::Uuid,
        copy: uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
        queries: Vec<uuid::Uuid>,
    ) -> impl Future<Output = Result<Vec<(uuid::Uuid, uuid::Uuid)>, ArtifactError>> + Send;

    /// Who owns `database_id`, or `None` when it does not exist.
    fn owner_of(
        &self,
        database_id: uuid::Uuid,
    ) -> impl Future<Output = Result<Option<String>, ArtifactError>> + Send;

    /// Remove a database this service created that no artifact kept.
    fn discard(&self, database_id: uuid::Uuid) -> impl Future<Output = ()> + Send;

    /// Apply a batch of row inserts, updates and deletes to `database_id` as
    /// `viewer`, refusing any other op.
    fn apply_rows(
        &self,
        database_id: uuid::Uuid,
        viewer: Viewer,
        batch: OpBatch,
    ) -> impl Future<Output = Result<AppliedOps, ArtifactError>> + Send;
}

/// Whether artifacts are turned on for a person (the `enable-artifacts`
/// flag). Never an access check: who may open or change an artifact is its
/// document's sharing.
pub trait ArtifactsRollout: Send + Sync + 'static {
    /// Whether `user_id` may create and save artifacts.
    fn enabled_for(&self, user_id: &MacroUserIdStr<'static>) -> impl Future<Output = bool> + Send;
}
