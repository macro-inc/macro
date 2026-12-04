//! What shared reads need from the outside.

use std::future::Future;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::shared_reads::models::{
    ExposingArtifact, QueryRun, QueryTarget, RevokeReason, SharedReadGrant, StoredAnswer,
};

/// Grants and their stored answers.
pub trait SharedReadStore: Send + Sync + 'static {
    /// The live grants of an artifact, by name.
    fn live_grants(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<SharedReadGrant>, ArtifactError>> + Send;

    /// The live grant named `name`.
    fn live_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<SharedReadGrant>, ArtifactError>> + Send;

    /// A grant's stored answer.
    fn answer(
        &self,
        grant_id: Uuid,
    ) -> impl Future<Output = Result<Option<StoredAnswer>, ArtifactError>> + Send;

    /// Store `grant` with its first answer, due again at `due` (`None` when
    /// frozen), in one transaction that revokes as replaced the live grant of
    /// the same name, if any.
    fn approve(
        &self,
        grant: &SharedReadGrant,
        answer: &StoredAnswer,
        due: Option<DateTime<Utc>>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Revoke a live grant and delete its stored answer; `false` when it was
    /// no longer live.
    fn revoke(
        &self,
        grant_id: Uuid,
        reason: RevokeReason,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Replace a live grant's stored answer and release its lease; `false`
    /// when the grant stopped meanwhile.
    fn store_refresh(
        &self,
        grant_id: Uuid,
        answer: &StoredAnswer,
        due: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Try a read again at `due` and release its lease.
    fn defer_refresh(
        &self,
        grant_id: Uuid,
        due: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Make every kept-up-to-date read of `database_id` due now; how many.
    fn database_changed(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<u64, ArtifactError>> + Send;

    /// Revoke every live grant reading `database_id`; how many.
    fn database_deleted(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<u64, ArtifactError>> + Send;

    /// Take up to `limit` reads due by `now`, leased until `lease_until`.
    fn claim_due(
        &self,
        now: DateTime<Utc>,
        lease_until: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<SharedReadGrant>, ArtifactError>> + Send;

    /// The artifacts serving a live read of `database_id`, with those reads'
    /// names.
    fn exposing(
        &self,
        database_id: Uuid,
    ) -> impl Future<Output = Result<Vec<ExposingArtifact>, ArtifactError>> + Send;
}

/// Saved queries and the databases they read, as one person can see them.
pub trait SharedQueries: Send + Sync + 'static {
    /// The database `query_id` reads, when `user` can read the query and
    /// view that database now.
    fn target(
        &self,
        user: &MacroUserIdStr<'static>,
        query_id: Uuid,
    ) -> impl Future<Output = Result<Option<QueryTarget>, ArtifactError>> + Send;

    /// Run `query_id` as `user`, over its own database alone and capped at
    /// view.
    fn run(
        &self,
        user: &MacroUserIdStr<'static>,
        query_id: Uuid,
    ) -> impl Future<Output = Result<QueryRun, ArtifactError>> + Send;

    /// Whether `user` holds Owner on `database_id`.
    fn owns_database(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// Whether `user` can view `database_id`.
    fn can_view_database(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// A database's name, whoever asks: the Access tab names what is shared.
    fn database_name(
        &self,
        database_id: Uuid,
    ) -> impl Future<Output = Result<Option<String>, ArtifactError>> + Send;
}

/// People: names, teams and who can open what.
pub trait SharedReadPeople: Send + Sync + 'static {
    /// How the Access tab names `user`.
    fn name(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<String, ArtifactError>> + Send;

    /// The team `user` is on.
    fn team_of(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Option<Uuid>, ArtifactError>> + Send;

    /// Everyone the artifact is shared with now, by name, team or channel.
    fn artifact_audience(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<String>, ArtifactError>> + Send;

    /// Everyone who can open the database now.
    fn database_audience(
        &self,
        database_id: Uuid,
    ) -> impl Future<Output = Result<Vec<String>, ArtifactError>> + Send;
}

/// Tells an artifact's owner that a read waits for their approval.
pub trait SharedReadNotices: Send + Sync + 'static {
    /// `actor` (or the bot acting for them) added or changed the reads
    /// `names` of `document_id`, which wait for `owner`. `actor` is `None`
    /// when the owner's own agent made the change: the notice then names no
    /// sender, because the inbox never tells a sender about their own
    /// change. Failures are the adapter's to log.
    fn waiting(
        &self,
        owner: &MacroUserIdStr<'static>,
        actor: Option<&MacroUserIdStr<'static>>,
        document_id: &str,
        document_name: &str,
        names: &[String],
    ) -> impl Future<Output = ()> + Send;
}
