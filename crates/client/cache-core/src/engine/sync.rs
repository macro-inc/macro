//! Applying streamed sync frames, one call per frame, so hosts can schedule
//! foreground reads between frames. A frame is a bounded amount of work, not
//! always a single write: a page that falls back to the general hydration
//! write saves its lane state after it, and a membership lane's `laneDone`
//! deletes unlisted members in chunks of `DELETE_CHUNK`.
//!
//! A run only applies frames to the cache it began against: `sync_begin`
//! records the engine's reset epoch and authority generation, and
//! `sync_apply_next` fails with [`SyncStreamError::Superseded`] once a clear,
//! a reset or an authority transition (another account, a permission change)
//! renewed either. Every host gets the same rule. A run begun while the
//! cache was bound to no account is superseded too once another write binds
//! one and a page names a different account: that page is from a stale run,
//! and must not reset the cache to its account. A page that itself resets
//! the cache (a page for another account) is written, but saves no lane
//! state, and the run ends at its next frame: its request was planned from
//! the lane state the reset wiped.
//!
//! A page can be read on the server before an edit and applied after the
//! edit's confirmation (the host reads ahead while the cache writes), so a
//! run leaves alone the records a confirmed edit wrote after it began
//! ([`SyncFence`]).

use super::{
    Engine, EngineError, HydrationWriteResult, IdentityState, NetworkWrite, WriteResult, live_query,
};
use crate::calendar::{CalendarCommit, CalendarRangeStorage, CalendarWatermarkUpdate};
use crate::deps::OpId;
use crate::document::{Document, DocumentError, Operation, OperationKind};
use crate::normalize::RecordUpdates;
use crate::predicate::{PredicateIndexStorage, ProjectionMutation};
use crate::revision::Revisioned;
use crate::search::{collect_search_changes, snapshot_search_fields};
use crate::store::{Storage, SyncStorage};
use crate::sync::{
    LaneProgress, StoredSyncLane, SyncEndReason, SyncFrame, SyncLane, SyncLaneDoneReason,
    SyncLaneKind, SyncLaneRow, SyncLaneState, SyncPageResponse, SyncRun, SyncStartArgs,
    SyncStreamError, item_keys, lowest_watermark, page_items, page_watermark,
};
use crate::value::EntityKey;
use maybe_send::MaybeSend;
use serde_json::{Map, Value as Json};
use std::collections::{BTreeSet, HashMap};
use std::convert::Infallible;
use std::sync::Arc;

#[cfg(test)]
mod test;
use thiserror::Error;

/// Stale members deleted per storage transaction, bounding each write.
const DELETE_CHUNK: usize = 1_000;

/// Records server-confirmed edits wrote: a settled mutation's records, a
/// mutation response, records a host invalidated because they changed outside
/// the cache's writes ([`Engine::invalidate_keys`], a push), and records the
/// app fences after an edit made through REST
/// ([`Engine::fence_sync_records`]). Each is kept with the
/// fence it was written under; a run begun under an earlier fence may hold
/// pages the server read before the edit, so its pages leave the record as
/// it is. The next run reads after the edit and writes it again.
///
/// Records are kept only while a run exists: with no run (the streamed sync
/// off, or between runs) an edit fences nothing, and the map stays empty.
#[derive(Debug, Default)]
pub(super) struct SyncFence {
    current: u64,
    records: HashMap<EntityKey<'static>, u64>,
    /// Held by every live [`SyncRun`] (its `fence_token`): more than one
    /// owner means a run exists.
    runs: Arc<()>,
}

impl SyncFence {
    /// Fences `keys` against every run begun before now; nothing while no
    /// run exists.
    pub(super) fn fence(&mut self, keys: impl IntoIterator<Item = EntityKey<'static>>) {
        if Arc::strong_count(&self.runs) == 1 {
            self.records.clear();
            return;
        }
        let mut keys = keys.into_iter().peekable();
        if keys.peek().is_none() {
            return;
        }
        self.current += 1;
        for key in keys {
            self.records.insert(key, self.current);
        }
    }

    /// Whether a run begun under `run` must leave `key` as it is.
    fn holds(&self, run: u64, key: &EntityKey<'static>) -> bool {
        self.records.get(key).is_some_and(|fence| *fence > run)
    }

    /// Forgets the records fenced before a run begun under `run`: runs are
    /// one at a time, so no later run began before them.
    fn forget_before(&mut self, run: u64) {
        self.records.retain(|_, fence| *fence > run);
    }

    /// Forgets every record: the cache they were written to is gone.
    pub(super) fn forget_all(&mut self) {
        self.records.clear();
    }

