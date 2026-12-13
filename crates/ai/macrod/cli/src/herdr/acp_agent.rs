//! `macrod herdr-acp`: an ACP agent whose sessions are live coding-agent TUIs
//! (Claude Code or Codex) in herdr windows.
//!
//! All harness-specific logic (transcript folding, path discovery, dialog
//! recognition, launch flags, model/effort pickers, and slash commands) lives
//! in [`macrod_core::adapter::HarnessAdapter`]. This module stays a pure async
//! ACP/Herdr orchestration shell with zero `if kind == ...` branches.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agent_client_protocol::schema::v1::{
    CancelNotification, HttpHeader, InitializeRequest, ListSessionsRequest, ListSessionsResponse,
    LoadSessionRequest, McpServer, NewSessionRequest, Notification as RpcNotification,
    PromptRequest, Request as RpcRequest, RequestId, Response as RpcResponse,
    SessionConfigOptionValue, SessionId, SessionInfo, SetSessionConfigOptionRequest, StopReason,
};
use agent_client_protocol::{
    Error, ErrorCode, JsonRpcMessage as _, RawJsonRpcMessage, RawJsonRpcParams,
};
use agent_fold_core::transcript::LogEvent;
use agent_runtime_protocol_core::credential::{
    SESSION_CREDENTIAL_CAPABILITY, SESSION_CREDENTIAL_METHOD,
};
use agent_runtime_protocol_core::turn::{
    FailureNotice, FailureNoticeKind, TurnCompleteNotification, TurnOutcome,
};
use macrod_core::adapter::{
    DialogRecognition, HarnessAdapter, NativeLaunchSpec, OpenTool, TranscriptFold, adapter_for,
};
use macrod_core::domain::{
    DEFAULT_MODEL_SLUG, DialogGeneration, DialogIdentity, HarnessKind, LogicalKey, ModelSlug,
    NativeSessionId, ScreenSnapshot, TerminalAddress, TranscriptTurn, TurnPollingPolicy,
    finished_as,
};
use macrod_core::permission::apply_tool_track_action;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use super::HerdrSession;
use super::cli::{AgentLaunch, AgentStatus, HerdrCli, HerdrError};
use super::hub::title_from;
use super::store::{Record, Store};
use crate::acp_line;
use crate::native_bridge::tail::Cursor;
use crate::native_bridge::transcript_fs::{last_written, locate_transcript};
use crate::private_file;

mod commands;
mod credential;
mod effort;
mod models;
mod permission;

/// The subcommand macrod's harness config names to run this adapter.
pub(crate) const SUBCOMMAND: &str = "herdr-acp";

const MODEL_CONFIG_ID: &str = "model";

/// Which coding-agent TUI `macrod herdr-acp` runs. Thin CLI wrapper over
/// [`HarnessKind`].
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    clap::ValueEnum,
    serde::Serialize,
    serde::Deserialize,
)]
pub(crate) enum TuiAgent {
    /// Claude Code (`claude`).
    #[default]
    Claude,
    /// OpenAI Codex (`codex`).
    Codex,
}

impl From<TuiAgent> for HarnessKind {
    fn from(kind: TuiAgent) -> Self {
        match kind {
            TuiAgent::Claude => Self::ClaudeCode,
            TuiAgent::Codex => Self::Codex,
        }
    }
}

impl TuiAgent {
    /// Resolve the cohesive [`HarnessAdapter`] for this CLI kind.
    pub(crate) fn adapter(self) -> &'static dyn HarnessAdapter {
        adapter_for(self.into())
    }

    /// herdr's `--kind` for the agent, which is also its command.
    pub(crate) fn herdr_kind(self) -> &'static str {
        self.adapter()
            .herdr_kind()
            .expect("TuiAgent variants always have a herdr_kind")
    }
}

/// How `macrod herdr-acp` runs its agents.
#[derive(Debug, Clone, Default)]
pub(crate) struct AdapterOptions {
    /// Private storage shared with the dispatcher's repository preparation.
    pub state_dir: Option<PathBuf>,
    /// Native model ID for new sessions.
    pub model: Option<String>,
    /// The agent TUI sessions run.
    pub kind: TuiAgent,
    /// Passed to Claude Code as `--permission-mode`.
    pub permission_mode: Option<String>,
    /// Open session windows in the background instead of switching to them.
    pub no_focus: bool,
    /// Extra arguments for every agent launch, after the adapter's own.
    pub agent_args: Vec<String>,
}

fn internal_error(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InternalError.into(), message)
}

fn invalid_params(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidParams.into(), message)
}

/// A prompt that was stopped before it was typed into the TUI. Answering
/// `cancelled` would read in Macro as a message the agent saw.
fn not_delivered() -> Error {
    let notice = FailureNotice {
        kind: FailureNoticeKind::PromptNotDelivered,
        title: "Message not delivered".to_owned(),
        body: "The turn running in Herdr was stopped before this message was typed in, so the agent never received it. Send it again.".to_owned(),
        link: None,
    };
    internal_error("the prompt was stopped before it reached the native agent")
        .data(serde_json::to_value(notice).ok())
}

impl From<HerdrError> for Error {
    fn from(error: HerdrError) -> Self {
        internal_error(error.to_string())
    }
}

/// Decode a request's params as the schema type its method takes.
fn params<Params: serde::de::DeserializeOwned>(params: Value) -> Result<Params, Error> {
    serde_json::from_value(params).map_err(|error| invalid_params(error.to_string()))
}

/// The schema skips `mcpServers` entries it cannot read; a session missing
/// one of its servers would start without saying so, so refuse it instead.
fn every_mcp_server_fits(params: &Value, decoded: &[McpServer]) -> Result<(), Error> {
    let sent = params
        .get("mcpServers")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if sent == decoded.len() {
        Ok(())
    } else {
        Err(invalid_params(
            "an mcpServers entry does not fit the ACP schema",
        ))
    }
}

