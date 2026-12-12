//! Applying streamed sync frames, one call per frame, so hosts can schedule
//! foreground reads between frames. A frame is a bounded amount of work, not
//! always a single write: a page that falls back to the general hydration
//! write saves its lane state after it, and a membership lane's `laneDone`
//! deletes unlisted members in chunks.
//!
//! A run only applies frames to the cache it began against (its
//! [`RunBasis`]): `sync_apply_next` fails with [`SyncStreamError::Superseded`]
//! once a clear, a reset or an authority transition (another account, a
//! permission change) renewed the engine's reset epoch or authority
//! generation; a transition that retires records renews the reset epoch, so
//! even a run begun before the cache had an authority stops. Every host gets
//! the same rule. A sync page never switches the cache's account: a page for
//! another account than the one the cache is bound to ends the run as
//! superseded (it is from a stale run), and a page for a cache bound to none
//! binds it. So a sync write never resets the cache, and hosts need no step
//! before an account switch on this path.
//!
//! A page can be read on the server before an edit and applied after the
//! edit's confirmation (the host reads ahead while the cache writes, and a
//! replica can lag the edit), so the run in progress and a run begun within a
//! minute of the edit leave alone the records a confirmed edit wrote, until a
//! run that began after the edit completes ([`SyncFence`]).
//!
//! `page_write` writes hydrate and calendar pages, `membership` completes
//! membership listings, `fence` keeps edited records.

use super::{Engine, EngineError, HydrationWriteResult, WriteResult};
use crate::calendar::{
    CalendarCommit, CalendarLinkWatermark, CalendarRangeStorage, CalendarSpan,
    CalendarWatermarkUpdate,
};
use crate::deps::OpId;
use crate::document::Operation;
use crate::normalize::RecordUpdates;
use crate::predicate::{PredicateIndexStorage, ProjectionMutation};
use crate::revision::Revisioned;
use crate::store::{Storage, SyncStorage};
use crate::sync::{
    LaneDeclaration, RunBasis, StoredSyncLane, SyncEndReason, SyncFailureKind, SyncFrame,
    SyncJudgment, SyncLaneDoneReason, SyncLaneKind, SyncLaneState, SyncPageResponse, SyncRun,
    SyncStartArgs, SyncStreamError, item_created_at, item_keys, page_items, page_watermark,
};
use crate::value::EntityKey;
use chrono::{DateTime, Utc};
use maybe_send::MaybeSend;
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::sync::Arc;
use thiserror::Error;

mod fence;
mod membership;
mod page_write;

pub(super) use fence::SyncFence;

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
    pub identity: &'a str,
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

    /// The cached records of a complete membership listing's types that no
    /// scope lane recorded, judged once per cache against the listing's own
    /// query: what the viewer can no longer see, and why the rest stays.
    /// `None` when the host does not judge this listing, which then judges
    /// nothing.
    fn judge_unrecorded(
        &self,
        _engine: &mut Engine<S>,
        _listing: &UnrecordedListing<'_>,
    ) -> impl Future<Output = Result<Option<UnrecordedRecords>, Self::Error>> + MaybeSend {
        async { Ok(None) }
    }

    /// Monotonic milliseconds, for write timing. A clock that steps back or
    /// fails (`NaN`) counts a write as taking no time.
    fn monotonic_ms(&self) -> f64;

    /// Unix milliseconds, for `completedAt`.
    fn wall_clock_ms(&self) -> i64;
}

/// A complete membership listing, as the host judges the records no scope
/// lane recorded ([`SyncHooks::judge_unrecorded`]).
pub struct UnrecordedListing<'a> {
    /// The variables of the listing's first page.
    pub variables: &'a Map<String, Json>,
    /// When the listing's pass started, by the server's clock.
    pub pass_started_at: DateTime<Utc>,
    pub(crate) listed: &'a BTreeMap<EntityKey<'static>, Option<DateTime<Utc>>>,
    pub(crate) members: &'a [EntityKey<'static>],
}

impl UnrecordedListing<'_> {
    /// Whether the listing names `key`.
    pub fn lists(&self, key: &EntityKey<'_>) -> bool {
        self.listed.contains_key(key)
    }

    /// The records the listing names.
    pub fn listed(&self) -> impl Iterator<Item = &EntityKey<'static>> {
        self.listed.keys()
    }

    /// The records the listing's scope lanes recorded, in no order.
    pub fn members(&self) -> &[EntityKey<'static>] {
        self.members
    }
}