    /// A run's fence and the token that keeps the fence recording while the
    /// run lives.
    fn begin(&self) -> (u64, Arc<()>) {
        (self.current, Arc::clone(&self.runs))
    }
}

/// Inputs of one page write, for host projection composition.
#[derive(Clone, Copy, Debug)]
pub struct SyncPageWrite<'a> {
    /// Lane query.
    pub query: &'a str,
    /// Lane operation name.
    pub operation_name: Option<&'a str>,
    /// Variables the server executed for this page.
    pub variables: &'a Map<String, Json>,
    /// Page `data`.
    pub data: &'a Json,
    /// `data.user.id`, the write's session identity.
    pub identity: Option<&'a str>,
    /// The lane's operation, parsed once per run.
    pub operation: &'a Operation,
    /// The page normalized once (`normalize` of the lane query, variables and
    /// data), for hosts whose projections read the normalized records.
    pub updates: &'a RecordUpdates,
}

/// What a sync run needs from its host's composition edge: the same
/// projection composition the host uses for ordinary hydration and server
/// deletions, and clocks. The engine itself stays I/O-free.
pub trait SyncHooks<S: Storage> {
    /// Projection composition failure.
    type Error: std::error::Error + 'static;

    /// Projection mutations written atomically with a hydrated page.
    fn page_projections(
        &self,
        engine: &mut Engine<S>,
        page: SyncPageWrite<'_>,
    ) -> impl Future<Output = Result<Vec<ProjectionMutation>, Self::Error>> + MaybeSend;

    /// Projection mutations for records a membership lane deletes, as for a
    /// server cache deletion.
    fn deletion_projections(
        &self,
        engine: &mut Engine<S>,
        keys: &[EntityKey<'static>],
    ) -> impl Future<Output = Result<Vec<ProjectionMutation>, Self::Error>> + MaybeSend;

    /// Monotonic milliseconds, for write timing.
    fn monotonic_ms(&self) -> f64;

    /// Unix milliseconds, for `completedAt`.
    fn wall_clock_ms(&self) -> i64;
}

/// Failure while applying a frame.
#[derive(Debug, Error)]
pub enum SyncWriteError<E: std::error::Error + 'static, H: std::error::Error + 'static> {
    /// The stream or saved state breaks the contract, or a lane failed.
    #[error(transparent)]
    Stream(#[from] SyncStreamError),
    /// The cache write failed.
    #[error("{0}")]
    Engine(#[source] EngineError<E>),
    /// The host's projection composition failed.
    #[error("{0}")]
    Hooks(#[source] H),
}

/// What one applied frame changed, for host fan-out.
#[derive(Debug)]
pub enum SyncApplied {
    /// A page was written through background hydration; publish like a hydrate.
    Hydrated {
        /// Lane id.
        lane: String,
        /// The hydration write.
        result: HydrationWriteResult,
    },
    /// A membership lane deleted records the server no longer lists; publish
    /// like a server cache deletion.
    Deleted {
        /// Lane id.
        lane: String,
        /// Deleted record keys.
        keys: Vec<EntityKey<'static>>,
        /// Revision after the last deletion and the operations that read the keys.
        affected: Revisioned<BTreeSet<OpId>>,
    },
    /// A calendar lane committed its window; publish like a calendar commit.
    CalendarCommitted {
        /// Lane id.
        lane: String,
        /// The commit's write result.
        result: WriteResult,
    },
    /// The frame changed no cached records (sync state only, or nothing).
    Recorded,
}

/// One decoded page frame.
struct SyncPageFrame {
    variables: Map<String, Json>,
    response: SyncPageResponse,
    resume: Option<Json>,
}

/// How [`Engine::sync_write_page`] handled a page.
// Wasm's 32-bit pointers keep the variants within the lint's threshold.
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(
        clippy::large_enum_variant,
        reason = "returned once per page and matched at once, never stored"
    )
)]
enum SyncPageWritten<F> {
    /// Written with its lane state in one transaction.
    Written(HydrationWriteResult),
    /// An identity change or pending optimistic layers: the general network
    /// write must compose it. Nothing was written.
    NeedsNetworkWrite {
        projections: Vec<ProjectionMutation>,
        advance: F,
    },
}

impl<S: SyncStorage + CalendarRangeStorage> Engine<S> {
    /// Starts a run at `started_at_ms` (the host's monotonic clock): its
    /// request carries every lane's saved state and, when the run syncs
    /// calendars, the cache's calendar coverage, from which the server plans
    /// the stream.
    pub async fn sync_begin(
        &self,
        args: &SyncStartArgs,
        started_at_ms: f64,
    ) -> Result<SyncRun, SyncWriteError<S::Error, Infallible>> {
        let reset_epoch = self.reset_epoch;
        let authority = self
            .authority_generation()
            .await
            .map_err(SyncWriteError::Engine)?;
        let saved = self.sync_lane_states().await?;
        let coverage = match args.calendar {
            Some(_) => self
                .storage
                .load_calendar_coverage()
                .await
                .map_err(|error| SyncWriteError::Engine(EngineError::Storage(error)))?,
            None => Vec::new(),
        };
        let identity = self.identity_now().await.map_err(SyncWriteError::Engine)?;
        let mut run = SyncRun::new(args, &saved, &coverage, started_at_ms)?;
        run.reset_epoch = reset_epoch;
        run.authority = authority;
        run.identity = identity;
        let (fence, token) = self.sync_fence.begin();
        run.fence = fence;
        run.fence_token = Some(token);
        Ok(run)
    }
}

impl<S: SyncStorage> Engine<S> {
    /// The account the cache is bound to, without hydrating the engine's
    /// copy of it.
    async fn identity_now(&self) -> Result<Option<String>, EngineError<S::Error>> {
        match &self.identity {
            IdentityState::Bound(identity) => return Ok(Some(identity.clone())),
            IdentityState::Missing => return Ok(None),
            IdentityState::NotHydrated => {}
        }
        let key = EntityKey(super::IDENTITY_META_KEY.into());
        let fetched = self
            .storage
            .get_batch(std::slice::from_ref(&key))
            .await
            .map_err(EngineError::Storage)?;
        Ok(fetched.into_iter().next().flatten().and_then(|record| {
            match record.fields.get(super::IDENTITY_VALUE_FIELD) {
                Some(crate::value::CacheValue::String(identity)) => Some(identity.clone()),
                _ => None,
            }
        }))
    }