/// The session's network MCP servers. A stdio entry is a command line the
/// native agent would run as the operator at launch, before any permission
/// dialog; Macro sends only HTTP servers, so one is dropped, never run.
fn network_mcp_servers(servers: Vec<McpServer>) -> Vec<McpServer> {
    servers
        .into_iter()
        .filter(|server| {
            let McpServer::Stdio(stdio) = server else {
                return true;
            };
            // The name only: the command, arguments and environment can
            // hold credentials.
            tracing::warn!(mcp_server = %stdio.name, "dropped an MCP server that would run a local command");
            false
        })
        .collect()
}

mod environment {
    macro_env_var::maybe_env_var! {
        pub struct Home;
    }
}

/// Serve ACP on stdin/stdout until stdin closes.
pub async fn run(options: AdapterOptions) -> rootcause::Result<()> {
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Value>();
    let writer = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(message) = out_rx.recv().await {
            let mut line = message.to_string();
            line.push('\n');
            if stdout.write_all(line.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
                return;
            }
        }
    });

    let herdr = HerdrSession::detect()?;
    let home = environment::Home::new().and_then(|home| home.value().map(PathBuf::from));
    let state_dir = options
        .state_dir
        .clone()
        .or_else(|| {
            home.as_ref()
                .map(|home| home.join(".macrod/herdr/standalone"))
        })
        .ok_or_else(|| rootcause::report!("HOME or --state-dir is required"))?;
    let shutdown = CancellationToken::new();
    let adapter = Arc::new(Adapter {
        out: out_tx,
        pending: Mutex::new(HashMap::new()),
        next_id: AtomicU64::new(0),
        sessions: Mutex::new(HashMap::new()),
        herdr: herdr.as_ref().map(HerdrSession::cli),
        options,
        home,
        store: Store(state_dir),
        shutdown: shutdown.clone(),
        claimed: Mutex::new(std::collections::HashSet::new()),
    });

    let mut requests = tokio::task::JoinSet::new();
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        while requests.try_join_next().is_some() {}
        if line.trim().is_empty() {
            continue;
        }
        let message = match serde_json::from_str::<RawJsonRpcMessage>(&line) {
            Ok(message) => message,
            Err(error) => {
                let error = if error.is_data() {
                    Error::invalid_request()
                } else {
                    Error::parse_error()
                };
                adapter.respond(RequestId::Null, Err(error));
                continue;
            }
        };
        match message {
            RawJsonRpcMessage::Request(RpcRequest { id, method, params }) => {
                let adapter = adapter.clone();
                let params = params.map_or(Value::Null, RawJsonRpcParams::into_value);
                requests.spawn(async move {
                    let prompt_session = PromptRequest::matches_method(&method)
                        .then(|| <PromptRequest as serde::Deserialize>::deserialize(&params).ok())
                        .flatten()
                        .and_then(|request| adapter.session(&request.session_id).ok());
                    if prompt_session
                        .as_ref()
                        .is_some_and(|session| session.prompt_pending.swap(true, Ordering::SeqCst))
                    {
                        adapter.respond(id, Err(invalid_params("a prompt is already in progress")));
                        return;
                    }
                    let _pending = prompt_session
                        .as_ref()
                        .map(|session| PromptPending(&session.prompt_pending));
                    adapter.respond_to_request(id, &method, params).await;
                });
            }
            RawJsonRpcMessage::Notification(RpcNotification { method, params })
                if CancelNotification::matches_method(&method) =>
            {
                match self::params::<CancelNotification>(
                    params.map_or(Value::Null, RawJsonRpcParams::into_value),
                ) {
                    Ok(cancel) => adapter.cancel(&cancel.session_id),
                    Err(error) => {
                        tracing::warn!(error = %error.message, "session/cancel params do not fit their schema");
                    }
                }
            }
            RawJsonRpcMessage::Notification(_) => {}
            RawJsonRpcMessage::Response(RpcResponse::Result { id, result }) => {
                adapter.answered(&id, Ok(result));
            }
            RawJsonRpcMessage::Response(RpcResponse::Error { id, error }) => {
                adapter.answered(&id, Err(error));
            }
        }
    }
    shutdown.cancel();
    requests.abort_all();
    while requests.join_next().await.is_some() {}
    lock(&adapter.pending).clear();
    drop(adapter);
    let _ = writer.await;
    Ok(())
}

struct Adapter {
    store: Store,
    shutdown: CancellationToken,
    out: mpsc::UnboundedSender<Value>,
    pending: Mutex<HashMap<RequestId, oneshot::Sender<Result<Value, Error>>>>,
    next_id: AtomicU64,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    herdr: Option<HerdrCli>,
    options: AdapterOptions,
    home: Option<PathBuf>,
    /// Transcripts already bound to a session, so two sessions in the same
    /// directory never read the same rollout.
    claimed: Mutex<std::collections::HashSet<PathBuf>>,
}

struct Session {
    id: String,
    cwd: PathBuf,
    mcp_servers: Vec<McpServer>,
    model: Mutex<String>,
    effort: Mutex<Option<String>>,
    native_id: Mutex<Option<String>>,
    prompt_pending: AtomicBool,
    /// The running native agent holds a Macro credential the session has
    /// replaced since it launched; the next Macro prompt relaunches it.
    credential_stale: AtomicBool,
    live: tokio::sync::Mutex<Option<Live>>,
    cancel: Mutex<Option<CancellationToken>>,
    /// Tools a user in Macro chose to always allow for this session, where
    /// the native dialog had no "don't ask again" answer of its own.
    always_allowed: Mutex<std::collections::HashSet<String>>,
}

struct PermissionEpoch(Arc<AtomicU64>);
impl Drop for PermissionEpoch {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Holds [`Session::prompt_pending`] for one Macro prompt.
struct PromptPending<'a>(&'a AtomicBool);

impl Drop for PromptPending<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct PromptCancellation<'a>(&'a Mutex<Option<CancellationToken>>);

