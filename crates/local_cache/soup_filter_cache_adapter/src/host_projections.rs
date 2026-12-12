//! Projection composition both cache hosts (`cache-wasm` and the native
//! `graphql_cache_plugin`) share: whether a write reuses what storage holds
//! for its account, a server deletion's projections, and the streamed sync's
//! hooks ([`SoupSyncHooks`]), which compose a synced page and a membership
//! lane's deletions like the hosts' own hydration and server deletions.
//!
//! A sync page never switches the cache's account (cache-core ends the run
//! before composing one for another account), so the sync path needs no host
//! step before an account switch; the browser's queue salvage
//! (`salvage::forget`), which the hosts' ordinary writes run before one, is
//! not needed there.

use crate::mail::ProjectionError;
use crate::{
    SoupFilterCacheAdapterError, WritePassError, WriteResponse,
    authoritative_projection_mutations_for, notification_deletion_updates, write_passes,
};
use cache_core::engine::{Engine, EngineError, PassReads};
use cache_core::predicate::{PredicateIndexStorage, ProjectionMutation};
use cache_core::store::DurableRead;
use cache_core::sync::{SyncHooks, SyncPageWrite, UnrecordedListing, UnrecordedRecords};
use cache_core::value::EntityKey;
use maybe_send::MaybeSync;
use predicate_index::RecordKey;

/// Why projection composition failed; storage errors keep their reset marker.
#[derive(Debug, thiserror::Error)]
pub enum ProjectionFailure<E: std::error::Error + 'static> {
    /// Reading the bound identity failed.
    #[error(transparent)]
    Engine(EngineError<E>),
    /// Invalid GraphQL input or notification evidence.
    #[error(transparent)]
    Adapter(SoupFilterCacheAdapterError),
    /// The notification, Mail or property pass failed.
    #[error(transparent)]
    Passes(WritePassError<E>),
    /// A deletion's Mail or property projection failed, possibly in storage.
    #[error(transparent)]
    Projection(ProjectionError<E>),
}

/// Whether a write tagged `identity` composes with stored projections: a new
/// viewer's partial writes never compose with the old viewer's data. The
/// engine still owns the atomic identity reset itself.
pub async fn reuses_stored_identity<S: PredicateIndexStorage>(
    engine: &mut Engine<S>,
    identity: Option<&str>,
) -> Result<bool, EngineError<S::Error>> {
    let Some(observed) = identity else {
        return Ok(true);
    };
    let bound = engine.current_identity().await?;
    Ok(bound.as_deref().is_none_or(|bound| bound == observed))
}

/// Projection mutations written atomically with an authoritative response,
/// for an operation the caller already parsed (a streamed sync lane parses
/// its query once per run). Build `response` with
/// [`WriteResponse::with_updates`] when the records are already normalized.
pub async fn write_projections<S>(
    engine: &mut Engine<S>,
    operation: &cache_core::document::Operation,
    response: &WriteResponse<'_>,
    reuse_stored_identity: bool,
) -> Result<Vec<ProjectionMutation>, ProjectionFailure<S::Error>>
where
    S: PredicateIndexStorage,
    for<'a> PassReads<'a, S>: DurableRead<Error = S::Error>,
{
    let projections = authoritative_projection_mutations_for(
        response.schema(),
        operation,
        response.operation(),
        response.data(),
    )
    .map_err(ProjectionFailure::Adapter)?;
    write_passes(engine, response, reuse_stored_identity, projections)
        .await
        .map_err(ProjectionFailure::Passes)
}

/// Projection mutations for records deleted by an explicit server deletion.
pub async fn deletion_projections<S: PredicateIndexStorage>(
    engine: &Engine<S>,
    keys: &[String],
) -> Result<Vec<ProjectionMutation>, ProjectionFailure<S::Error>> {
    let storage = engine.storage();
    let mut projections = notification_deletion_updates(storage, keys, false)
        .await
        .map_err(ProjectionFailure::Adapter)?;
    projections.extend(
        keys.iter()
            .filter_map(|key| RecordKey::new(key.clone()).ok())
            .map(ProjectionMutation::Delete),
    );
    projections.extend(
        crate::properties::deletion_updates(storage, keys)
            .await
            .map_err(ProjectionFailure::Projection)?,
    );
    Ok(crate::properties::current_mutations(projections))
}

/// The clocks a sync run reads, from its host.
pub trait SyncClock {
    /// Monotonic milliseconds, for write timing.
    fn monotonic_ms(&self) -> f64;

    /// Unix milliseconds, for `completedAt`.
    fn wall_clock_ms(&self) -> i64;
}

/// Both hosts' [`SyncHooks`]: a page composes what ordinary hydration of it
/// writes ([`write_projections`]), a membership deletion what a server
/// deletion writes ([`deletion_projections`]); the clocks are the host's.
pub struct SoupSyncHooks<C>(pub C);

impl<S, C> SyncHooks<S> for SoupSyncHooks<C>
where
    S: PredicateIndexStorage + MaybeSync,
    for<'a> PassReads<'a, S>: DurableRead<Error = S::Error>,
    C: SyncClock + MaybeSync,
{
    type Error = ProjectionFailure<S::Error>;

    async fn page_projections(
        &self,
        engine: &mut Engine<S>,
        page: SyncPageWrite<'_>,
    ) -> Result<Vec<ProjectionMutation>, Self::Error> {
        let reuse = reuses_stored_identity(engine, Some(page.identity))
            .await
            .map_err(ProjectionFailure::Engine)?;
        let schema = engine.schema_snapshot();
        let response = WriteResponse::with_updates(
            &schema,
            page.query,
            page.operation_name,
            page.variables,
            page.data,
            page.updates,
        );
        write_projections(engine, page.operation, &response, reuse).await
    }

    async fn deletion_projections(
        &self,
        engine: &mut Engine<S>,
        keys: &[EntityKey<'static>],
    ) -> Result<Vec<ProjectionMutation>, Self::Error> {
        let keys = keys.iter().map(ToString::to_string).collect::<Vec<_>>();
        deletion_projections(engine, &keys).await
    }

    async fn judge_unrecorded(
        &self,
        engine: &mut Engine<S>,
        listing: &UnrecordedListing<'_>,
    ) -> Result<Option<UnrecordedRecords>, Self::Error> {
        crate::crm::judge_unrecorded(engine.storage(), listing)
            .await
            .map_err(|error| ProjectionFailure::Engine(EngineError::Storage(error)))
    }

    fn monotonic_ms(&self) -> f64 {
        self.0.monotonic_ms()
    }

    fn wall_clock_ms(&self) -> i64 {
        self.0.wall_clock_ms()
    }
}