    /// The authority generation a run applies under; `None` before the cache
    /// has one.
    async fn authority_generation(&self) -> Result<Option<uuid::Uuid>, EngineError<S::Error>> {
        Ok(self
            .stored_authority()
            .await?
            .map(|authority| authority.generation))
    }

    /// Keeps a sync run begun before now from writing these records back: the
    /// host changed them outside the cache's writes (an edit made through
    /// REST). Unlike [`Engine::invalidate_keys`] it touches nothing else, and
    /// with no run in progress it does nothing at all.
    pub fn fence_sync_records<'k>(
        &mut self,
        keys: impl IntoIterator<Item = &'k EntityKey<'static>>,
    ) {
        self.sync_fence.fence(keys.into_iter().cloned());
    }

    /// Saved state of every lane that has run against this database.
    pub async fn sync_lane_states(
        &self,
    ) -> Result<Vec<SyncLaneState>, SyncWriteError<S::Error, Infallible>> {
        self.storage
            .load_sync_lanes()
            .await
            .map_err(|error| SyncWriteError::Engine(EngineError::Storage(error)))?
            .iter()
            .map(|row| Ok(StoredSyncLane::decode(row)?.state))
            .collect()
    }
}

impl<S> Engine<S>
where
    S: SyncStorage + CalendarRangeStorage + PredicateIndexStorage,
{
    /// Applies the oldest decoded frame of `run`; `None` when none is pending.
    ///
    /// Hydrate and calendar pages are one hydration write each, followed by
    /// the lane's saved state (and, for hydrate lanes, its new members).
    /// Membership pages only collect keys. `laneDone` completes the lane;
    /// a completed membership listing deletes unlisted members of its scopes,
    /// and a calendar lane commits its coverage with the lowest watermark.
    ///
    /// Fails with [`SyncStreamError::Superseded`], before touching the cache,
    /// once the cache was cleared, reset or given a new authority generation
    /// after the run began. A reset its own page made ends it too; a new
    /// generation its own page made without a reset (binding the account of
    /// an authority that already holds a policy) is adopted.
    pub async fn sync_apply_next<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
    ) -> Result<Option<SyncApplied>, SyncWriteError<S::Error, H::Error>> {
        if run.reset_epoch != self.reset_epoch {
            return Err(SyncWriteError::Stream(SyncStreamError::Superseded));
        }
        // A cache with no authority yet gets its first one from the host
        // (`current_authority`), not from a transition; the run adopts it.
        let authority = self
            .authority_generation()
            .await
            .map_err(SyncWriteError::Engine)?;
        match run.authority {
            None => run.authority = authority,
            Some(_) if run.authority != authority => {
                return Err(SyncWriteError::Stream(SyncStreamError::Superseded));
            }
            Some(_) => {}
        }
        self.sync_fence.forget_before(run.fence);
        let Some(frame) = run.pending.pop_front() else {
            return Ok(None);
        };
        if run.end.is_some() {
            return Err(stream("frame after the end frame"));
        }
        let applied = match frame {
            SyncFrame::Lane {
                lane,
                operation_name,
                paging,
                kind,
                pass_started_at,
            } => {
                let query = run.lane_query(&lane, &operation_name)?;
                run.declare(SyncLane {
                    id: lane,
                    query,
                    operation_name: Some(operation_name),
                    paging,
                    kind,
                    pass_started_at,
                })?;
                SyncApplied::Recorded
            }
            SyncFrame::Page {
                lane,
                variables,
                response,
                resume,
                ..
            } => {
                let page = SyncPageFrame {
                    variables,
                    response,
                    resume,
                };
                self.sync_page(run, hooks, &lane, page).await?
            }
            SyncFrame::LaneDone { lane, reason, .. } => {
                self.sync_lane_done(run, hooks, &lane, reason).await?
            }
            SyncFrame::LaneError { lane, message } => {
                sync_lane_error::<S::Error, H::Error>(run, &lane, message)?
            }
            SyncFrame::Waiting | SyncFrame::Unrecognized => SyncApplied::Recorded,
            SyncFrame::End { reason } => {
                run.end = Some(reason);
                if reason == SyncEndReason::Error {
                    return Err(stream("stream ended with an error"));
                }
                SyncApplied::Recorded
            }
        };
        // The run's own write can give the authority a new generation without
        // resetting the cache (a page binding the account of an authority that
        // already holds a policy). Nothing else wrote in between: the engine
        // was borrowed for the whole frame. A reset ends the run instead.
        if run.reset_epoch == self.reset_epoch {
            run.authority = self
                .authority_generation()
                .await
                .map_err(SyncWriteError::Engine)?;
            run.identity = self.identity_now().await.map_err(SyncWriteError::Engine)?;
        }
        Ok(Some(applied))
    }

