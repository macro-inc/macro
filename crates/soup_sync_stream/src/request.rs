//! The request body of the sync stream: the pass to run and the client's
//! saved lane state, from which the server plans the stream's lanes.

#[cfg(test)]
mod test;

use crate::calendar::{CalendarSpan, MaterializedRange};
use crate::catalog::Pass;
use crate::lane::{LaneError, LaneId, LanePlan};
use crate::plan::plan_lanes;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    ops::RangeInclusive,
};

/// Sync protocol versions this server speaks. A version names what the
/// client's cache engine sends and decodes: the request, the lines, their
/// fields and what they mean. Raise the upper end, and ship that server,
/// before any engine sends the new version; raise the lower end only once no
/// supported client sends the old one.
pub const PROTOCOL_VERSIONS: RangeInclusive<u8> = 1..=1;
/// Most lanes one stream runs; calendar windows take what the pass's other
/// lanes leave.
pub const MAX_LANES: usize = 32;
/// Most saved lanes a request may carry.
pub const MAX_SAVED_LANES: usize = 256;
/// Most calendar coverage spans a request may carry.
pub const MAX_COVERAGE_SPANS: usize = 10_000;
/// Most lane query documents a request may carry.
pub const MAX_LANE_QUERIES: usize = 64;
/// Most bytes a request's lane query documents may hold together.
pub const MAX_LANE_QUERY_BYTES: usize = 512 * 1024;

/// The body's protocol, read before anything else in it, so a body of another
/// protocol's shape is refused for its protocol rather than as malformed.
#[derive(Debug, Deserialize)]
struct ProtocolField {
    protocol: Option<u8>,
}

/// The JSON request body.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncRequest {
    pub(crate) pass: Pass,
    /// The client's saved state of every lane that has run against its cache.
    #[serde(default)]
    pub(crate) lanes: Vec<SavedLane>,
    /// Plan calendar windows; absent while the client reads calendars elsewhere.
    pub(crate) calendar: Option<CalendarRequest>,
    /// Leave out lanes that completed at or after this time (the client's
    /// clock, as `completedAt`): they are current for this run.
    pub(crate) completed_since: Option<DateTime<Utc>>,
    /// Soup lanes to leave out of this stream.
    #[serde(default)]
    pub(crate) skip_lanes: Vec<LaneId>,
    /// End the stream after this many pages.
    pub(crate) max_pages: Option<u32>,
    /// The client's document for each lane operation it runs, by operation
    /// name: its own field selection, which its cache schema knows. A lane
    /// whose operation is missing is left out.
    #[serde(default)]
    pub(crate) queries: HashMap<String, String>,
    /// What the client says about itself, for telemetry only; read leniently
    /// ([`ClientInfo::from_value`]).
    #[serde(default)]
    pub(crate) client: Option<Value>,
}

/// What the client says about the stream, recorded on its span so one sync
/// can be found from the server side. Anything missing or invalid is left
/// out, never refused.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ClientInfo {
    /// The client's sync run, `[A-Za-z0-9-]{1,64}`.
    pub(crate) session: Option<String>,
    /// The stream's index within the run.
    pub(crate) stream: Option<u32>,
    pub(crate) platform: Option<ClientPlatform>,
}

/// Where the client's cache runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
pub(crate) enum ClientPlatform {
    Browser,
    Native,
}

/// The longest session id recorded.
const MAX_SESSION_LEN: usize = 64;

