//! One run's state: the request it sent, the lanes the stream declared and
//! how far each got, the decoder and the frames not yet applied.

use super::{
    LaneDeclaration, MAX_SYNC_LANES, NdjsonDecoder, SYNC_PROTOCOL, StoredSyncLane, SyncClient,
    SyncEndReason, SyncFrame, SyncJudgment, SyncLaneKind, SyncLaneRunSummary, SyncPaging, SyncPass,
    SyncRunReason, SyncRunResult, SyncStartArgs, SyncStreamError, is_lane_id,
};
use crate::calendar::CalendarSpan;
use crate::document::{Document, DocumentError, Operation, OperationKind};
use crate::value::EntityKey;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value as Json;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

/// Where a lane stands in this run.
#[derive(Debug, Default)]
pub(crate) enum LaneStatus {
    /// Its pages are being written.
    #[default]
    Open,
    /// Its `laneDone` was applied.
    Done,
    /// The cache could not write one of its pages. The server does not know,
    /// so the lane's later frames are skipped.
    Refused(String),
    /// Its `laneError` arrived; the server sends nothing more for it.
    Failed(String),
}

/// One declared lane in this run.
#[derive(Debug)]
pub(crate) struct LaneRun {
    /// The lane as its `lane` line declared it.
    pub(crate) declaration: Arc<LaneDeclaration>,
    /// The document the request sent for the lane's operation.
    pub(crate) query: Arc<str>,
    /// `query` parsed, on the lane's first written page (some lane queries
    /// are tens of kilobytes and lanes run thousands of pages).
    operation: Option<Arc<Operation>>,
    pub(crate) status: LaneStatus,
    pub(crate) pages: u64,
    pub(crate) items: u64,
    pub(crate) write_ms: f64,
    /// Membership lanes: every key listed so far, with when its record was
    /// created, when the page said.
    pub(crate) listed: BTreeMap<EntityKey<'static>, Option<DateTime<Utc>>>,
    /// Membership lanes: the variables of the first page, the listing's
    /// query, which a host evaluates over the cache to judge unrecorded
    /// records.
    pub(crate) listing_variables: Option<serde_json::Map<String, Json>>,
    /// What judging unrecorded records found, when the listing did.
    pub(crate) judgment: Option<SyncJudgment>,
}

impl LaneRun {
    /// Whether the lane's `frame` still applies: `false` for a lane the cache
    /// refused, whose later frames the server still sends; an error after its
    /// `laneDone` or `laneError`.
    pub(crate) fn expect_open(&self, frame: &str) -> Result<bool, SyncStreamError> {
        let after = match self.status {
            LaneStatus::Open => return Ok(true),
            LaneStatus::Refused(_) => return Ok(false),
            LaneStatus::Done => "laneDone",
            LaneStatus::Failed(_) => "laneError",
        };
        Err(SyncStreamError::Decode(format!(
            "lane `{}` sent {frame} after {after}",
            self.declaration.lane
        )))
    }

    /// The cache cannot write one of the lane's pages: the lane fails for
    /// this run, nothing of the page is written, its later frames are
    /// skipped, and its saved state resumes it in a later run.
    pub(crate) fn refuse(&mut self, reason: String) {
        self.status = LaneStatus::Refused(reason);
    }

    /// The lane's `laneError`: it fails for this run (keeping the server's
    /// message, or the cache's own reason) and its saved state stays as its
    /// last applied page left it, so the next run resumes there.
    pub(crate) fn fail(&mut self, message: String) -> Result<(), SyncStreamError> {
        match self.status {
            LaneStatus::Open => self.status = LaneStatus::Failed(message),
            LaneStatus::Refused(_) => {}
            LaneStatus::Done | LaneStatus::Failed(_) => {
                self.expect_open("laneError")?;
            }
        }
        Ok(())
    }

    /// The lane's query operation, parsed once.
    pub(crate) fn operation(&mut self) -> Result<Arc<Operation>, DocumentError> {
        if let Some(operation) = &self.operation {
            return Ok(Arc::clone(operation));
        }
        let document = Document::parse(&self.query)?;
        let operation = document
            .operation(Some(&self.declaration.operation_name))?
            .clone();
        if operation.kind != OperationKind::Query {
            return Err(DocumentError::UnsupportedOperationType(format!(
                "{:?} (cache hydration is query-only)",
                operation.kind
            )));
        }
        let operation = Arc::new(operation);
        self.operation = Some(Arc::clone(&operation));
        Ok(operation)
    }

    fn summary(&self) -> SyncLaneRunSummary {
        let error = match &self.status {
            LaneStatus::Refused(message) | LaneStatus::Failed(message) => Some(message.clone()),
            LaneStatus::Open | LaneStatus::Done => None,
        };
        SyncLaneRunSummary {
            id: self.declaration.lane.clone(),
            pages: self.pages,
            items: self.items,
            write_ms: self.write_ms,
            done: matches!(self.status, LaneStatus::Done),
            error,
            judgment: self.judgment,
        }
    }
}