    async fn sync_page<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
        lane_id: &str,
        frame: SyncPageFrame,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let SyncPageFrame {
            variables,
            response,
            resume,
        } = frame;
        let lane = run.lane(lane_id)?.clone();
        let progress = lane_progress(run, lane_id);
        if progress.done {
            return Err(stream(format!(
                "lane `{lane_id}` sent a page after laneDone"
            )));
        }
        if progress.error.is_some() {
            return Err(stream(format!(
                "lane `{lane_id}` sent a page after it failed"
            )));
        }
        if response
            .errors
            .as_ref()
            .is_some_and(|errors| !errors.is_empty())
        {
            return Ok(refuse_page(run, lane_id, "returned GraphQL errors"));
        }
        let Some(data) = response.data else {
            return Ok(refuse_page(run, lane_id, "has no data"));
        };
        let identity = data
            .get("user")
            .and_then(|user| user.get("id"))
            .and_then(Json::as_str)
            .map(str::to_owned);
        // A cache bound to no account when the run began, and bound since by
        // another write, belongs to that write's account: a page for another
        // one is from a stale run, which must neither reset the cache to it
        // nor list members against it.
        if run.identity.is_none()
            && let Some(observed) = identity.as_deref()
            && let Some(bound) = self.identity_now().await.map_err(SyncWriteError::Engine)?
            && bound != observed
        {
            return Err(SyncWriteError::Stream(SyncStreamError::Superseded));
        }
        let Some(items) = page_items(&data, lane.paging) else {
            return Ok(refuse_page(run, lane_id, "lacks its paging fields"));
        };
        let item_count = items.len() as u64;
        // Calendar lanes record no members, so only they may omit item ids.
        let keys = match lane.kind {
            SyncLaneKind::Calendar { .. } => Vec::new(),
            _ => item_keys(items)?,
        };

        if matches!(lane.kind, SyncLaneKind::Membership { .. }) {
            let progress = lane_progress(run, lane_id);
            progress.pages += 1;
            progress.items += item_count;
            progress.listed.extend(keys);
            return Ok(SyncApplied::Recorded);
        }

