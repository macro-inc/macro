//! In-process manager for locally adopted coding-agent sessions.
//!
//! `AdoptedSessionManager` owns every `adopted:<uuid>` session multiplexed
//! alongside (or instead of) a primary ACP subprocess in [`crate::acp_mux`].
//! All harness-specific logic (dialog recognition, transcript folding, path
//! discovery) delegates through [`macrod_core::adapter::adapter_for`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_client_protocol::schema::v1::{
    ListSessionsResponse, LoadSessionRequest, RequestId, SessionInfo,
};
use agent_client_protocol::{Error, ErrorCode, RawJsonRpcMessage};
use agent_fold_core::transcript::LogEvent;
use agent_runtime_protocol_core::turn::{TurnCompleteNotification, TurnOutcome};
use agent_session_id::AgentSessionId;
use macrod_core::adapter::{TranscriptFold, adapter_for};
use macrod_core::adopted::{
    AdoptRegistration, AdoptedRecord, AdoptedRegistrationResult, RECORD_VERSION, merge_registration,
};
use macrod_core::domain::{
    AdoptedRequestId, AdoptedSessionId, HarnessKind, NativeSessionId, TerminalAddress,
    TranscriptTurn, TurnPollingPolicy,
};
use macrod_core::ports::AdoptedStorePort as _;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::native_bridge::steer;
use crate::native_bridge::tail::Cursor;
use crate::native_bridge::transcript_fs::last_written;

mod steering;
pub(crate) mod store;
mod tailer;
#[cfg(test)]
mod test;

pub(crate) use store::FsAdoptedStore;

/// An active outbound connection bound to [`AdoptedSessionManager`]. Dropping
/// this guard detaches the sender and wakes any pending outbound requests if
/// it is still the active connection.
pub(crate) struct OutboundAttachment {
    manager: Arc<AdoptedSessionManager>,
    generation: u64,
}

impl Drop for OutboundAttachment {
    fn drop(&mut self) {
        let detached = {
            let mut guard = lock(&self.manager.outbound);
            if guard
                .as_ref()
                .is_some_and(|slot| slot.generation == self.generation)
            {
                *guard = None;
                true
            } else {
                false
            }
        };
        if detached {
            lock(&self.manager.pending_requests).clear();
        }
    }
}

struct OutboundSlot {
    generation: u64,
    tx: mpsc::UnboundedSender<RawJsonRpcMessage>,
}

/// In-process runtime for locally adopted sessions.
pub(crate) struct AdoptedSessionManager {
    pub(super) store: FsAdoptedStore,
    pub(super) home: Option<PathBuf>,
    register_lock: Mutex<()>,
    outbound: Mutex<Option<OutboundSlot>>,
    outbound_gen: AtomicU64,
    pending_requests: Mutex<HashMap<RequestId, oneshot::Sender<Result<Value, Error>>>>,
    next_request_id: AtomicU64,
    pub(super) sessions: Mutex<HashMap<AdoptedSessionId, Arc<AdoptedSession>>>,
    pub(super) claimed: Mutex<HashSet<PathBuf>>,
    pub(super) shutdown: CancellationToken,
}

pub(super) struct AdoptedSession {
    pub(super) id: AdoptedSessionId,
    pub(super) record: Mutex<AdoptedRecord>,
    pub(super) prompt_pending: AtomicBool,
    pub(super) live: tokio::sync::Mutex<Option<LiveState>>,
    pub(super) cancel: Mutex<Option<CancellationToken>>,
    pub(super) tailer_cancel: Mutex<Option<CancellationToken>>,
    pub(super) always_allowed: Mutex<HashSet<String>>,
}

pub(super) struct LiveState {
    pub(super) started: SystemTime,
    pub(super) fold: Box<dyn TranscriptFold>,
    pub(super) path: Option<PathBuf>,
    pub(super) cursor: Cursor,
    pub(super) pending: VecDeque<LogEvent>,
    pub(super) turn: TranscriptTurn,
    pub(super) seen_alive: bool,
    pub(super) closed_reported: bool,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn internal_error(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InternalError.into(), message)
}