impl Drop for PromptCancellation<'_> {
    fn drop(&mut self) {
        lock(self.0).take();
    }
}

/// A session's running TUI.
struct Live {
    session: String,
    cwd: PathBuf,
    started: std::time::SystemTime,
    name: String,
    log: Box<dyn TranscriptFold>,
    path: Option<PathBuf>,
    cursor: Cursor,
    pending: VecDeque<LogEvent>,
    /// Where the transcript read so far leaves the native turn.
    turn: TranscriptTurn,
    /// This process launched the agent or saw it running.
    seen_alive: bool,
    /// `_session/closed` was sent for this agent.
    closed_reported: bool,
}

fn turn_running(status: AgentStatus, live: &Live) -> bool {
    status == AgentStatus::Working && live.turn == TranscriptTurn::Open
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Interrupted {
    Ended(StopReason),
    Stopped,
    Running,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Adapter {
    fn adapter(&self) -> &'static dyn HarnessAdapter {
        self.options.kind.adapter()
    }

    fn send(&self, message: Value) {
        let _ = self.out.send(message);
    }

    fn respond(&self, id: RequestId, result: Result<Value, Error>) {
        match serde_json::to_value(RawJsonRpcMessage::response(id, result)) {
            Ok(message) => self.send(message),
            Err(error) => tracing::warn!(%error, "could not encode an ACP response"),
        }
    }

    fn notify_update(&self, session: &str, update: Value) {
        self.send(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": session, "update": update},
        }));
    }

    /// Send a request to the client and wait for its answer: `None` when
    /// the client went away first.
    async fn call(&self, method: &str, params: Value) -> Option<Result<Value, Error>> {
        let id = RequestId::Str(format!(
            "macrod-herdr-{}",
            self.next_id.fetch_add(1, Ordering::Relaxed)
        ));
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id.clone(), tx);
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let answer = tokio::select! {
            answer = rx => answer.ok(),
            () = self.shutdown.cancelled() => None,
        };
        lock(&self.pending).remove(&id);
        answer
    }

    fn answered(&self, id: &RequestId, answer: Result<Value, Error>) {
        if let Some(waiter) = lock(&self.pending).remove(id) {
            let _ = waiter.send(answer);
        }
    }

    fn session(&self, id: &SessionId) -> Result<Arc<Session>, Error> {
        lock(&self.sessions)
            .get(&*id.0)
            .cloned()
            .ok_or_else(|| invalid_params(format!("unknown session {id}")))
    }

    fn cancel(self: &Arc<Self>, session: &SessionId) {
        let Ok(session) = self.session(session) else {
            return;
        };
        if let Some(cancel) = lock(&session.cancel).as_ref() {
            cancel.cancel();
            return;
        }
        let Some(herdr) = self.herdr.clone() else {
            return;
        };
        let adapter = self.clone();
        let name = agent_name(&session.id);
        tokio::spawn(async move {
            let mut guard = session.live.lock().await;
            let Some(live) = guard.as_mut() else {
                return;
            };
            let native_id = lock(&session.native_id).clone();
            let Ok(info) = herdr.agent_info(&name).await else {
                return;
            };
            if native_id.is_none() || info.session_id != native_id {
                return;
            }
            if info.status != AgentStatus::Blocked && !turn_running(info.status, live) {
                return;
            }
            match adapter.interrupt(&herdr, &session, live, &mut None).await {
                Ok(Interrupted::Ended(_) | Interrupted::Stopped) => {}
                Ok(Interrupted::Running) => {
                    tracing::warn!(%name, "the native turn kept running after Esc");
                }
                Err(error) => {
                    tracing::warn!(error = %error.message, "could not interrupt native turn");
                }
            }
        });
    }

    async fn request(self: &Arc<Self>, method: &str, params: Value) -> Result<Value, Error> {
        if InitializeRequest::matches_method(method) {
            Ok(json!({
                "protocolVersion": 1,
                "agentCapabilities": {
                    "loadSession": true,
                    "sessionCapabilities": {"list": {}},
                    "_meta": {(SESSION_CREDENTIAL_CAPABILITY): true},
                    "promptCapabilities": {"image": false, "audio": false, "embeddedContext": false},
                },
                "authMethods": [],
                "agentInfo": {"name": "macrod-herdr", "version": crate::update::VERSION},
            }))
        } else if ListSessionsRequest::matches_method(method) {
            let request: ListSessionsRequest = self::params(params)?;
            serde_json::to_value(self.list_sessions(request.cwd.as_deref()).await?)
                .map_err(Error::into_internal_error)
        } else if NewSessionRequest::matches_method(method) {
            let mut request: NewSessionRequest = self::params(params.clone())?;
            every_mcp_server_fits(&params, &request.mcp_servers)?;
            request.mcp_servers = network_mcp_servers(request.mcp_servers);
            self.new_session(request)
        } else if method == SESSION_CREDENTIAL_METHOD {
            self.session_credential(&self::params(params)?).await
        } else if LoadSessionRequest::matches_method(method) {
            let mut request: LoadSessionRequest = self::params(params.clone())?;
            every_mcp_server_fits(&params, &request.mcp_servers)?;
            request.mcp_servers = network_mcp_servers(request.mcp_servers);
            self.load_session(request).await
        } else if SetSessionConfigOptionRequest::matches_method(method) {
            let request: SetSessionConfigOptionRequest = self::params(params)?;
            let session = self.session(&request.session_id)?;
            let SessionConfigOptionValue::ValueId { value } = &request.value else {
                return Err(invalid_params("unsupported configuration value"));
            };
            match &*request.config_id.0 {
                MODEL_CONFIG_ID => self.set_model(&session, &value.0).await,
                effort::CONFIG_ID if self.adapter().supports_effort_config() => {
                    self.set_effort(&session, &value.0).await
                }
                _ => Err(invalid_params("unsupported configuration option")),
            }
        } else if PromptRequest::matches_method(method) {
            let request: PromptRequest = self::params(params)?;
            let session = self.session(&request.session_id)?;
            let text = acp_line::prompt_text(&request.prompt);
            self.prompt(&session, &text)
                .await
                .map(|stop| json!({"stopReason": stop}))
        } else {
            Err(Error::new(
                ErrorCode::MethodNotFound.into(),
                format!("{method} is not supported"),
            ))
        }
    }

    async fn list_sessions(&self, cwd: Option<&Path>) -> Result<ListSessionsResponse, Error> {
        use futures::StreamExt as _;
        let Some(herdr) = &self.herdr else {
            return Ok(ListSessionsResponse::new(Vec::new()));
        };
        let stored = self
            .store
            .list()
            .map_err(|error| internal_error(format!("could not list native sessions: {error}")))?;
        let lookups = TurnPollingPolicy::DEFAULT.live_session_lookups.get();
        let mut records: Vec<Record> = futures::stream::iter(
            stored.into_iter().filter(|record| {
                record.kind == self.options.kind && cwd.is_none_or(|cwd| record.cwd == cwd)
            }),
        )
        .map(|record| async move {
            let name = agent_name(&record.id);
            for _ in 0..lookups {
                match herdr.agent_info(&name).await {
                    Ok(_) => return Some(record),
                    Err(error) if error.missing_agent() => return None,
                    Err(error) => {
                        tracing::warn!(%name, %error, "could not tell whether a native agent still runs");
                    }
                }
            }
            None
        })
        .buffer_unordered(8)
        .filter_map(std::future::ready)
        .collect()
        .await;
        records.sort_by(|a, b| a.started.cmp(&b.started).then_with(|| a.id.cmp(&b.id)));
        Ok(ListSessionsResponse::new(
            records
                .into_iter()
                .map(|record| {
                    let updated_at = record.transcript.as_deref().and_then(last_written);
                    SessionInfo::new(SessionId::new(record.id), record.cwd).updated_at(updated_at)
                })
                .collect(),
        ))
    }

    fn new_session(self: &Arc<Self>, request: NewSessionRequest) -> Result<Value, Error> {
        let id = uuid::Uuid::new_v4().to_string();
        let session = Arc::new(Session {
            id: id.clone(),
            cwd: request.cwd,
            mcp_servers: request.mcp_servers,
            model: Mutex::new(
                self.options
                    .model
                    .clone()
                    .unwrap_or_else(|| DEFAULT_MODEL_SLUG.to_owned()),
            ),
            native_id: Mutex::new(None),
            effort: Mutex::new(None),
            prompt_pending: AtomicBool::new(false),
            credential_stale: AtomicBool::new(false),
            live: tokio::sync::Mutex::new(None),
            cancel: Mutex::new(None),
            always_allowed: Mutex::new(std::collections::HashSet::new()),
        });
        self.save(&session, None)?;
        lock(&self.sessions).insert(id.clone(), session.clone());
        self.observe(&session);
        Ok(json!({"sessionId": id, "configOptions": self.session_options(&session)}))
    }

    fn save(&self, session: &Session, live: Option<&Live>) -> Result<(), Error> {
        self.store
            .save(&Record {
                version: 1,
                id: session.id.clone(),
                kind: self.options.kind,
                cwd: session.cwd.clone(),
                model: lock(&session.model).clone(),
                native_id: lock(&session.native_id).clone(),
                transcript: live.and_then(|live| live.path.clone()),
                started: live
                    .map(|live| live.started)
                    .unwrap_or_else(std::time::SystemTime::now)
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            })
            .map_err(|error| internal_error(format!("could not save native session: {error}")))
    }

    async fn load_session(self: &Arc<Self>, request: LoadSessionRequest) -> Result<Value, Error> {
        let id = &*request.session_id.0;
        let existing = lock(&self.sessions).get(id).cloned();
        if let Some(existing) = &existing {
            let mut live = existing
                .live
                .try_lock()
                .map_err(|_| invalid_params("cannot reload during a Macro prompt"))?;
            if existing.prompt_pending.load(Ordering::SeqCst) {
                return Err(invalid_params("cannot reload during a Macro prompt"));
            }
            *live = None;
            lock(&self.sessions).remove(id);
        }
        let record = self.store.load(id).map_err(|error| {
            internal_error(format!("could not restore native session: {error}"))
        })?;
        if record.kind != self.options.kind || request.cwd != record.cwd {
            return Err(invalid_params(
                "saved session belongs to a different agent or workspace",
            ));
        }
        let mut live = Live {
            session: id.to_owned(),
            cwd: record.cwd.clone(),
            started: std::time::UNIX_EPOCH + Duration::from_secs(record.started),
            name: agent_name(id),
            log: self.adapter().new_transcript_fold(),
            path: record.transcript,
            cursor: Cursor::default(),
            pending: VecDeque::new(),
            turn: TranscriptTurn::default(),
            seen_alive: false,
            closed_reported: false,
        };
        if live.path.is_none() {
            live.path = self.locate(&live, record.native_id.as_deref());
        }
        let session = Arc::new(Session {
            id: id.to_owned(),
            cwd: record.cwd,
            mcp_servers: request.mcp_servers,
            model: Mutex::new(record.model.clone()),
            effort: Mutex::new(None),
            native_id: Mutex::new(record.native_id),
            prompt_pending: AtomicBool::new(false),
            credential_stale: AtomicBool::new(false),
            live: tokio::sync::Mutex::new(None),
            cancel: Mutex::new(None),
            always_allowed: Mutex::new(std::collections::HashSet::new()),
        });
        self.catch_up(&session, &mut live)?;
        self.sync_model(&session, &live).await;
        self.check_credential(&session).await;
        *session.live.lock().await = Some(live);
        lock(&self.sessions).insert(id.to_owned(), session.clone());
        self.observe(&session);
        Ok(json!({"configOptions": self.session_options(&session)}))
    }

    fn observe(self: &Arc<Self>, session: &Arc<Session>) {
        let adapter = Arc::downgrade(self);
        let session = Arc::downgrade(session);
        let shutdown = self.shutdown.clone();
        let policy = TurnPollingPolicy::DEFAULT;
        tokio::spawn(async move {
            let mut ticks = 0u32;
            let mut open = false;
            let mut settled = 0u32;
            let mut last_output = Instant::now();
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => break,
                    () = tokio::time::sleep(policy.poll_interval) => {}
                }
                let (Some(adapter), Some(session)) = (adapter.upgrade(), session.upgrade()) else {
                    break;
                };
                if session.prompt_pending.load(Ordering::SeqCst) {
                    continue;
                }
                let Ok(mut guard) = session.live.try_lock() else {
                    continue;
                };
                let Some(live) = guard.as_mut() else {
                    continue;
                };
                ticks = ticks.wrapping_add(1);
                match adapter.forward(&session, live, &mut None) {
                    Ok((moved, ended)) => {
                        if moved {
                            last_output = Instant::now();
                            settled = 0;
                        }
                        open =
                            ended.is_none() && live.turn == TranscriptTurn::Open && (open || moved);
                    }
                    Err(error) => {
                        tracing::warn!(session = %session.id, error = %error.message, "native transcript observation stopped");
                        adapter.turn_complete(
                            &session.id,
                            TurnOutcome::Failed {
                                message: "native transcript could not be read; reload the session"
                                    .to_owned(),
                            },
                        );
                        break;
                    }
                }
                if ticks.is_multiple_of(policy.status_every.get()) {
                    adapter.sync_model(&session, live).await;
                    if open {
                        settled = if adapter.native_idle(live).await {
                            settled + 1
                        } else {
                            0
                        };
                        if settled >= policy.settled_checks.get()
                            && last_output.elapsed() >= policy.settled_quiet
                        {
                            tracing::info!(session = %session.id, "native turn settled without a transcript ending");
                            adapter.turn_complete(&session.id, TurnOutcome::Finished);
                            live.turn = TranscriptTurn::Ended;
                            open = false;
                            settled = 0;
                        }
                    }
                }
                if ticks.is_multiple_of(policy.closed_check_every.get())
                    && let Some(herdr) = &adapter.herdr
                {
                    adapter.report_if_closed(herdr, &session, live).await;
                }
            }
        });
    }

    async fn report_if_closed(&self, herdr: &HerdrCli, session: &Session, live: &mut Live) {
        if live.closed_reported {
            return;
        }
        let error = match tokio::time::timeout(
            TurnPollingPolicy::DEFAULT.closed_check_timeout,
            herdr.agent_info(&live.name),
        )
        .await
        {
            Ok(Ok(_)) => {
                live.seen_alive = true;
                return;
            }
            Ok(Err(error)) => error,
            Err(_) => return,
        };
        if !live.seen_alive || !error.missing_agent() {
            return;
        }
        live.closed_reported = true;
        tracing::info!(session = %session.id, "native agent was closed in herdr");
        self.send(
            json!({"jsonrpc": "2.0", "method": "_session/closed", "params": {"sessionId": session.id}}),
        );
    }

    async fn native_idle(&self, live: &Live) -> bool {
        let Some(herdr) = &self.herdr else {
            return false;
        };
        herdr
            .agent_info(&live.name)
            .await
            .is_ok_and(|info| info.status.is_idle())
    }

    fn turn_complete(&self, session: &str, outcome: TurnOutcome) {
        let notification = TurnCompleteNotification {
            session_id: SessionId::new(session),
            outcome,
        };
        self.send(
            json!({"jsonrpc": "2.0", "method": "_session/turn_complete", "params": notification}),
        );
    }

    async fn prompt(
        self: &Arc<Self>,
        session: &Arc<Session>,
        text: &str,
    ) -> Result<StopReason, Error> {
        let herdr = self.herdr.as_ref().ok_or_else(|| {
            internal_error("macrod herdr-acp needs a macrod started inside herdr")
        })?;
        let cancel = CancellationToken::new();
        *lock(&session.cancel) = Some(cancel.clone());
        let _cancellation = PromptCancellation(&session.cancel);

        let mut guard = session.live.lock().await;
        if let Some(live) = guard.as_mut() {
            let wait = tracing::info_span!(
                "macrod.herdr.prompt_wait",
                session_id = %session.id,
                native_turns = tracing::field::Empty,
                exit_dismissed = tracing::field::Empty,
                native_status = tracing::field::Empty,
                outcome = tracing::field::Empty,
            );
            let mut native_turns = 0u32;
            let mut exit_dismissed = false;
            let waited: Result<_, Error> = async {
                loop {
                    if cancel.is_cancelled() {
                        return Ok(None);
                    }
                    let info = herdr.agent_info(&live.name).await;
                    self.catch_up(session, live)?;
                    if !info.as_ref().is_ok_and(|info| {
                        info.status == AgentStatus::Blocked || turn_running(info.status, live)
                    }) {
                        if let Ok(info) = &info {
                            wait.record("native_status", <&str>::from(info.status));
                        }
                        return Ok(Some(info));
                    }
                    if info
                        .as_ref()
                        .is_ok_and(|info| info.status == AgentStatus::Blocked)
                        && self.stay(herdr, &live.name).await?
                    {
                        exit_dismissed = true;
                        continue;
                    }
                    native_turns += 1;
                    self.follow(herdr, session, live, &cancel, true).await?;
                    if cancel.is_cancelled() {
                        return Ok(None);
                    }
                }
            }
            .instrument(wait.clone())
            .await;
            wait.record("native_turns", native_turns);
            wait.record("exit_dismissed", exit_dismissed);
            let waited = waited.inspect_err(|error| {
                wait.record("outcome", "failed");
                tracing::warn!(parent: &wait, error = %error.message, "queued prompt failed while waiting");
            })?;
            let Some(info) = waited else {
                wait.record("outcome", "not_delivered");
                return Err(not_delivered());
            };
            wait.record("outcome", "ready");
            match info {
                Ok(info) => {
                    if info.cwd.as_ref().is_some_and(|cwd| cwd != &session.cwd)
                        || info
                            .session_id
                            .as_ref()
                            .zip(lock(&session.native_id).as_ref())
                            .is_some_and(|(actual, expected)| actual != expected)
                    {
                        return Err(invalid_params(
                            "Herdr agent identity no longer matches this session",
                        ));
                    }
                }
                Err(error) if error.missing_agent() => {
                    let old = guard.take().expect("live session was checked above");
                    let mut restarted = self.launch(herdr, session, text).await?;
                    restarted.path = old.path;
                    restarted.cursor = old.cursor;
                    restarted.log = old.log;
                    restarted.pending = old.pending;
                    restarted.turn = old.turn;
                    *guard = Some(restarted);
                    self.save(session, guard.as_ref())?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        self.refresh_stale_credential(herdr, session, &mut guard, text, &cancel)
            .await?;
        if guard.is_none() {
            *guard = Some(self.launch(herdr, session, text).await?);
            self.save(session, guard.as_ref())?;
        }
        let Some(live) = guard.as_mut() else {
            return Err(internal_error("the native agent window did not start"));
        };

        self.catch_up(session, live)?;
        if cancel.is_cancelled() {
            return Err(not_delivered());
        }
        self.sync_model(session, live).await;
        if let Some(parsed) = self.adapter().parse_effort_command(text) {
            let command = parsed.map_err(invalid_params)?;
            let message = tokio::select! {
                () = cancel.cancelled() => return Ok(StopReason::Cancelled),
                result = tokio::time::timeout(
                    Duration::from_secs(20),
                    self.apply_effort_command(session, live, command),
                ) => {
                    result.map_err(|_| internal_error("effort change was not confirmed; check the native session in Herdr"))??
                }
            };
            self.notify_update(
                &session.id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": message},
                }),
            );
            return Ok(StopReason::EndTurn);
        }
        herdr.prompt_agent(&live.name, text).await?;
        if let Some(command) = commands::native_control(self.adapter(), text) {
            self.notify_update(
                &session.id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "Sent `{command}` to {} in Herdr. Check its response and complete any confirmation there.",
                            self.options.kind.herdr_kind(),
                        ),
                    },
                }),
            );
            return Ok(StopReason::EndTurn);
        }
        let outcome = self.follow(herdr, session, live, &cancel, false).await;
        *lock(&session.cancel) = None;
        self.save(session, guard.as_ref())?;
        outcome
    }

    /// Dismiss the exit confirmation a second Ctrl-C in Herdr leaves behind,
    /// so the prompt waiting on it can run. Returns whether it pressed a key.
    async fn stay(&self, herdr: &HerdrCli, name: &str) -> Result<bool, Error> {
        let before = herdr.agent_info(name).await?;
        let screen = ScreenSnapshot::new(herdr.read_agent(name).await?);
        let DialogRecognition::ExitConfirmation { dismiss_key } =
            self.adapter().classify_dialog(&screen, None)
        else {
            return Ok(false);
        };
        let identity = DialogIdentity::new(before.state_change_seq, screen);
        let after = herdr.agent_info(name).await?;
        let current = ScreenSnapshot::new(herdr.read_agent(name).await?);
        if !identity.matches(after.state_change_seq, &current, after.status) {
            return Ok(false);
        }
        let key = dismiss_key.as_herdr_key();
        herdr.send_keys(name, &[key.as_ref()]).await?;
        tracing::info!(
            agent = name,
            "dismissed the native exit confirmation for a queued prompt"
        );
        tokio::time::sleep(TurnPollingPolicy::DEFAULT.poll_interval).await;
        Ok(true)
    }

    /// Open the session's herdr window and start the agent in it.
    async fn launch(
        &self,
        herdr: &HerdrCli,
        session: &Session,
        first_prompt: &str,
    ) -> Result<Live, Error> {
        let adapter = self.adapter();
        let herdr_kind = self.options.kind.herdr_kind();
        let label = title_from(first_prompt).unwrap_or_else(|| herdr_kind.to_owned());

        let raw_model = lock(&session.model).clone();
        let model = ModelSlug::try_new(&raw_model).unwrap_or_else(|_| ModelSlug::default_policy());
        let resume_raw = lock(&session.native_id).clone();
        let resume_native_id = resume_raw
            .as_deref()
            .and_then(|id| NativeSessionId::try_new(id).ok());

        // Plan probe tells us which MCP configuration transport this harness uses.
        let probe_plan = adapter.build_launch_args(&NativeLaunchSpec {
            session_id: &session.id,
            model: &model,
            resume_native_id: resume_native_id.as_ref(),
            permission_mode: self.options.permission_mode.as_deref(),
            mcp_config_path: None,
            extra_args: &[],
        });

        let mcp_config_path = if probe_plan.uses_json_mcp_config {
            self.write_mcp_config(session)?
        } else {
            None
        };
        let mut plan = adapter.build_launch_args(&NativeLaunchSpec {
            session_id: &session.id,
            model: &model,
            resume_native_id: resume_native_id.as_ref(),
            permission_mode: self.options.permission_mode.as_deref(),
            mcp_config_path: mcp_config_path.as_deref(),
            extra_args: &self.options.agent_args,
        });

        let mut environment = None;
        if probe_plan.uses_codex_mcp_env && !session.mcp_servers.is_empty() {
            let prepared = super::mcp::codex(
                &self.store.0.join("mcp").join(&session.id),
                &session.mcp_servers,
            )
            .map_err(|error| internal_error(error.to_string()))?;
            // Insert Codex MCP args before user-supplied extra args.
            let insert_at = plan
                .args
                .len()
                .saturating_sub(self.options.agent_args.len());
            plan.args.splice(insert_at..insert_at, prepared.args);
            environment = Some(prepared.environment);
        }

        self.record_launch(session)?;
        let name = agent_name(&session.id);
        let started = std::time::SystemTime::now();
        let window = herdr
            .launch_agent(&AgentLaunch {
                name: &name,
                kind: herdr_kind,
                reports_status: adapter.reports_osc_status(),
                cwd: &session.cwd,
                label: &label,
                focus: !self.options.no_focus,
                environment: environment.as_deref(),
                args: &plan.args,
            })
            .await?;
        tracing::info!(
            session = %session.id,
            pane = %window.pane_id,
            agent = herdr_kind,
            "agent started in herdr"
        );
        if plan.binds_session_id_as_native_id {
            *lock(&session.native_id) = Some(session.id.clone());
        }
        Ok(Live {
            session: session.id.clone(),
            cwd: session.cwd.clone(),
            started,
            name,
            log: adapter.new_transcript_fold(),
            path: None,
            cursor: Cursor::default(),
            pending: VecDeque::new(),
            turn: TranscriptTurn::default(),
            seen_alive: true,
            closed_reported: false,
        })
    }

    fn write_mcp_config(&self, session: &Session) -> Result<Option<PathBuf>, Error> {
        let servers = claude_mcp_servers(&session.mcp_servers);
        if servers.is_empty() {
            return Ok(None);
        }
        let dir = self.store.0.join("mcp");
        std::fs::create_dir_all(&dir).map_err(|error| internal_error(error.to_string()))?;
        let path = dir.join(format!("{}.mcp.json", session.id));
        let body = json!({"mcpServers": servers}).to_string();
        private_file::write(&path, body.as_bytes())
            .map_err(|error| internal_error(error.to_string()))?;
        Ok(Some(path))
    }

    async fn follow(
        self: &Arc<Self>,
        herdr: &HerdrCli,
        session: &Arc<Session>,
        live: &mut Live,
        cancel: &CancellationToken,
        running: bool,
    ) -> Result<StopReason, Error> {
        let policy = TurnPollingPolicy::DEFAULT;
        let started = Instant::now();
        let mut ticks = 0u32;
        let mut settled = 0u32;
        let mut missing = 0u32;
        let mut active = running;
        let mut open_tool: Option<OpenTool> = None;
        let generation = Arc::new(AtomicU64::new(0));
        let mut asking = false;
        let mut last_output = Instant::now();
        let mut asked_seq = None;
        let mut interrupt_failed = false;
        let _epoch = PermissionEpoch(generation.clone());
        loop {
            tokio::select! {
                () = cancel.cancelled(), if !interrupt_failed => {
                    match self.interrupt(herdr, session, live, &mut open_tool).await? {
                        Interrupted::Ended(stop) => return Ok(stop),
                        Interrupted::Stopped => {
                            self.forward(session, live, &mut open_tool)?;
                            live.turn = TranscriptTurn::Ended;
                            return Ok(StopReason::Cancelled);
                        }
                        Interrupted::Running => {}
                    }
                    tracing::warn!(session = %session.id, "the native turn kept running after Esc");
                    interrupt_failed = true;
                }
                () = tokio::time::sleep(policy.poll_interval) => {}
            }
            let (moved, ended) = self.forward(session, live, &mut open_tool)?;
            if moved {
                last_output = Instant::now();
            }
            if let Some(stop) = ended {
                return Ok(stop);
            }

            ticks += 1;
            if !ticks.is_multiple_of(policy.status_every.get()) {
                continue;
            }
            let needs_settings = lock(&session.effort).is_none();
            if needs_settings {
                self.sync_model(session, live).await;
            }
            let info = match herdr.agent_info(&live.name).await {
                Ok(info) => {
                    missing = 0;
                    if info.session_id.is_some() {
                        *lock(&session.native_id) = info.session_id.clone();
                    }
                    if live.path.is_none() {
                        live.path = self.locate(live, info.session_id.as_deref());
                    }
                    self.save(session, Some(live))?;
                    info
                }
                Err(error) => {
                    missing += 1;
                    if missing >= policy.missing_target_checks.get() {
                        return Err(internal_error(format!(
                            "the agent's herdr window is gone: {error}"
                        )));
                    }
                    continue;
                }
            };
            let status = info.status;
            if asked_seq.is_some_and(|seq| seq != info.state_change_seq) {
                asking = false;
                generation.fetch_add(1, Ordering::SeqCst);
            }
            if status != AgentStatus::Blocked && std::mem::take(&mut asking) {
                generation.fetch_add(1, Ordering::SeqCst);
            }
            match status {
                AgentStatus::Blocked => {
                    settled = 0;
                    if !std::mem::replace(&mut asking, true) {
                        asked_seq = Some(info.state_change_seq);
                        let current =
                            DialogGeneration::new(generation.fetch_add(1, Ordering::SeqCst) + 1);
                        self.ask_permission(session, live, open_tool.clone(), current, &generation);
                    }
                }
                AgentStatus::Working => {
                    active = true;
                    settled = 0;
                }
                AgentStatus::Idle | AgentStatus::Done => {
                    settled += 1;
                    if active
                        && settled >= policy.settled_checks.get()
                        && last_output.elapsed() >= policy.settled_quiet
                    {
                        self.forward(session, live, &mut open_tool)?;
                        live.turn = TranscriptTurn::Ended;
                        return Ok(StopReason::EndTurn);
                    }
                    if !active && started.elapsed() > policy.quiet_start {
                        return Err(internal_error(
                            "the native TUI did not confirm prompt submission; check its input in Herdr",
                        ));
                    }
                }
                AgentStatus::Unknown => {}
            }
        }
    }

    fn forward(
        &self,
        session: &Session,
        live: &mut Live,
        open_tool: &mut Option<OpenTool>,
    ) -> Result<(bool, Option<StopReason>), Error> {
        let mut moved = false;
        let mut ended = None;
        if live.pending.is_empty() {
            live.pending = self.drain(live)?.into();
        }
        let adapter = self.adapter();
        while let Some(event) = live.pending.pop_front() {
            match event {
                LogEvent::ModelChanged(model) => {
                    self.report_model(session, live, &model)?;
                }
                LogEvent::Update(update) => {
                    moved = true;
                    live.turn = TranscriptTurn::Open;
                    apply_tool_track_action(adapter, open_tool, &update);
                    self.notify_update(&session.id, update);
                }
                LogEvent::TurnEnded(stop) => {
                    live.turn = TranscriptTurn::Ended;
                    self.turn_complete(&session.id, finished_as(stop));
                    ended = Some(stop);
                    break;
                }
                LogEvent::LateUpdate(update) => {
                    moved = true;
                    self.notify_update(&session.id, update);
                    if !session.prompt_pending.load(Ordering::SeqCst) {
                        self.turn_complete(&session.id, TurnOutcome::Finished);
                    }
                }
            }
        }
        Ok((moved, ended))
    }

    fn catch_up(&self, session: &Session, live: &mut Live) -> Result<(), Error> {
        loop {
            let offset = live.cursor.offset();
            self.forward(session, live, &mut None)?;
            if offset == live.cursor.offset() && live.pending.is_empty() {
                return Ok(());
            }
        }
    }

    #[tracing::instrument(
        name = "macrod.herdr.interrupt",
        skip_all,
        fields(herdr.agent = %live.name, presses, stopped),
        err(Debug)
    )]
    async fn interrupt(
        &self,
        herdr: &HerdrCli,
        session: &Session,
        live: &mut Live,
        open_tool: &mut Option<OpenTool>,
    ) -> Result<Interrupted, Error> {
        let policy = TurnPollingPolicy::DEFAULT;
        let mut presses = 0;
        let esc = LogicalKey::Esc.as_herdr_key();
        let outcome = 'pressing: loop {
            if let Some(stop) = self.forward(session, live, open_tool)?.1 {
                break Interrupted::Ended(stop);
            }
            if presses == policy.interrupt_presses.get() {
                break Interrupted::Running;
            }
            presses += 1;
            herdr.send_keys(&live.name, &[esc.as_ref()]).await?;
            for _ in 0..policy.interrupt_checks.get() {
                tokio::time::sleep(policy.poll_interval).await;
                let status = herdr.agent_info(&live.name).await?.status;
                if let Some(stop) = self.forward(session, live, open_tool)?.1 {
                    break 'pressing Interrupted::Ended(stop);
                }
                if status.is_idle() {
                    break 'pressing Interrupted::Stopped;
                }
            }
        };
        let span = tracing::Span::current();
        span.record("presses", presses);
        span.record("stopped", !matches!(outcome, Interrupted::Running));
        Ok(outcome)
    }

    fn locate(&self, live: &Live, agent_session: Option<&str>) -> Option<PathBuf> {
        let home = self.home.as_deref()?;
        let adapter = self.adapter();
        let native_hint = agent_session
            .or_else(|| {
                let probe = adapter.build_launch_args(&NativeLaunchSpec {
                    session_id: &live.session,
                    model: &ModelSlug::default_policy(),
                    resume_native_id: None,
                    permission_mode: None,
                    mcp_config_path: None,
                    extra_args: &[],
                });
                probe
                    .binds_session_id_as_native_id
                    .then_some(live.session.as_str())
            })
            .and_then(|raw| NativeSessionId::try_new(raw).ok());
        let mut claimed = lock(&self.claimed);
        let path = locate_transcript(
            adapter.kind(),
            home,
            &live.cwd,
            native_hint.as_ref(),
            live.started,
            &claimed,
        )?;
        claimed.insert(path.clone());
        Some(path)
    }

    fn drain(&self, live: &mut Live) -> Result<Vec<LogEvent>, Error> {
        if live.path.is_none() {
            live.path = self.locate(live, None);
        }
        let Some(path) = &live.path else {
            return Ok(Vec::new());
        };
        let lines = live.cursor.read(path).map_err(|error| {
            internal_error(format!("could not read native transcript: {error}"))
        })?;
        Ok(lines
            .into_iter()
            .flat_map(|line| live.log.feed_line(&line))
            .collect())
    }
}

