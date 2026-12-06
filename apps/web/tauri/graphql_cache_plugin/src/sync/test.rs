use super::*;
use crate::engine::EngineHandle;
use cache_turso::TursoStorage;
use pollster::block_on;
use serde_json::{Value as Json, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const URL: &str = "https://example.test/items/soup/graphql/stream";
const TASKS: &str = "query SyncTasks($input: SoupInput!) { user { id soup(input: $input) { items { __typename id ... on GraphqlSoupDocument { name } } nextCursor } } }";
const TASK_IDS: &str = "query SyncTaskIds($input: SoupInput!) { user { id soup(input: $input) { items { __typename id } nextCursor } } }";
/// A lane whose pages must carry complete projections: the Soup projections
/// refuse a page with a row they cannot project.
const BACKFILL: &str = "query SoupBackfillTasks($input: SoupInput!) { user { id soup(input: $input) { items { __typename id ... on GraphqlSoupDocument { name ownerId } } nextCursor } } }";
const PASS: &str = "2026-11-01T00:00:00.000Z";

/// One body read: bytes, a read that never finishes (after reporting that
/// the run reached it), or a signal that the reader got this far.
enum Chunk {
    Bytes(Vec<u8>),
    Stall(oneshot::Sender<()>),
    Signal(std::sync::mpsc::Sender<()>),
}

/// Body reads and drops (a dropped body is a closed connection).
#[derive(Clone, Default)]
struct BodyLog {
    reads: Arc<AtomicUsize>,
    dropped: Arc<AtomicUsize>,
}

impl BodyLog {
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn dropped(&self) -> usize {
        self.dropped.load(Ordering::SeqCst)
    }
}

struct FakeBody {
    chunks: VecDeque<Chunk>,
    log: BodyLog,
}

impl Drop for FakeBody {
    fn drop(&mut self) {
        self.log.dropped.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl SyncResponseBody for FakeBody {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, SyncHttpError> {
        loop {
            match self.chunks.pop_front() {
                None => return Ok(None),
                Some(Chunk::Bytes(bytes)) => {
                    self.log.reads.fetch_add(1, Ordering::SeqCst);
                    return Ok(Some(bytes));
                }
                Some(Chunk::Signal(reached)) => {
                    let _ = reached.send(());
                }
                Some(Chunk::Stall(reached)) => {
                    let _ = reached.send(());
                    return std::future::pending().await;
                }
            }
        }
    }
}

/// Serves queued responses in order and records every request.
#[derive(Default)]
struct FakeOpener {
    responses: std::sync::Mutex<VecDeque<(u16, Vec<Chunk>)>>,
    requests: std::sync::Mutex<Vec<SyncHttpRequest>>,
    bodies: BodyLog,
    /// The server never answers the request.
    silent: bool,
    /// The first request panics, as a bug in a run would.
    panics: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl SyncStreamOpener for FakeOpener {
    async fn open(&self, request: SyncHttpRequest) -> Result<SyncHttpResponse, SyncHttpError> {
        self.requests.lock().unwrap().push(request);
        if self.panics.swap(false, Ordering::SeqCst) {
            panic!("a bug in the sync run");
        }
        if self.silent {
            return std::future::pending().await;
        }
        let (status, chunks) = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| SyncHttpError("no response queued".to_owned()))?;
        Ok(SyncHttpResponse {
            status,
            retry_after_seconds: None,
            body: Box::new(FakeBody {
                chunks: chunks.into(),
                log: self.bodies.clone(),
            }),
        })
    }
}

fn runs_with(opener: &Arc<FakeOpener>) -> SyncRuns {
    let runs = SyncRuns::default();
    runs.install_opener(opener.clone());
    runs
}

fn engine() -> EngineHandle {
    EngineHandle::new(TursoStorage::open_in_memory("scope-1").unwrap(), None)
}

fn id(n: u128) -> String {
    format!("00000000-0000-0000-0000-{n:012}")
}

fn task_key(n: u128) -> String {
    format!("GraphqlSoupDocument:{}", id(n))
}

/// The `lane` line the server sends before a test lane's first page:
/// `tasks-ids` lists `tasks`; every other lane hydrates, `backfill` with
/// [`BACKFILL`].
fn declaration(lane: &str) -> Json {
    let (query, operation, kind) = match lane {
        "backfill" => (
            BACKFILL,
            "SoupBackfillTasks",
            json!({"kind": "hydrate", "members": true}),
        ),
        "tasks-ids" => (
            TASK_IDS,
            "SyncTaskIds",
            json!({"kind": "membership", "scopes": ["tasks"], "refetch": true}),
        ),
        _ => (
            TASKS,
            "SyncTasks",
            json!({"kind": "hydrate", "members": true}),
        ),
    };
    json!({
        "type": "lane",
        "lane": lane,
        "query": query,
        "operationName": operation,
        "paging": "soup",
        "kind": kind,
        "passStartedAt": PASS,
    })
}

fn args() -> SyncStartArgs {
    serde_json::from_value(json!({
        "url": URL,
        // The run's own content negotiation replaces the app's.
        "headers": {"x-macro-mail-cache-profile": "v5", "Accept": "text/plain"},
        "pass": "first",
        "queries": {"SyncTasks": TASKS, "SyncTaskIds": TASK_IDS, "SoupBackfillTasks": BACKFILL},
    }))
    .unwrap()
}

fn soup_page(lane: &str, page: u64, ids: &[u128], next: Option<&str>) -> Json {
    let items = ids
        .iter()
        .map(|n| json!({"__typename": "GraphqlSoupDocument", "id": id(*n), "name": format!("task {n}")}))
        .collect::<Vec<_>>();
    json!({
        "type": "page",
        "lane": lane,
        "page": page,
        "variables": {"input": {"initial": {"limit": 2}}},
        "response": {"data": {"user": {"id": "viewer", "soup": {"items": items, "nextCursor": next}}}},
        "items": ids.len(),
        "resume": next.map(|cursor| json!({"cursor": cursor})),
    })
}

fn lane_done(lane: &str, pages: u64, items: u64) -> Json {
    json!({"type": "laneDone", "lane": lane, "pages": pages, "items": items, "reason": "complete"})
}

fn end() -> Json {
    json!({"type": "end", "reason": "complete"})
}

/// The frames as NDJSON, each lane's first page in the stream (page 0)
/// preceded by its `lane` line, as the server sends them.
fn ndjson(frames: &[Json]) -> Vec<u8> {
    frames
        .iter()
        .flat_map(|frame| {
            let first_page = frame["type"] == "page" && frame["page"] == 0;
            let declared = first_page.then(|| declaration(frame["lane"].as_str().unwrap()));
            declared.into_iter().chain([frame.clone()])
        })
        .flat_map(|frame| {
            let mut line = serde_json::to_vec(&frame).unwrap();
            line.push(b'\n');
            line
        })
        .collect()
}

/// A publication as `kind` plus what the webview is told.
fn describe(publication: SyncPublication) -> String {
    match publication {
        SyncPublication::Recorded => "recorded".to_owned(),
        SyncPublication::Hydrated(HydratedPages { write, .. }) => {
            format!(
                "hydrated advanced={} reset={}",
                write.revision_advanced, write.reset
            )
        }
        SyncPublication::Deleted { .. } => "deleted".to_owned(),
        SyncPublication::CalendarCommitted(_) => "calendar".to_owned(),
        SyncPublication::WriteFailed { .. } => "write failed".to_owned(),
    }
}

/// Records each publication with [`describe`].
fn recorder() -> (
    Arc<std::sync::Mutex<Vec<String>>>,
    impl Fn(SyncPublication) + Send + 'static,
) {
    let published = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = published.clone();
    let publish = move |publication: SyncPublication| {
        sink.lock().unwrap().push(describe(publication));
    };
    (published, publish)
}

/// Records publications; the first one blocks until `first` returns.
fn recorder_waiting(
    first: impl Fn() + Send + 'static,
) -> (
    Arc<std::sync::Mutex<Vec<String>>>,
    impl Fn(SyncPublication) + Send + 'static,
) {
    let published = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = published.clone();
    let publish = move |publication: SyncPublication| {
        if sink.lock().unwrap().is_empty() {
            first();
        }
        sink.lock().unwrap().push(describe(publication));
    };
    (published, publish)
}

const WAIT: Duration = Duration::from_secs(10);

mod publish;
mod transport;