pub(super) fn invalid_params(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidParams.into(), message)
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn user_home_dir() -> Option<PathBuf> {
    crate::config::macrod_directory().and_then(|dir| dir.parent().map(Path::to_path_buf))
}

impl AdoptedSessionManager {
    /// Build a manager backed by `store` and optional user `home` (for native
    /// transcript discovery when an explicit path was not given).
    pub(crate) fn new(store: FsAdoptedStore, home: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Self {
            store,
            home,
            register_lock: Mutex::new(()),
            outbound: Mutex::new(None),
            outbound_gen: AtomicU64::new(0),
            pending_requests: Mutex::new(HashMap::new()),
            next_request_id: AtomicU64::new(0),
            sessions: Mutex::new(HashMap::new()),
            claimed: Mutex::new(HashSet::new()),
            shutdown: CancellationToken::new(),
        })
    }

    /// Build a manager using the harness's persistent store under
    /// `<macrod_root>/adopted/<harness_id>` derived from `config_path` when
    /// absolute (keeping `~/.macrod/macrod.toml` and `~/.macrod/profiles/*.toml`
    /// under `~/.macrod/adopted/<harness_id>` while isolating custom `--config`
    /// paths and tests), falling back to `~/.macrod/adopted/<harness_id>` for
    /// relative paths.
    pub(crate) fn for_daemon(harness_id: harness_id::HarnessId, config_path: &Path) -> Arc<Self> {
        let store = if config_path.is_absolute()
            && let Some(parent) = config_path.parent()
        {
            let root = if parent.file_name().and_then(|name| name.to_str()) == Some("profiles") {
                parent.parent().unwrap_or(parent)
            } else {
                parent
            };
            FsAdoptedStore(root.join("adopted").join(harness_id.to_string()))
        } else {
            FsAdoptedStore::default_for_harness(harness_id).unwrap_or_else(|| {
                let base = config_path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .unwrap_or_else(|| Path::new("."));
                FsAdoptedStore(base.join("adopted").join(harness_id.to_string()))
            })
        };
        Self::new(store, user_home_dir())
    }

    /// Stop all background tailers and cancel pending outbound requests.
    pub(crate) fn shutdown(&self) {
        self.shutdown.cancel();
        lock(&self.pending_requests).clear();
        let sessions: Vec<Arc<AdoptedSession>> = lock(&self.sessions).values().cloned().collect();
        for session in sessions {
            if let Some(cancel) = lock(&session.tailer_cancel).take() {
                cancel.cancel();
            }
        }
    }

    /// Bind an outbound gateway frame channel for the lifetime of a bridge
    /// connection. Reconnects replace the sender and wake any stale pending
    /// requests from the prior connection.
    pub(crate) fn attach_outbound(
        self: &Arc<Self>,
        tx: mpsc::UnboundedSender<RawJsonRpcMessage>,
    ) -> OutboundAttachment {
        let generation = self.outbound_gen.fetch_add(1, Ordering::SeqCst) + 1;
        *lock(&self.outbound) = Some(OutboundSlot { generation, tx });
        lock(&self.pending_requests).clear();
        OutboundAttachment {
            manager: Arc::clone(self),
            generation,
        }
    }

    /// Whether an active runtime gateway bridge channel is currently attached.
    pub(crate) fn is_connected_to_gateway(&self) -> bool {
        lock(&self.outbound).is_some()
    }

    /// Whether `id` is an active outbound request waiting for a client response.
    pub(crate) fn is_pending_request(&self, id: &RequestId) -> bool {
        AdoptedRequestId::is_adopted_request_id(id) || lock(&self.pending_requests).contains_key(id)
    }

    /// Deliver the client's response to an agent->client request minted here
    /// (such as `session/request_permission`).
    pub(crate) fn answered(&self, id: &RequestId, answer: Result<Value, Error>) {
        if let Some(waiter) = lock(&self.pending_requests).remove(id) {
            let _ = waiter.send(answer);
        }
    }

    /// Find an existing adopted record by `(harness_kind, native_session_id)`.
    pub(crate) fn find_by_native(
        &self,
        kind: HarnessKind,
        native_session_id: &NativeSessionId,
    ) -> Option<AdoptedRecord> {
        if let Some(record) = lock(&self.sessions).values().find_map(|session| {
            let record = lock(&session.record);
            record
                .matches_native(kind, native_session_id)
                .then(|| record.clone())
        }) {
            return Some(record);
        }
        self.store
            .list()
            .ok()?
            .into_iter()
            .find(|record| record.matches_native(kind, native_session_id))
    }

    /// Find an existing adopted record bound to `terminal`.
    pub(crate) fn find_by_terminal(&self, terminal: &TerminalAddress) -> Option<AdoptedRecord> {
        if let Some(record) = lock(&self.sessions).values().find_map(|session| {
            let record = lock(&session.record);
            record.matches_terminal(terminal).then(|| record.clone())
        }) {
            return Some(record);
        }
        self.store
            .list()
            .ok()?
            .into_iter()
            .find(|record| record.matches_terminal(terminal))
    }

    /// Idempotently register a local session for remote control.
    ///
    /// Serialized by `register_lock` so concurrent adopt requests for the same
    /// native session or terminal cannot mint duplicate records.
    pub(crate) fn register_adopted(
        &self,
        registration: AdoptRegistration,
    ) -> Result<AdoptedRegistrationResult, Error> {
        let _registration_guard = lock(&self.register_lock);

        let existing = registration
            .native_session_id
            .as_ref()
            .and_then(|id| self.find_by_native(registration.harness_kind, id))
            .or_else(|| {
                registration
                    .steering
                    .terminal_address()
                    .and_then(|terminal| self.find_by_terminal(terminal))
            });

        if let Some(mut record) = existing {
            if let Some(path) = &registration.transcript_path
                && record.transcript_path.is_none()
            {
                lock(&self.claimed).insert(path.clone());
            }
            if merge_registration(&mut record, registration) {
                self.store.save(&record).map_err(|error| {
                    internal_error(format!("could not update adopted session: {error}"))
                })?;
                if let Some(session) = lock(&self.sessions).get(&record.acp_session_id).cloned() {
                    *lock(&session.record) = record.clone();
                }
            }
            self.ensure_in_memory(&record);
            tracing::info!(
                adopted_session_id = %record.acp_session_id,
                harness_kind = %record.harness_kind,
                steering_mode = %record.steering.mode(),
                already_existed = true,
                "adopted session registration matched existing record"
            );
            return Ok(AdoptedRegistrationResult {
                record,
                already_existed: true,
            });
        }

        let acp_session_id = AdoptedSessionId::new_v4();
        if let Some(path) = &registration.transcript_path {
            lock(&self.claimed).insert(path.clone());
        }
        let record = AdoptedRecord {
            version: RECORD_VERSION,
            acp_session_id,
            macro_session_id: None,
            harness_kind: registration.harness_kind,
            native_session_id: registration.native_session_id,
            transcript_path: registration.transcript_path,
            cwd: registration.cwd,
            title: registration.title,
            steering: registration.steering,
            started_at: now_epoch_secs(),
        };
        self.store
            .save(&record)
            .map_err(|error| internal_error(format!("could not save adopted session: {error}")))?;
        self.ensure_in_memory(&record);
        tracing::info!(
            adopted_session_id = %record.acp_session_id,
            harness_kind = %record.harness_kind,
            steering_mode = %record.steering.mode(),
            already_existed = false,
            "registered adopted session"
        );
        Ok(AdoptedRegistrationResult {
            record,
            already_existed: false,
        })
    }

    /// Record the Macro `AgentSessionId` once `POST /agent-sessions` succeeds.
    pub(crate) fn set_macro_session_id(
        &self,
        acp_session_id: &AdoptedSessionId,
        macro_session_id: AgentSessionId,
    ) -> Result<(), Error> {
        let mut record = self
            .load_record(*acp_session_id)
            .ok_or_else(|| invalid_params(format!("unknown adopted session {acp_session_id}")))?;
        record.macro_session_id = Some(macro_session_id);
        self.store
            .save(&record)
            .map_err(|error| internal_error(format!("could not save adopted session: {error}")))?;
        if let Some(session) = lock(&self.sessions).get(acp_session_id).cloned() {
            *lock(&session.record) = record;
        }
        Ok(())
    }

    /// Return the current record for `acp_session_id`, if registered.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "queried by Wave 2A local IPC status handlers")
    )]
    pub(crate) fn get_record(&self, acp_session_id: &AdoptedSessionId) -> Option<AdoptedRecord> {
        self.load_record(*acp_session_id)
    }

    /// `session/list` for adopted sessions: returns live adopted sessions with
    /// `updatedAt` from their transcript mtime so Macro automatically
    /// re-attaches them across reconnects.
    pub(crate) async fn list_sessions(
        &self,
        cwd: Option<&Path>,
    ) -> Result<ListSessionsResponse, Error> {
        use futures::StreamExt as _;

        let stored = self
            .store
            .list()
            .map_err(|error| internal_error(format!("could not list adopted sessions: {error}")))?;
        let mut records: Vec<AdoptedRecord> = futures::stream::iter(
            stored
                .into_iter()
                .filter(|record| cwd.is_none_or(|dir| record.cwd == dir)),
        )
        .map(|record| async move {
            if tailer::is_record_live(&record).await {
                Some(record)
            } else {
                None
            }
        })
        .buffer_unordered(8)
        .filter_map(std::future::ready)
        .collect()
        .await;

        records.sort_by(|a, b| {
            a.started_at
                .cmp(&b.started_at)
                .then_with(|| a.acp_session_id.cmp(&b.acp_session_id))
        });

        Ok(ListSessionsResponse::new(
            records
                .into_iter()
                .map(|record| {
                    let updated_at = record.transcript_path.as_deref().and_then(last_written);
                    SessionInfo::new(record.acp_session_id.to_acp_session_id(), record.cwd)
                        .title(record.title)
                        .updated_at(updated_at)
                })
                .collect(),
        ))
    }

    /// `session/load`: replay the full existing JSONL transcript from offset 0
    /// as `session/update` notifications and start the 250ms live tailer.
    ///
    /// Cancels any existing tailer before awaiting `session.live` and keeps
    /// `live` locked across replay and replacement-tailer setup so background
    /// polling never causes a spurious reload failure and concurrent reloads
    /// serialize cleanly.
    pub(crate) async fn load_session(
        self: &Arc<Self>,
        request: LoadSessionRequest,
    ) -> Result<Value, Error> {
        let id = AdoptedSessionId::parse(&request.session_id.0).map_err(|_| {
            invalid_params(format!("invalid adopted session id {}", request.session_id))
        })?;
        let mut record = self.store.load(id).map_err(|error| {
            invalid_params(format!("could not restore adopted session {id}: {error}"))
        })?;
        let session = self.ensure_in_memory(&record);

        if session.prompt_pending.load(Ordering::SeqCst) {
            return Err(invalid_params("cannot reload during a Macro prompt"));
        }
        if let Some(cancel) = lock(&session.tailer_cancel).take() {
            cancel.cancel();
        }

        let mut live_guard = session.live.lock().await;
        if session.prompt_pending.load(Ordering::SeqCst) {
            return Err(invalid_params("cannot reload during a Macro prompt"));
        }
        if let Ok(latest) = self.store.load(id) {
            record = latest;
        }
        *live_guard = None;

        let started = UNIX_EPOCH + Duration::from_secs(record.started_at);
        let mut path = record.transcript_path.clone();
        if path.is_none() {
            path = self.locate_for_record(&record, started);
            if path.is_some() {
                record.transcript_path = path.clone();
                let _ = self.store.save(&record);
            }
        }
        if let Some(ref claimed_path) = path {
            lock(&self.claimed).insert(claimed_path.clone());
        }

        *lock(&session.record) = record.clone();

        let adapter = adapter_for(record.harness_kind);
        let mut live = LiveState {
            started,
            fold: adapter.new_transcript_fold(),
            path,
            cursor: Cursor::default(),
            pending: VecDeque::new(),
            turn: TranscriptTurn::default(),
            seen_alive: false,
            closed_reported: false,
        };

        // Replay existing history before replying OK to `session/load`.
        self.catch_up(&session, &mut live)?;

        if record.steering.is_bidirectional()
            && matches!(
                tokio::time::timeout(
                    TurnPollingPolicy::DEFAULT.closed_check_timeout,
                    steer::info(&record.steering),
                )
                .await,
                Ok(Ok(_))
            )
        {
            live.seen_alive = true;
        }

        *live_guard = Some(live);
        self.spawn_tailer(&session);
        drop(live_guard);
        tracing::info!(
            adopted_session_id = %id,
            harness_kind = %record.harness_kind,
            steering_mode = %record.steering.mode(),
            "loaded adopted session"
        );
        Ok(json!({"configOptions": []}))
    }

    /// Detach an adopted session: stop its tailer, emit `_session/closed`,
    /// release any claimed transcript path, and remove it from the active
    /// index and persistent store.
    pub(crate) fn detach(&self, acp_session_id: &AdoptedSessionId) -> Result<bool, Error> {
        let removed_mem = lock(&self.sessions).remove(acp_session_id);
        let disk_record = self.store.load(*acp_session_id).ok();
        if let Some(session) = removed_mem {
            if let Some(cancel) = lock(&session.tailer_cancel).take() {
                cancel.cancel();
            }
            if let Some(cancel) = lock(&session.cancel).take() {
                cancel.cancel();
            }
            let transcript = lock(&session.record)
                .transcript_path
                .clone()
                .or_else(|| disk_record.and_then(|record| record.transcript_path));
            if let Some(path) = transcript {
                lock(&self.claimed).remove(&path);
            }
            let _ = self.store.remove(*acp_session_id);
            self.notify_closed(*acp_session_id);
            tracing::info!(adopted_session_id = %acp_session_id, "detached adopted session");
            return Ok(true);
        }
        if let Some(record) = disk_record {
            if let Some(path) = record.transcript_path {
                lock(&self.claimed).remove(&path);
            }
            self.store.remove(*acp_session_id).map_err(|error| {
                internal_error(format!("could not remove adopted session: {error}"))
            })?;
            self.notify_closed(*acp_session_id);
            tracing::info!(adopted_session_id = %acp_session_id, "detached adopted session");
            return Ok(true);
        }
        Ok(false)
    }

    /// Push a text update (and optional `_session/turn_complete`) for harnesses
    /// that do not write a native JSONL transcript.
    pub(crate) fn push_update(
        &self,
        acp_session_id: &AdoptedSessionId,
        text: &str,
        turn_complete: bool,
    ) -> Result<(), Error> {
        let _ = self.require_session(*acp_session_id)?;
        if !text.is_empty() {
            self.notify_update(
                *acp_session_id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": text},
                }),
            );
        }
        if turn_complete {
            self.turn_complete(*acp_session_id, TurnOutcome::Finished);
        }
        Ok(())
    }

    fn load_record(&self, id: AdoptedSessionId) -> Option<AdoptedRecord> {
        if let Some(session) = lock(&self.sessions).get(&id).cloned() {
            return Some(lock(&session.record).clone());
        }
        self.store.load(id).ok()
    }

    pub(super) fn require_session(
        &self,
        id: AdoptedSessionId,
    ) -> Result<Arc<AdoptedSession>, Error> {
        if let Some(session) = lock(&self.sessions).get(&id).cloned() {
            return Ok(session);
        }
        let record = self
            .store
            .load(id)
            .map_err(|_| invalid_params(format!("unknown adopted session {id}")))?;
        Ok(self.ensure_in_memory(&record))
    }

    fn ensure_in_memory(&self, record: &AdoptedRecord) -> Arc<AdoptedSession> {
        let mut sessions = lock(&self.sessions);
        if let Some(existing) = sessions.get(&record.acp_session_id) {
            return Arc::clone(existing);
        }
        let session = Arc::new(AdoptedSession {
            id: record.acp_session_id,
            record: Mutex::new(record.clone()),
            prompt_pending: AtomicBool::new(false),
            live: tokio::sync::Mutex::new(None),
            cancel: Mutex::new(None),
            tailer_cancel: Mutex::new(None),
            always_allowed: Mutex::new(HashSet::new()),
        });
        sessions.insert(record.acp_session_id, Arc::clone(&session));
        session
    }

    /// Encode and enqueue `message` on the active outbound channel. Returns
    /// `true` only when delivered to an active connection.
    pub(super) fn send_value(&self, message: Value) -> bool {
        match serde_json::from_value::<RawJsonRpcMessage>(message) {
            Ok(frame) => lock(&self.outbound)
                .as_ref()
                .is_some_and(|slot| slot.tx.send(frame).is_ok()),
            Err(error) => {
                tracing::warn!(%error, "could not encode an adopted ACP message");
                false
            }
        }
    }

    pub(super) fn notify_update(&self, session_id: AdoptedSessionId, update: Value) {
        self.send_value(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": session_id.as_wire_string(), "update": update},
        }));
    }

    pub(super) fn turn_complete(&self, session_id: AdoptedSessionId, outcome: TurnOutcome) {
        let notification = TurnCompleteNotification {
            session_id: session_id.to_acp_session_id(),
            outcome,
        };
        self.send_value(json!({
            "jsonrpc": "2.0",
            "method": "_session/turn_complete",
            "params": notification,
        }));
    }

    pub(super) fn notify_closed(&self, session_id: AdoptedSessionId) {
        self.send_value(json!({
            "jsonrpc": "2.0",
            "method": "_session/closed",
            "params": {"sessionId": session_id.as_wire_string()},
        }));
    }

    pub(super) fn report_closed(&self, session: &AdoptedSession, live: &mut LiveState) {
        if live.closed_reported {
            return;
        }
        live.closed_reported = true;
        self.notify_closed(session.id);
        if let Some(path) = live
            .path
            .clone()
            .or_else(|| lock(&session.record).transcript_path.clone())
        {
            lock(&self.claimed).remove(&path);
        }
        lock(&self.sessions).remove(&session.id);
        let _ = self.store.remove(session.id);
    }

    /// Send an agent->client JSON-RPC request and wait for its answer,
    /// returning `None` immediately if no outbound channel is attached or when
    /// `cancel`, disconnect, or manager shutdown fires.
    pub(super) async fn call(
        &self,
        method: &str,
        params: Value,
        cancel: &CancellationToken,
    ) -> Option<Result<Value, Error>> {
        let req_id = AdoptedRequestId::new(self.next_request_id.fetch_add(1, Ordering::Relaxed));
        let id = req_id.to_request_id();
        let (tx, rx) = oneshot::channel();
        lock(&self.pending_requests).insert(id.clone(), tx);
        let sent = self.send_value(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        if !sent {
            lock(&self.pending_requests).remove(&id);
            return None;
        }
        let answer = tokio::select! {
            answer = rx => answer.ok(),
            () = cancel.cancelled() => None,
            () = self.shutdown.cancelled() => None,
        };
        lock(&self.pending_requests).remove(&id);
        answer
    }

    #[cfg(test)]
    pub(super) fn pending_request_count(&self) -> usize {
        lock(&self.pending_requests).len()
    }

    #[cfg(test)]
    pub(super) fn is_path_claimed(&self, path: &Path) -> bool {
        lock(&self.claimed).contains(path)
    }
}