/// A host's judgment of a listing's unrecorded records
/// ([`SyncHooks::judge_unrecorded`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnrecordedRecords {
    /// The records the listing leaves out that the viewer can no longer see.
    /// The engine deletes them as it does unlisted members, except those a
    /// confirmed edit fenced.
    pub unlisted: Vec<EntityKey<'static>>,
    /// The counts, of which the engine fills `kept_fenced` and `deleted`.
    pub judgment: SyncJudgment,
}

/// Failure while applying a frame.
#[derive(Debug, Error)]
pub enum SyncWriteError<E: std::error::Error + 'static, H: std::error::Error + 'static> {
    /// The stream breaks the contract, or the cache changed under the run.
    #[error(transparent)]
    Stream(#[from] SyncStreamError),
    /// The cache write failed.
    #[error("{0}")]
    Engine(#[from] EngineError<E>),
    /// The host's projection composition failed.
    #[error("{0}")]
    Hooks(#[source] H),
}

impl<E: std::error::Error + 'static, H: std::error::Error + 'static> SyncWriteError<E, H> {
    /// How a host reports the failure.
    pub fn kind(&self) -> SyncFailureKind {
        match self {
            Self::Stream(error) => error.kind(),
            Self::Engine(_) | Self::Hooks(_) => SyncFailureKind::Write,
        }
    }
}

/// A failure that involves no host hooks: starting a run (its arguments, or
/// reading the cache's state), or a step of a frame that composes no
/// projections.
#[derive(Debug, Error)]
pub enum SyncStateError<E: std::error::Error + 'static> {
    /// The run's arguments break the contract.
    #[error(transparent)]
    Stream(#[from] SyncStreamError),
    /// Reading the cache failed.
    #[error("{0}")]
    Engine(#[from] EngineError<E>),
}

impl<E: std::error::Error + 'static, H: std::error::Error + 'static> From<SyncStateError<E>>
    for SyncWriteError<E, H>
{
    fn from(error: SyncStateError<E>) -> Self {
        match error {
            SyncStateError::Stream(error) => Self::Stream(error),
            SyncStateError::Engine(error) => Self::Engine(error),
        }
    }
}

impl<E: std::error::Error + 'static> SyncStateError<E> {
    /// How a host reports the failure.
    pub fn kind(&self) -> SyncFailureKind {
        match self {
            Self::Stream(error) => error.kind(),
            Self::Engine(_) => SyncFailureKind::Write,
        }
    }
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
        affected: Revisioned<std::collections::BTreeSet<OpId>>,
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

/// What the cache writes of one page frame, read from its response.
struct PageContent {
    variables: Map<String, Json>,
    data: Json,
    /// `data.user.id`: the account the page was read for.
    identity: String,
    item_count: u64,
    /// Item keys; none for calendar lanes, which list no records.
    keys: Vec<EntityKey<'static>>,
    /// Membership lanes: when each of `keys` was created, when the page says.
    created_at: Vec<Option<DateTime<Utc>>>,
    /// Calendar lanes: the page's watermark.
    watermark: Vec<CalendarLinkWatermark>,
    /// The server's checkpoint after this page.
    resume: Option<Json>,
}

/// The page's content, or why the cache cannot write it.
fn read_page(
    declaration: &LaneDeclaration,
    variables: Map<String, Json>,
    response: SyncPageResponse,
    resume: Option<Json>,
) -> Result<PageContent, String> {
    if response
        .errors
        .as_ref()
        .is_some_and(|errors| !errors.is_empty())
    {
        return Err("page returned GraphQL errors".to_owned());
    }
    let Some(data) = response.data else {
        return Err("page has no data".to_owned());
    };
    // Without the account a page was read for, the cache cannot tell a
    // stale run's page from its own.
    let Some(identity) = data
        .get("user")
        .and_then(|user| user.get("id"))
        .and_then(Json::as_str)
        .map(str::to_owned)
    else {
        return Err("page has no data.user.id".to_owned());
    };
    let Some(items) = page_items(&data, declaration.paging) else {
        return Err("page lacks its paging fields".to_owned());
    };
    let item_count = items.len() as u64;
    let (keys, watermark) = match declaration.kind {
        SyncLaneKind::Calendar { .. } => (Vec::new(), page_watermark(&data)?),
        SyncLaneKind::Hydrate { .. } | SyncLaneKind::Membership { .. } => {
            (item_keys(items)?, Vec::new())
        }
    };
    let created_at = match declaration.kind {
        SyncLaneKind::Membership { .. } => items.iter().map(item_created_at).collect(),
        SyncLaneKind::Hydrate { .. } | SyncLaneKind::Calendar { .. } => Vec::new(),
    };
    Ok(PageContent {
        variables,
        data,
        identity,
        item_count,
        keys,
        created_at,
        watermark,
        resume,
    })
}

impl<S: SyncStorage + CalendarRangeStorage> Engine<S> {
    /// Starts a run at `started_at_ms` (the host's monotonic clock): its
    /// request carries every lane's saved state and, when the run syncs
    /// calendars, the cache's calendar coverage, from which the server plans
    /// the stream.
    pub async fn sync_begin(
        &mut self,
        args: &SyncStartArgs,
        started_at_ms: f64,
    ) -> Result<SyncRun, SyncStateError<S::Error>> {
        let basis = self.sync_basis().await?;
        let rows = self
            .storage
            .load_sync_lanes()
            .await
            .map_err(EngineError::Storage)?;
        let coverage = match args.calendar {
            Some(_) => self
                .storage
                .load_calendar_coverage()
                .await
                .map_err(EngineError::Storage)?,
            None => Vec::new(),
        };
        let saved = StoredSyncLane::decode_all(rows);
        let run = SyncRun::new(args, saved, &coverage, started_at_ms, basis)?;
        self.sync_fence.begin();
        Ok(run)
    }
}

impl<S: SyncStorage> Engine<S> {
    /// The cache a run applies to now: the reset epoch and the authority
    /// generation (`None` before the cache has one).
    async fn sync_basis(&self) -> Result<RunBasis, EngineError<S::Error>> {
        let authority = self
            .stored_authority()
            .await?
            .map(|authority| authority.generation);
        Ok(RunBasis {
            reset_epoch: self.reset_epoch,
            authority,
        })
    }

    /// Keeps a sync run from writing these records back: the host changed
    /// them outside the cache's writes (an edit made through REST). Unlike
    /// [`Engine::invalidate_keys`] it touches nothing else; before the first
    /// run it does nothing at all.
    pub fn fence_sync_records<'k>(
        &mut self,
        keys: impl IntoIterator<Item = &'k EntityKey<'static>>,
    ) {
        self.sync_fence.fence(keys.into_iter().cloned());
    }

    /// Saved state of every lane that has run against this database and
    /// still decodes.
    pub async fn sync_lane_states(&self) -> Result<Vec<SyncLaneState>, EngineError<S::Error>> {
        let rows = self
            .storage
            .load_sync_lanes()
            .await
            .map_err(EngineError::Storage)?;
        Ok(StoredSyncLane::decode_all(rows)
            .into_values()
            .map(|stored| stored.state)
            .collect())
    }

    /// Fails as superseded for a page of another account than the cache's:
    /// it is from a stale run, which must neither reset the cache to it nor
    /// list members against it. A cache bound to none takes the page's
    /// account when the page is written.
    async fn admit_page(&mut self, identity: &str) -> Result<(), SyncStateError<S::Error>> {
        if let Some(bound) = self.current_identity().await?
            && bound != identity
        {
            return Err(SyncStreamError::Superseded.into());
        }
        Ok(())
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
    /// after the run began. A new generation its own page made without a
    /// reset (binding the account of an authority that already holds a
    /// policy) is adopted.
    pub async fn sync_apply_next<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
    ) -> Result<Option<SyncApplied>, SyncWriteError<S::Error, H::Error>> {
        let now = self.sync_basis().await?;
        if !run.basis.admit(now) {
            return Err(SyncStreamError::Superseded.into());
        }
        let Some(frame) = run.pending.pop_front() else {
            return Ok(None);
        };
        if run.end.is_some() {
            return Err(decode("frame after the end frame"));
        }
        let applied = match frame {
            SyncFrame::Lane(declaration) => {
                run.declare(declaration)?;
                SyncApplied::Recorded
            }
            SyncFrame::Page {
                lane,
                variables,
                response,
                resume,
            } => {
                self.sync_page(run, hooks, &lane, variables, response, resume)
                    .await?
            }
            SyncFrame::LaneDone { lane, reason } => {
                self.sync_lane_done(run, hooks, &lane, reason).await?
            }
            SyncFrame::LaneError { lane, message } => {
                run.lane_mut(&lane)?.fail(message)?;
                SyncApplied::Recorded
            }
            SyncFrame::Waiting | SyncFrame::Unrecognized => SyncApplied::Recorded,
            SyncFrame::End { reason } => {
                run.end = Some(reason);
                if reason == SyncEndReason::Error {
                    return Err(SyncStreamError::ServerEnd.into());
                }
                // Every page of the run is written: it read after every
                // record fenced before it began.
                self.sync_fence.complete();
                SyncApplied::Recorded
            }
        };
        // The run's own write can give the authority a new generation without
        // resetting the cache (a page binding the account of an authority that
        // already holds a policy). Nothing else wrote in between: the engine
        // was borrowed for the whole frame. A reset ends the run instead.
        if run.basis.reset_epoch == self.reset_epoch {
            run.basis = self.sync_basis().await?;
        }
        Ok(Some(applied))
    }

    async fn sync_page<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
        lane_id: &str,
        variables: Map<String, Json>,
        response: SyncPageResponse,
        resume: Option<Json>,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let lane = run.lane_mut(lane_id)?;
        if !lane.expect_open("a page")? {
            return Ok(SyncApplied::Recorded);
        }
        let declaration = Arc::clone(&lane.declaration);
        let page = match read_page(&declaration, variables, response, resume) {
            Ok(page) => page,
            Err(reason) => {
                lane.refuse(reason);
                return Ok(SyncApplied::Recorded);
            }
        };
        self.admit_page(&page.identity).await?;
        if let SyncLaneKind::Membership { .. } = declaration.kind {
            let lane = run.lane_mut(lane_id)?;
            lane.pages += 1;
            lane.items += page.item_count;
            lane.listed
                .extend(page.keys.into_iter().zip(page.created_at));
            lane.listing_variables.get_or_insert(page.variables);
            return Ok(SyncApplied::Recorded);
        }
        self.sync_write_lane_page(run, hooks, &declaration, page)
            .await
    }

    async fn sync_lane_done<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
        lane_id: &str,
        reason: SyncLaneDoneReason,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let lane = run.lane_mut(lane_id)?;
        // A refused lane is not complete: its saved state resumes it.
        if !lane.expect_open("laneDone")? {
            return Ok(SyncApplied::Recorded);
        }
        let declaration = Arc::clone(&lane.declaration);
        let started = hooks.monotonic_ms();
        let mut stored = run.stored_lane(&declaration);
        let applied = match &declaration.kind {
            SyncLaneKind::Hydrate { .. } => SyncApplied::Recorded,
            SyncLaneKind::Membership { .. } => {
                self.finish_membership(run, hooks, &declaration, reason, &mut stored)
                    .await?
            }
            SyncLaneKind::Calendar { coverage } => {
                self.finish_calendar(&declaration.lane, coverage, reason, &mut stored)
                    .await?
            }
        };
        stored.state.completed_at = iso_time(hooks.wall_clock_ms());
        stored.state.watermark = Some(declaration.pass_started_at.clone());
        stored.state.resume = None;
        self.storage
            .save_sync_lane(stored.encode()?, Vec::new())
            .await
            .map_err(EngineError::Storage)?;
        run.saved.insert(declaration.lane.clone(), stored);
        let lane = run.lane_mut(lane_id)?;
        lane.status = crate::sync::LaneStatus::Done;
        lane.write_ms += elapsed(hooks, started);
        Ok(applied)
    }

    /// Commits a calendar lane's window with the lowest watermark of its
    /// pages. Only a window listed to its end is covered; a capped one still
    /// vouches for the watermark of the pages it wrote.
    async fn finish_calendar(
        &mut self,
        lane_id: &str,
        coverage: &[CalendarSpan],
        reason: SyncLaneDoneReason,
        stored: &mut StoredSyncLane,
    ) -> Result<SyncApplied, SyncStateError<S::Error>> {
        let links = std::mem::take(&mut stored.pending_watermark);
        let coverage = match reason {
            SyncLaneDoneReason::Complete => coverage.to_vec(),
            SyncLaneDoneReason::MaxItems => Vec::new(),
        };
        if coverage.is_empty() && links.is_empty() {
            return Ok(SyncApplied::Recorded);
        }
        let commit = CalendarCommit {
            coverage,
            watermark: (!links.is_empty()).then_some(CalendarWatermarkUpdate::Merge { links }),
            ..CalendarCommit::default()
        };
        let result = self.calendar_commit(&commit).await?;
        Ok(SyncApplied::CalendarCommitted {
            lane: lane_id.to_owned(),
            result,
        })
    }
}

/// Milliseconds since `started` on the hooks' clock, never negative.
fn elapsed<S: Storage, H: SyncHooks<S>>(hooks: &H, started: f64) -> f64 {
    (hooks.monotonic_ms() - started).max(0.0)
}

fn decode<E: std::error::Error + 'static, H: std::error::Error + 'static>(
    message: impl Into<String>,
) -> SyncWriteError<E, H> {
    SyncWriteError::Stream(SyncStreamError::Decode(message.into()))
}

fn iso_time(unix_ms: i64) -> Option<String> {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(unix_ms)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}