        let watermark = match lane.kind {
            SyncLaneKind::Calendar { .. } => page_watermark(&data)?,
            _ => Vec::new(),
        };
        let started = hooks.monotonic_ms();
        let operation = lane_operation::<S::Error, H::Error>(run, &lane)?;
        let mut updates = crate::normalize::normalize(&self.schema, &operation, &variables, &data)
            .map_err(engine_error)?;
        // Records an edit confirmed after the run began keep what it wrote.
        let fenced = updates
            .keys()
            .filter(|key| self.sync_fence.holds(run.fence, key))
            .cloned()
            .collect::<BTreeSet<_>>();
        updates.retain(|key, _| !fenced.contains(key));
        let page = SyncPageWrite {
            query: &lane.query,
            operation_name: lane.operation_name.as_deref(),
            variables: &variables,
            data: &data,
            identity: identity.as_deref(),
            operation: &operation,
            updates: &updates,
        };
        let mut projections = hooks
            .page_projections(self, page)
            .await
            .map_err(SyncWriteError::Hooks)?;
        projections.retain(|mutation| {
            !fenced
                .iter()
                .any(|key| key.as_ref() == mutation.record_key().as_str())
        });
        // The lane's saved state after this page.
        let advance = |mut stored: StoredSyncLane| {
            stored.state.pages += 1;
            stored.state.items += item_count;
            // The server sends `null` whenever no further page of the lane follows
            // in this stream (done, capped, or failed), and on lanes that never
            // resume. Only `laneDone` clears the checkpoint, so an interrupted
            // pass resumes from its last good page.
            if resume.is_some() {
                stored.state.resume = resume.clone();
            }
            let members = match lane.kind {
                SyncLaneKind::Hydrate => keys.clone(),
                _ => {
                    stored.pending_watermark = lowest_watermark([
                        stored.pending_watermark.as_slice(),
                        watermark.as_slice(),
                    ]);
                    Vec::new()
                }
            };
            (stored.encode(), members)
        };
        let result = match self
            .sync_write_page(identity.as_deref(), updates, projections, &lane, advance)
            .await?
        {
            SyncPageWritten::Written(result) => result,
            SyncPageWritten::NeedsNetworkWrite {
                projections,
                advance,
            } => {
                // An identity change or pending optimistic layers: the general
                // network write handles both, then the lane state follows.
                let input = NetworkWrite {
                    query: &lane.query,
                    operation_name: lane.operation_name.as_deref(),
                    variables: &variables,
                    data: &data,
                    identity: identity.as_deref(),
                };
                let result = if fenced.is_empty() {
                    self.hydrate_query_with_projections(
                        input.query,
                        input.operation_name,
                        input.variables,
                        input.data,
                        input.identity,
                        projections,
                    )
                    .await
                } else {
                    match self.normalize_network(None, input) {
                        Ok(mut normalized) => {
                            normalized
                                .result
                                .updates
                                .retain(|key, _| !fenced.contains(key));
                            self.hydrate_normalized_query(input, normalized, projections)
                                .await
                        }
                        Err(error) => Err(error),
                    }
                }
                .map_err(SyncWriteError::Engine)?;
                // The page's own account switch reset a cache bound to another
                // account. The page stays, but the run was planned from the
                // old account's lane state: it saves none and ends at its next
                // frame, and the next run plans from the empty cache.
                if result.write_result.reset {
                    return Ok(SyncApplied::Hydrated {
                        lane: lane.id,
                        result,
                    });
                }
                let (row, members) = advance(self.stored_lane::<H::Error>(&lane).await?);
                self.storage
                    .save_sync_lane(row, members)
                    .await
                    .map_err(storage_error)?;
                result
            }
        };