/// The cache a run applies to: the engine's reset epoch and the authority
/// generation (`None` before the cache has one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunBasis {
    pub(crate) reset_epoch: uuid::Uuid,
    pub(crate) authority: Option<uuid::Uuid>,
}

impl RunBasis {
    /// Whether a run begun on this basis may apply a frame to the cache as
    /// it is `now`. A cache with no authority yet gets its first one from the
    /// host (`current_authority`), or from a transition that retires nothing:
    /// the run adopts it. A transition that retires records renews the reset
    /// epoch, so a run never adopts its generation.
    pub(crate) fn admit(&mut self, now: Self) -> bool {
        if self.reset_epoch != now.reset_epoch {
            return false;
        }
        match self.authority {
            None => {
                self.authority = now.authority;
                true
            }
            Some(_) => self.authority == now.authority,
        }
    }
}

/// One run: the request, the lanes declared so far, the decoder, decoded
/// frames not yet applied, and progress.
#[derive(Debug)]
pub struct SyncRun {
    /// Lanes in the order the server declared them.
    pub(crate) lanes: Vec<LaneRun>,
    request: Json,
    decoder: NdjsonDecoder,
    pub(crate) pending: VecDeque<SyncFrame>,
    bytes: u64,
    started_at_ms: f64,
    pub(crate) end: Option<SyncEndReason>,
    /// The lane documents the request sent, by operation.
    queries: BTreeMap<String, Arc<str>>,
    /// The cache the run applies to.
    pub(crate) basis: RunBasis,
    /// Whether a membership listing cleared its scope lanes' watermark
    /// ([`SyncRunResult::refetch`]).
    pub(crate) refetch: bool,
    /// Every lane's saved state, read once when the run began; the run keeps
    /// it current as it saves lanes (it is their only writer meanwhile).
    pub(crate) saved: BTreeMap<String, StoredSyncLane>,
}

/// The request body (`docs/architecture/streamed-cache-sync.md`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncRequest<'a> {
    protocol: u8,
    pass: SyncPass,
    lanes: Vec<SavedLane<'a>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    queries: &'a BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    calendar: Option<CalendarRequest<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_since: Option<&'a str>,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    skip_lanes: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    max_pages: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    client: Option<&'a SyncClient>,
}

/// One lane's saved state as the server plans from it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedLane<'a> {
    id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    resume: Option<&'a Json>,
    #[serde(skip_serializing_if = "Option::is_none")]
    watermark: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_at: Option<&'a str>,
}

/// What the server plans calendar windows from.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CalendarRequest<'a> {
    time_zone: &'a str,
    coverage: &'a [CalendarSpan],
}

impl SyncRun {
    /// Builds a run's request from its arguments, every lane's saved state
    /// and, when the run syncs calendars, the cache's calendar coverage, and
    /// starts the run at `started_at_ms` (the host's monotonic clock, the same
    /// one later passed to [`Self::finish`]).
    pub(crate) fn new(
        args: &SyncStartArgs,
        saved: BTreeMap<String, StoredSyncLane>,
        coverage: &[CalendarSpan],
        started_at_ms: f64,
        basis: RunBasis,
    ) -> Result<Self, SyncStreamError> {
        if let Some(id) = args.skip_lanes.iter().find(|id| !is_lane_id(id)) {
            return Err(SyncStreamError::Plan(format!(
                "skipped lane `{id}` is not [a-z0-9-]{{1,64}}"
            )));
        }
        if args
            .calendar
            .as_ref()
            .is_some_and(|calendar| calendar.time_zone.is_empty())
        {
            return Err(SyncStreamError::Plan(
                "calendar needs a time zone".to_owned(),
            ));
        }
        let request = SyncRequest {
            protocol: SYNC_PROTOCOL,
            pass: args.pass,
            lanes: saved
                .values()
                .map(|StoredSyncLane { state, .. }| SavedLane {
                    id: &state.id,
                    resume: state.resume.as_ref(),
                    watermark: state.watermark.as_deref(),
                    completed_at: state.completed_at.as_deref(),
                })
                .collect(),
            queries: &args.queries,
            calendar: args.calendar.as_ref().map(|calendar| CalendarRequest {
                time_zone: &calendar.time_zone,
                coverage,
            }),
            completed_since: args.completed_since.as_deref(),
            skip_lanes: &args.skip_lanes,
            max_pages: args.max_pages,
            client: args.client.as_ref(),
        };
        let request = serde_json::to_value(request)
            .map_err(|error| SyncStreamError::Plan(error.to_string()))?;
        Ok(Self {
            lanes: Vec::new(),
            request,
            decoder: NdjsonDecoder::default(),
            pending: VecDeque::new(),
            bytes: 0,
            started_at_ms,
            end: None,
            queries: args
                .queries
                .iter()
                .map(|(operation, query)| (operation.clone(), Arc::from(query.as_str())))
                .collect(),
            basis,
            refetch: false,
            saved,
        })
    }