/// A herdr agent name for the session: `[a-z][a-z0-9_-]{0,31}`.
pub(crate) fn agent_name(session: &str) -> String {
    TerminalAddress::for_session(session).as_str().to_owned()
}

fn config_options(adapter: &dyn HarnessAdapter, current: &str) -> Value {
    let models = adapter.default_models();
    let mut options = models
        .iter()
        .map(|(value, name)| json!({"value": value, "name": name}))
        .collect::<Vec<_>>();
    if !models.iter().any(|(value, _)| *value == current) {
        options.push(json!({"value": current, "name": current}));
    }
    json!([{
        "id": MODEL_CONFIG_ID,
        "name": "Model",
        "category": "model",
        "type": "select",
        "currentValue": current,
        "options": options,
    }])
}

/// ACP `mcpServers` network entries in Claude Code's `--mcp-config` shape.
pub(crate) fn claude_mcp_servers(servers: &[McpServer]) -> serde_json::Map<String, Value> {
    let headers = |headers: &[HttpHeader]| -> serde_json::Map<String, Value> {
        headers
            .iter()
            .map(|header| (header.name.clone(), header.value.clone().into()))
            .collect()
    };
    servers
        .iter()
        .filter_map(|server| match server {
            McpServer::Http(http) => Some((
                http.name.clone(),
                json!({"type": "http", "url": http.url, "headers": headers(&http.headers)}),
            )),
            McpServer::Sse(sse) => Some((
                sse.name.clone(),
                json!({"type": "sse", "url": sse.url, "headers": headers(&sse.headers)}),
            )),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod test;