impl ClientInfo {
    /// `{"session": "<uuid>", "stream": <u32>, "platform": "browser" | "native"}`,
    /// each field kept only when valid.
    fn from_value(value: Option<&Value>) -> Self {
        let Some(Value::Object(client)) = value else {
            return Self::default();
        };
        let session = client
            .get("session")
            .and_then(Value::as_str)
            .filter(|session| {
                !session.is_empty()
                    && session.len() <= MAX_SESSION_LEN
                    && session
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
            .map(str::to_owned);
        let stream = client
            .get("stream")
            .and_then(Value::as_u64)
            .and_then(|stream| u32::try_from(stream).ok());
        let platform = match client.get("platform").and_then(Value::as_str) {
            Some("browser") => Some(ClientPlatform::Browser),
            Some("native") => Some(ClientPlatform::Native),
            _ => None,
        };
        Self {
            session,
            stream,
            platform,
        }
    }
}

/// One lane's saved state in the client's cache.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedLane {
    pub(crate) id: LaneId,
    /// The `resume` of the lane's last written page while its pass is unfinished.
    pub(crate) resume: Option<Value>,
    /// When the lane's last completed pass started.
    pub(crate) watermark: Option<DateTime<Utc>>,
    /// When the lane's last pass completed, on the client's clock.
    pub(crate) completed_at: Option<DateTime<Utc>>,
}

/// What calendar windows are planned from.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CalendarRequest {
    /// The client's IANA time zone: its months and local dates. A name this
    /// server does not know plans no windows: the client's calendar then reads
    /// its months from the network, and the rest of the sync runs.
    pub(crate) time_zone: String,
    /// What the client's cache already holds.
    #[serde(default)]
    pub(crate) coverage: Vec<CalendarSpan>,
}

/// Why a request body was rejected: HTTP 426 for
/// [`RequestError::UnsupportedProtocol`] and [`RequestError::NoLaneQueries`],
/// 500 for [`RequestError::Catalog`], 400 for the rest.
#[derive(Debug, thiserror::Error)]
pub enum RequestError {
    /// The body names no protocol, or one outside [`PROTOCOL_VERSIONS`]: the
    /// client's cache engine is too old or too new for this server.
    #[error(
        "sync protocol {} is not supported; this server speaks {} to {}",
        protocol_name(*.0),
        PROTOCOL_VERSIONS.start(),
        PROTOCOL_VERSIONS.end()
    )]
    UnsupportedProtocol(Option<u8>),
    /// The body is not JSON of the request shape.
    #[error("invalid request body: {0}")]
    Body(#[from] serde_json::Error),
    /// More than [`MAX_SAVED_LANES`] saved lanes.
    #[error("a request carries at most {MAX_SAVED_LANES} saved lanes, got {0}")]
    TooManySavedLanes(usize),
    /// Two saved lanes share an id.
    #[error("saved lane `{0}` appears more than once")]
    DuplicateLane(LaneId),
    /// More than [`MAX_SAVED_LANES`] lanes to skip.
    #[error("a request skips at most {MAX_SAVED_LANES} lanes, got {0}")]
    TooManySkippedLanes(usize),
    /// More than [`MAX_COVERAGE_SPANS`] calendar coverage spans.
    #[error("a request carries at most {MAX_COVERAGE_SPANS} coverage spans, got {0}")]
    TooManyCoverageSpans(usize),
    /// No lane documents: a cache engine from before clients sent them, which
    /// can run no lane and pages instead (HTTP 426, like
    /// [`RequestError::UnsupportedProtocol`]).
    #[error("the request sends no lane queries; this server runs only the client's lane documents")]
    NoLaneQueries,
    /// More than [`MAX_LANE_QUERIES`] lane query documents.
    #[error("a request carries at most {MAX_LANE_QUERIES} lane queries, got {0}")]
    TooManyLaneQueries(usize),
    /// Lane query documents over [`MAX_LANE_QUERY_BYTES`] together.
    #[error("a request's lane queries hold at most {MAX_LANE_QUERY_BYTES} bytes, got {0}")]
    LaneQueriesTooLarge(usize),
    /// A lane query document the client sent does not run its lane.
    #[error("sync lane `{lane}` cannot run the query sent for it: {source}")]
    LaneQuery {
        /// The lane.
        lane: String,
        /// Why the query does not run it.
        #[source]
        source: LaneError,
    },
    /// A lane of the server's own catalog does not build: a server bug.
    #[error("sync lane `{lane}` does not build: {source}")]
    Catalog {
        /// The lane.
        lane: String,
        /// Why it does not build.
        #[source]
        source: LaneError,
    },
}

