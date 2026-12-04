//! The artifact use cases inbound adapters call.

use std::future::Future;

use chrono::{DateTime, Utc};
use databases::domain::models::{AppliedOps, OpBatch};
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt, MemberTeamRole};
use model_owner::CreationPrincipal;
use models_permissions::share_permission::access_level::{
    CommentAccessLevel, EditAccessLevel, OwnerAccessLevel, ViewAccessLevel,
};

use crate::domain::error::ArtifactError;
use crate::domain::models::{
    Artifact, ArtifactVersion, ArtifactView, Audience, CreateArtifact, FileContent, OpenReport,
    PageInput, RemixArtifact, ReportDecision, ServedFile, TeamArtifactSettings, VersionNumber,
    VersionSummary, VisitorView,
};
use crate::domain::origins::ContentOrigins;

/// Create, save, restore, read back, show and serve artifacts.
pub trait ArtifactsApi: Send + Sync + 'static {
    /// The content domain this service serves.
    fn origins(&self) -> &ContentOrigins;

    /// Create an artifact document for `principal`, link sharing off, with
    /// `request.page` as version 1.
    fn create(
        &self,
        principal: &CreationPrincipal,
        request: CreateArtifact,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Artifact, ArtifactError>> + Send;

    /// Save `page` as the version after `base_version`, which must be the
    /// current one.
    fn publish(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        base_version: VersionNumber,
        page: PageInput,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ArtifactVersion, ArtifactError>> + Send;

    /// Save version `number` again as the version after `base_version`.
    fn restore(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        number: VersionNumber,
        base_version: VersionNumber,
        message: Option<String>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ArtifactVersion, ArtifactError>> + Send;

    /// The artifact and the version it serves.
    fn artifact(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Artifact, ArtifactError>> + Send;

    /// Remix the receipt's artifact for `principal`, who must be the
    /// receipt's caller: a new artifact they own, link sharing off, whose
    /// version 1 is the current version's files and declarations. Its own
    /// database, when the original keeps one, is an empty copy of that one's
    /// structure. Approvals, data, consents and sharing do not come over.
    fn remix(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        principal: &CreationPrincipal,
        request: RemixArtifact,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Artifact, ArtifactError>> + Send;

    /// The artifact's versions, newest first.
    fn versions(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Vec<VersionSummary>, ArtifactError>> + Send;

    /// One version.
    fn version(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        number: VersionNumber,
    ) -> impl Future<Output = Result<ArtifactVersion, ArtifactError>> + Send;

    /// Every file of version `number` with its bytes.
    fn files(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        number: VersionNumber,
    ) -> impl Future<Output = Result<Vec<FileContent>, ArtifactError>> + Send;

    /// What the frame needs to show version `number` (the current one when
    /// `None`) at `scene` to the receipt's viewer.
    fn view(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        number: Option<VersionNumber>,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ArtifactView, ArtifactError>> + Send;

    /// The file at `path` of the version `token` opens on `document_id`'s
    /// origin.
    fn content(
        &self,
        document_id: &str,
        token: &str,
        path: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<ServedFile, ArtifactError>> + Send;

    /// Whether the receipt's caller gets their own view or the visitor's.
    /// Whatever issues a person a view of the artifact, a content token or a
    /// credential, asks this first and refuses a visitor.
    fn audience(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Audience, ArtifactError>> + Send;

    /// Whether the receipt's caller reads the artifact's own database through
    /// it: a grant on the artifact (to them, a channel or a team) lets them,
    /// its link does not. True when the artifact keeps no database.
    fn sees_own_database(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Apply row inserts, updates and deletes to the artifact's own database
    /// for someone who can use it ("Can use", stored as Comment).
    fn apply_database_rows(
        &self,
        receipt: &EntityAccessReceipt<CommentAccessLevel>,
        batch: OpBatch,
    ) -> impl Future<Output = Result<AppliedOps, ArtifactError>> + Send;

    /// What a visitor on `document_id`'s public link sees: its current
    /// version, opened at `scene`, while the link is public and the owner's
    /// team allows public links.
    fn visitor_view(
        &self,
        document_id: &str,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<VisitorView, ArtifactError>> + Send;

    /// What a visitor would see, for the owner before or after the link is
    /// turned on ("View as visitor").
    fn preview_visitor_view(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<VisitorView, ArtifactError>> + Send;

    /// Report the public page at `document_id`, while it serves.
    fn report(
        &self,
        document_id: &str,
        reason: String,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The receipt's team's artifact settings.
    fn team_settings(
        &self,
        receipt: &EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<TeamArtifactSettings, ArtifactError>> + Send;

    /// Change the receipt's team's artifact settings.
    fn update_team_settings(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        settings: TeamArtifactSettings,
    ) -> impl Future<Output = Result<TeamArtifactSettings, ArtifactError>> + Send;

    /// The open reports of public pages owned in the receipt's team.
    fn open_reports(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
    ) -> impl Future<Output = Result<Vec<OpenReport>, ArtifactError>> + Send;

    /// Close the open reports of `document_id`, owned in the receipt's team,
    /// turning its link off when `decision` takes the page down.
    fn review_reports(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        document_id: &str,
        decision: ReportDecision,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;
}