    /// The JSON request body the host sends.
    pub fn request_body(&self) -> &Json {
        &self.request
    }

    /// Adds a lane from its `lane` line.
    pub(crate) fn declare(&mut self, declaration: LaneDeclaration) -> Result<(), SyncStreamError> {
        let id = &declaration.lane;
        let invalid = |message: String| Err(SyncStreamError::Decode(message));
        if !is_lane_id(id) {
            return invalid(format!("lane id `{id}` is not [a-z0-9-]{{1,64}}"));
        }
        if self.lanes.iter().any(|lane| lane.declaration.lane == *id) {
            return invalid(format!("lane `{id}` was declared twice"));
        }
        if self.lanes.len() >= MAX_SYNC_LANES {
            return invalid(format!("a stream declares at most {MAX_SYNC_LANES} lanes"));
        }
        match &declaration.kind {
            SyncLaneKind::Membership { scopes, .. } => {
                if scopes.is_empty() || scopes.iter().any(|scope| !is_lane_id(scope)) {
                    return invalid(format!("membership lane `{id}` needs lane-id scopes"));
                }
            }
            SyncLaneKind::Calendar { coverage } => {
                if declaration.paging != SyncPaging::Calendar {
                    return invalid(format!("calendar lane `{id}` needs calendar paging"));
                }
                if coverage.iter().any(|span| span.start > span.end) {
                    return invalid(format!("calendar lane `{id}` has an invalid span"));
                }
            }
            SyncLaneKind::Hydrate { .. } => {}
        }
        let Some(query) = self.queries.get(&declaration.operation_name) else {
            return invalid(format!(
                "lane `{id}` runs `{}`, which the request sent no document for",
                declaration.operation_name
            ));
        };
        self.lanes.push(LaneRun {
            query: Arc::clone(query),
            declaration: Arc::new(declaration),
            operation: None,
            status: LaneStatus::Open,
            pages: 0,
            items: 0,
            write_ms: 0.0,
            listed: BTreeMap::new(),
            listing_variables: None,
            judgment: None,
        });
        Ok(())
    }

    /// The declared lane `id`.
    pub(crate) fn lane_mut(&mut self, id: &str) -> Result<&mut LaneRun, SyncStreamError> {
        self.lanes
            .iter_mut()
            .find(|lane| lane.declaration.lane == id)
            .ok_or_else(|| SyncStreamError::Decode(format!("frame names unknown lane `{id}`")))
    }

    /// The lane's saved state as the run holds it, counting a new pass when
    /// the lane starts one.
    pub(crate) fn stored_lane(&self, declaration: &LaneDeclaration) -> StoredSyncLane {
        let mut stored = self
            .saved
            .get(&declaration.lane)
            .cloned()
            .unwrap_or_default();
        stored.state.id = declaration.lane.clone();
        stored.begin_pass(&declaration.pass_started_at);
        stored
    }

    /// Decodes response bytes. Complete lines become pending frames; a
    /// partial line waits for the next chunk. Returns the pending count.
    pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<usize, SyncStreamError> {
        self.bytes += bytes.len() as u64;
        for line in self.decoder.push(bytes)? {
            let frame = serde_json::from_slice::<SyncFrame>(&line)
                .map_err(|error| SyncStreamError::Decode(format!("invalid frame: {error}")))?;
            self.pending.push_back(frame);
        }
        Ok(self.pending.len())
    }

    /// Frames decoded but not yet applied.
    pub fn pending_frames(&self) -> usize {
        self.pending.len()
    }

    /// Checks that the response ended cleanly and every frame was applied,
    /// then summarizes the run.
    pub fn finish(&self, now_ms: f64) -> Result<SyncRunResult, SyncStreamError> {
        self.decoder.finish()?;
        if !self.pending.is_empty() {
            return Err(SyncStreamError::Decode(
                "frames were left unapplied".to_owned(),
            ));
        }
        let reason = match self.end {
            Some(SyncEndReason::Complete) => SyncRunReason::Complete,
            Some(SyncEndReason::MaxPages) => SyncRunReason::MaxPages,
            Some(SyncEndReason::Deadline) => SyncRunReason::Deadline,
            Some(SyncEndReason::Error) => return Err(SyncStreamError::ServerEnd),
            None => {
                return Err(SyncStreamError::Truncated(
                    "stream closed without an end frame".to_owned(),
                ));
            }
        };
        Ok(self.summary(reason, now_ms))
    }

    /// Progress so far, for a run that stopped before finishing. Reported as
    /// `MaxPages`: the next run resumes from saved state.
    pub fn partial(&self, now_ms: f64) -> SyncRunResult {
        self.summary(SyncRunReason::MaxPages, now_ms)
    }

    fn summary(&self, reason: SyncRunReason, now_ms: f64) -> SyncRunResult {
        SyncRunResult {
            reason,
            duration_ms: (now_ms - self.started_at_ms).max(0.0),
            bytes: self.bytes,
            refetch: self.refetch,
            lanes: self.lanes.iter().map(LaneRun::summary).collect(),
        }
    }
}