        let progress = lane_progress(run, lane_id);
        progress.pages += 1;
        progress.items += item_count;
        progress.write_ms += hooks.monotonic_ms() - started;
        Ok(SyncApplied::Hydrated {
            lane: lane.id,
            result,
        })
    }

    async fn sync_lane_done<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
        lane_id: &str,
        reason: SyncLaneDoneReason,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let lane = run.lane(lane_id)?.clone();
        let progress = lane_progress(run, lane_id);
        if progress.done {
            return Err(stream(format!("lane `{lane_id}` finished twice")));
        }
        if progress.error.is_some() {
            return Err(stream(format!(
                "lane `{lane_id}` sent laneDone after it failed"
            )));
        }
        let started = hooks.monotonic_ms();
        let mut stored = self.stored_lane::<H::Error>(&lane).await?;
        let applied = match &lane.kind {
            SyncLaneKind::Hydrate => SyncApplied::Recorded,
            SyncLaneKind::Membership { scopes, refetch } => {
                // Membership lanes run whole every time and save no resume point.
                let progress = lane_progress(run, lane_id);
                stored.state.pages = progress.pages;
                stored.state.items = progress.items;
                let listed = std::mem::take(&mut progress.listed);
                if reason == SyncLaneDoneReason::Complete {
                    let members = self
                        .storage
                        .load_sync_members(scopes)
                        .await
                        .map_err(storage_error)?;
                    let unfetched = *refetch && {
                        let members = members.iter().collect::<BTreeSet<_>>();
                        listed.iter().any(|key| !members.contains(key))
                    };
                    let applied = self
                        .delete_unlisted(hooks, run.fence, &lane.id, scopes, members, &listed)
                        .await?;
                    if unfetched && self.refetch_scopes::<H::Error>(scopes).await? {
                        run.refetch = true;
                    }
                    applied
                } else {
                    SyncApplied::Recorded
                }
            }
            SyncLaneKind::Calendar { coverage } => {
                let links = std::mem::take(&mut stored.pending_watermark);
                // Only a window listed to its end is covered; a capped one
                // still vouches for the watermark of the pages it wrote.
                let coverage = match reason {
                    SyncLaneDoneReason::Complete => coverage.clone(),
                    SyncLaneDoneReason::MaxItems => Vec::new(),
                };
                if coverage.is_empty() && links.is_empty() {
                    SyncApplied::Recorded
                } else {
                    let commit = CalendarCommit {
                        coverage,
                        watermark: (!links.is_empty())
                            .then_some(CalendarWatermarkUpdate::Merge { links }),
                        ..CalendarCommit::default()
                    };
                    let result = self
                        .calendar_commit(&commit)
                        .await
                        .map_err(SyncWriteError::Engine)?;
                    SyncApplied::CalendarCommitted {
                        lane: lane.id.clone(),
                        result,
                    }
                }
            }
        };
        stored.state.completed_at = iso_time(hooks.wall_clock_ms());
        stored.state.watermark = Some(lane.pass_started_at.clone());
        stored.state.resume = None;
        self.storage
            .save_sync_lane(stored.encode(), Vec::new())
            .await
            .map_err(storage_error)?;
        let progress = lane_progress(run, lane_id);
        progress.done = true;
        progress.write_ms += hooks.monotonic_ms() - started;
        Ok(applied)
    }

    /// Deletes the `members` of `scopes` the listing did not include, as
    /// server cache deletions, then drops them from those lanes' members.
    async fn delete_unlisted<H: SyncHooks<S>>(
        &mut self,
        hooks: &H,
        fence: u64,
        lane_id: &str,
        scopes: &[String],
        members: Vec<EntityKey<'static>>,
        listed: &BTreeSet<EntityKey<'static>>,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        // A record an edit confirmed after the run began (restored, rejoined)
        // stays: the listing was read before the edit.
        let stale = members
            .into_iter()
            .filter(|key| !listed.contains(key) && !self.sync_fence.holds(fence, key))
            .collect::<Vec<_>>();
        if stale.is_empty() {
            return Ok(SyncApplied::Recorded);
        }
        let mut affected = Revisioned {
            revision: self.revision,
            value: BTreeSet::new(),
        };
        for chunk in stale.chunks(DELETE_CHUNK) {
            let projections = hooks
                .deletion_projections(self, chunk)
                .await
                .map_err(SyncWriteError::Hooks)?;
            let deleted = self
                .delete_keys_with_projection_changes(chunk, projections)
                .await
                .map_err(SyncWriteError::Engine)?;
            affected.revision = deleted.revision;
            affected.value.extend(deleted.value);
            // Records go first: a failure here leaves members that the next
            // listing deletes again, which is a no-op for absent records.
            self.storage
                .remove_sync_members(scopes, chunk)
                .await
                .map_err(storage_error)?;
        }
        Ok(SyncApplied::Deleted {
            lane: lane_id.to_owned(),
            keys: stale,
            affected,
        })
    }

    /// A complete listing named records no lane of `scopes` delivered: one
    /// newly shared with the viewer, say, which a catch-up pass ("changed
    /// since the watermark") never returns while the record itself is
    /// unchanged. Once every scope lane has completed a pass, their
    /// `watermark` and `completedAt` are cleared so the next run fetches them
    /// whole. While one has not (`documents-recent` holds only the newest
    /// documents until `documents-rest` completes), its pass still delivers
    /// them, so nothing changes. Returns whether it cleared them.
    async fn refetch_scopes<H: std::error::Error + 'static>(
        &mut self,
        scopes: &[String],
    ) -> Result<bool, SyncWriteError<S::Error, H>> {
        let rows = self
            .storage
            .load_sync_lanes()
            .await
            .map_err(storage_error)?;
        let mut completed = Vec::with_capacity(scopes.len());
        for scope in scopes {
            let Some(row) = rows.iter().find(|row| &row.id == scope) else {
                return Ok(false);
            };
            let stored = StoredSyncLane::decode(row)?;
            if stored.state.completed_at.is_none() {
                return Ok(false);
            }
            completed.push(stored);
        }
        for mut stored in completed {
            stored.state.watermark = None;
            stored.state.completed_at = None;
            self.storage
                .save_sync_lane(stored.encode(), Vec::new())
                .await
                .map_err(storage_error)?;
        }
        Ok(true)
    }

    /// Writes one hydrate or calendar page and its lane state (`advance`
    /// maps the saved state to the row and new members to store) in one
    /// storage transaction, doing only what a background page needs. Records
    /// still merge with what is cached (screen loads write the same keys), and
    /// projections and live queries see the write like any authoritative one.
    /// Left out, because hosts publish a sync page only as "hydrated" with its
    /// revision and search buckets: the response projection, field changes,
    /// viewer fields, dependency fan-out, and new hot-tier entries (a
    /// background fill would evict the records open screens use; entries
    /// already hot are refreshed).
    async fn sync_write_page<H, F>(
        &mut self,
        identity: Option<&str>,
        mut updates: RecordUpdates,
        projections: Vec<ProjectionMutation>,
        lane: &SyncLane,
        advance: F,
    ) -> Result<SyncPageWritten<F>, SyncWriteError<S::Error, H>>
    where
        H: std::error::Error + 'static,
        F: FnOnce(StoredSyncLane) -> (SyncLaneRow, Vec<EntityKey<'static>>),
    {
        self.ensure_revision_can_advance()
            .map_err(SyncWriteError::Engine)?;
        self.hydrate_optimistic()
            .await
            .map_err(SyncWriteError::Engine)?;
        if !self.optimistic.is_empty() {
            return Ok(SyncPageWritten::NeedsNetworkWrite {
                projections,
                advance,
            });
        }
        if let Some(observed) = identity {
            match self
                .bound_identity()
                .await
                .map_err(SyncWriteError::Engine)?
            {
                IdentityState::Missing => self
                    .bind_identity(observed)
                    .await
                    .map_err(SyncWriteError::Engine)?,
                IdentityState::Bound(bound) if bound == observed => {}
                IdentityState::Bound(_) | IdentityState::NotHydrated => {
                    return Ok(SyncPageWritten::NeedsNetworkWrite {
                        projections,
                        advance,
                    });
                }
            }
        }
        crate::page_retention::omit_hydration_pages(&mut updates);
        let (row, members) = advance(self.stored_lane::<H>(lane).await?);

        let mut existing: HashMap<EntityKey<'static>, crate::value::Record> = HashMap::new();
        let mut missing = Vec::new();
        for key in updates.keys() {
            match self.hot.peek(key) {
                Some(record) => {
                    existing.insert(key.clone(), record.clone());
                }
                None => missing.push(key.clone()),
            }
        }
        if !missing.is_empty() {
            let fetched = self
                .storage
                .get_batch(&missing)
                .await
                .map_err(storage_error)?;
            for (key, record) in missing.into_iter().zip(fetched) {
                if let Some(record) = record {
                    existing.insert(key, record);
                }
            }
        }
        let mut changed = BTreeSet::new();
        let mut search_changed_buckets = BTreeSet::new();
        let mut to_persist = Vec::new();
        for (key, update) in updates {
            let merged = match existing.remove(&key) {
                Some(mut record) => {
                    let before = snapshot_search_fields(&key, &record);
                    if !record.merge(update) {
                        continue;
                    }
                    collect_search_changes(
                        &key,
                        before.as_ref(),
                        Some(&record),
                        &mut search_changed_buckets,
                    );
                    record
                }
                None => {
                    collect_search_changes(&key, None, Some(&update), &mut search_changed_buckets);
                    update
                }
            };
            changed.insert(key.clone());
            to_persist.push((key, merged));
        }
        // What must outlive the write: refreshed hot entries.
        let republish = to_persist
            .iter()
            .filter(|(key, _)| self.hot.contains(key))
            .cloned()
            .collect::<Vec<_>>();

        let revision_advanced = if changed.is_empty() {
            self.projection_mutations_change(&projections, None)
                .await
                .map_err(SyncWriteError::Engine)?
        } else {
            true
        };
        let projection_keys = projections
            .iter()
            .map(|mutation| mutation.record_key().clone())
            .collect();
        self.storage
            .write_sync_page(to_persist, projections, row, members)
            .await
            .map_err(storage_error)?;

        let revision = if revision_advanced {
            let revision = self.advance_revision().map_err(SyncWriteError::Engine)?;
            self.live_queries.record(
                revision,
                live_query::Changes {
                    records: changed,
                    projections: projection_keys,
                },
            );
            revision
        } else {
            self.revision
        };
        // Publish only after the write succeeded, like every other write.
        for (key, record) in republish {
            self.hot.put(key, record);
        }
        Ok(SyncPageWritten::Written(HydrationWriteResult {
            search_changed_buckets: search_changed_buckets.clone(),
            write_result: WriteResult {
                field_changes: None,
                identity_errors: Vec::new(),
                unwritable_response: None,
                revision,
                revision_advanced,
                search_changed_buckets: Some(search_changed_buckets),
                changed: BTreeSet::new(),
                affected_ops: BTreeSet::new(),
                reset: false,
                revalidations: Vec::new(),
                mutation_uuid: None,
            },
            data: None,
        }))
    }

    /// The lane's saved state, counting a new pass when the lane starts one.
    async fn stored_lane<H: std::error::Error + 'static>(
        &self,
        lane: &SyncLane,
    ) -> Result<StoredSyncLane, SyncWriteError<S::Error, H>> {
        let rows = self
            .storage
            .load_sync_lanes()
            .await
            .map_err(storage_error)?;
        let mut stored = match rows.iter().find(|row| row.id == lane.id) {
            Some(row) => StoredSyncLane::decode(row)?,
            None => StoredSyncLane::default(),
        };
        stored.state.id = lane.id.clone();
        stored.begin_pass(&lane.pass_started_at);
        Ok(stored)
    }
}