/// A planned stream: the protocol, the pass, the lanes to run, in order, and
/// the page budget.
#[derive(Debug)]
pub struct SyncPlan {
    pub(crate) protocol: u8,
    pub(crate) pass: Pass,
    /// How many saved lanes the client sent.
    pub(crate) saved_lanes: usize,
    pub(crate) lanes: Vec<LanePlan>,
    pub(crate) max_pages: Option<u32>,
    /// How far behind `now` the reads were at the start, when known.
    pub(crate) replica_lag: Option<std::time::Duration>,
    pub(crate) client: ClientInfo,
    /// The viewer's opaque id, for telemetry.
    pub(crate) viewer_id: Option<String>,
}

impl SyncPlan {
    /// Parses a request body, its protocol first, and plans its lanes at `now`,
    /// calendar windows inside the `materialized` range.
    ///
    /// `reads_as_of` is the latest commit the pages' reads are known to see
    /// (a lagging replica's replay position), `None` when unknown. A pass
    /// start, which the client keeps as the lane's watermark, is never
    /// stamped later than it: a catch-up from that watermark then reads every
    /// row the replica had not replayed, however far behind it was.
    pub fn from_json(
        body: &[u8],
        now: DateTime<Utc>,
        reads_as_of: Option<DateTime<Utc>>,
        materialized: MaterializedRange,
    ) -> Result<Self, RequestError> {
        let ProtocolField { protocol } = serde_json::from_slice(body)?;
        let protocol = protocol
            .filter(|version| PROTOCOL_VERSIONS.contains(version))
            .ok_or(RequestError::UnsupportedProtocol(protocol))?;
        let request: SyncRequest = serde_json::from_slice(body)?;
        if request.lanes.len() > MAX_SAVED_LANES {
            return Err(RequestError::TooManySavedLanes(request.lanes.len()));
        }
        if request.skip_lanes.len() > MAX_SAVED_LANES {
            return Err(RequestError::TooManySkippedLanes(request.skip_lanes.len()));
        }
        let spans = request
            .calendar
            .as_ref()
            .map_or(0, |calendar| calendar.coverage.len());
        if spans > MAX_COVERAGE_SPANS {
            return Err(RequestError::TooManyCoverageSpans(spans));
        }
        if request.queries.is_empty() {
            return Err(RequestError::NoLaneQueries);
        }
        if request.queries.len() > MAX_LANE_QUERIES {
            return Err(RequestError::TooManyLaneQueries(request.queries.len()));
        }
        let query_bytes = request
            .queries
            .iter()
            .map(|(operation, query)| operation.len() + query.len())
            .sum::<usize>();
        if query_bytes > MAX_LANE_QUERY_BYTES {
            return Err(RequestError::LaneQueriesTooLarge(query_bytes));
        }
        let mut seen = HashSet::new();
        if let Some(lane) = request.lanes.iter().find(|lane| !seen.insert(&lane.id)) {
            return Err(RequestError::DuplicateLane(lane.id.clone()));
        }
        let pass_start = reads_as_of.map_or(now, |reads_as_of| reads_as_of.min(now));
        Ok(Self {
            protocol,
            pass: request.pass,
            saved_lanes: request.lanes.len(),
            lanes: plan_lanes(&request, now, pass_start, materialized)?,
            max_pages: request.max_pages,
            replica_lag: reads_as_of.map(|_| (now - pass_start).to_std().unwrap_or_default()),
            client: ClientInfo::from_value(request.client.as_ref()),
            viewer_id: None,
        })
    }

    /// Records `viewer_id`, an opaque account id (never an email), on the
    /// stream's span.
    pub fn with_viewer_id(mut self, viewer_id: Option<String>) -> Self {
        self.viewer_id = viewer_id;
        self
    }

    /// How many lanes the stream runs.
    pub fn lane_count(&self) -> usize {
        self.lanes.len()
    }
}

/// A requested protocol for [`RequestError::UnsupportedProtocol`]'s message.
fn protocol_name(protocol: Option<u8>) -> String {
    protocol.map_or_else(|| "(none)".to_owned(), |version| version.to_string())
}