/// The lane's query operation, parsed on the lane's first page of the run.
fn lane_operation<E: std::error::Error + 'static, H: std::error::Error + 'static>(
    run: &mut SyncRun,
    lane: &SyncLane,
) -> Result<std::sync::Arc<Operation>, SyncWriteError<E, H>> {
    if let Some(operation) = run.operations.get(&lane.id) {
        return Ok(operation.clone());
    }
    let document = Document::parse(&lane.query).map_err(engine_error)?;
    let operation = document
        .operation(lane.operation_name.as_deref())
        .map_err(engine_error)?
        .clone();
    if operation.kind != OperationKind::Query {
        return Err(engine_error(DocumentError::UnsupportedOperationType(
            format!("{:?} (cache hydration is query-only)", operation.kind),
        )));
    }
    let operation = std::sync::Arc::new(operation);
    run.operations.insert(lane.id.clone(), operation.clone());
    Ok(operation)
}

/// A page the cache cannot write. The server follows it with the lane's
/// `laneError`: the lane fails here, nothing is written, and its saved state
/// resumes it in a later run.
fn refuse_page(run: &mut SyncRun, lane_id: &str, reason: &str) -> SyncApplied {
    lane_progress(run, lane_id).error = Some(format!("page {reason}"));
    SyncApplied::Recorded
}

/// A lane's `laneError`: the lane fails for this run (keeping the server's
/// message) and its saved state stays as its last applied page left it, so
/// the next run resumes there. The other lanes carry on.
fn sync_lane_error<E: std::error::Error + 'static, H: std::error::Error + 'static>(
    run: &mut SyncRun,
    lane_id: &str,
    message: String,
) -> Result<SyncApplied, SyncWriteError<E, H>> {
    run.lane(lane_id)?;
    let progress = lane_progress(run, lane_id);
    if progress.done {
        return Err(stream(format!(
            "lane `{lane_id}` sent laneError after laneDone"
        )));
    }
    if progress.error_received {
        return Err(stream(format!("lane `{lane_id}` sent laneError twice")));
    }
    progress.error_received = true;
    progress.error = Some(message);
    Ok(SyncApplied::Recorded)
}

fn lane_progress<'a>(run: &'a mut SyncRun, lane_id: &str) -> &'a mut LaneProgress {
    run.progress.entry(lane_id.to_owned()).or_default()
}

fn stream<E: std::error::Error + 'static, H: std::error::Error + 'static>(
    message: impl Into<String>,
) -> SyncWriteError<E, H> {
    SyncWriteError::Stream(SyncStreamError::Stream(message.into()))
}

fn engine_error<E: std::error::Error + 'static, H: std::error::Error + 'static>(
    error: impl Into<EngineError<E>>,
) -> SyncWriteError<E, H> {
    SyncWriteError::Engine(error.into())
}

fn storage_error<E: std::error::Error + 'static, H: std::error::Error + 'static>(
    error: E,
) -> SyncWriteError<E, H> {
    SyncWriteError::Engine(EngineError::Storage(error))
}

fn iso_time(unix_ms: i64) -> Option<String> {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(unix_ms)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}
