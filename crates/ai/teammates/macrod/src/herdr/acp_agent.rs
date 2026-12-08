//! `macrod herdr-acp`: an ACP agent whose sessions are live coding-agent TUIs
//! (Claude Code or Codex) in herdr windows.
//!
//! macrod runs this as its harness like any other ACP agent, so sessions
//! still open, prompt, stream, and stop through Macro's ACP infrastructure.
//! Behind the protocol, each session is a real interactive `claude` or
//! `codex` in its own herdr tab, rooted at the session's working directory:
//!
//! - the first `session/prompt` opens the tab and starts the agent there
//!   with the session's model and Macro MCP servers;
//! - prompts are typed into the TUI with `herdr agent prompt`;
//! - the agent's own session transcript is tailed and streamed back as
//!   `session/update`s, and its end-of-turn record ends the turn;
//! - a permission dialog in the TUI becomes a `session/request_permission`,
//!   answered by pressing the matching key (see `permission`);
//!   `session/cancel` presses Esc.
//!
//! Anyone watching the herdr window can also type into the TUI directly.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;

use super::HerdrSession;
use super::cli::{AgentLaunch, AgentStatus, HerdrCli, HerdrError};
use super::hub::title_from;
use super::store::{Record, Store};
use super::tail::Cursor;
use crate::acp_line;
use crate::private_file;
use agent_client_protocol::schema::v1::{
    CancelNotification, HttpHeader, InitializeRequest, ListSessionsRequest, ListSessionsResponse,
    LoadSessionRequest, McpServer, NewSessionRequest, Notification as RpcNotification,
    PromptRequest, Request as RpcRequest, RequestId, Response as RpcResponse,
    SessionConfigOptionValue, SessionId, SessionInfo, SetSessionConfigOptionRequest, StopReason,
};
use agent_client_protocol::{
    Error, ErrorCode, JsonRpcMessage as _, RawJsonRpcMessage, RawJsonRpcParams,
};
use agent_fold_core::transcript::{Fold, LogEvent};
use agent_runtime_protocol_core::credential::{
    SESSION_CREDENTIAL_CAPABILITY, SESSION_CREDENTIAL_METHOD,
};
use agent_runtime_protocol_core::turn::{
    FailureNotice, FailureNoticeKind, TurnCompleteNotification, TurnOutcome,
};
use claude_fold::ClaudeLog;
use codex_fold::CodexLog;

mod commands;
mod credential;
mod effort;
mod models;
mod permission;

#[cfg(test)]
use permission::permission_title;
use permission::{OpenTool, track_open_tool};

/// The subcommand macrod's harness config names to run this adapter.
pub(crate) const SUBCOMMAND: &str = "herdr-acp";

const MODEL_CONFIG_ID: &str = "model";
/// Attempts to read one native agent's state while listing live sessions.
const LIVE_SESSION_LOOKUPS: usize = 3;
const DEFAULT_MODEL: &str = "default";
const CLAUDE_MODELS: &[(&str, &str)] = &[
    (DEFAULT_MODEL, "Default (Claude Code's choice)"),
    ("opus", "Opus"),
    ("sonnet", "Sonnet"),
    ("haiku", "Haiku"),
];
const CODEX_MODELS: &[(&str, &str)] = &[
    (DEFAULT_MODEL, "Default (Codex's choice)"),
    ("gpt-6-astra", "GPT-6 Astra"),
    ("gpt-5.6", "GPT-5.6"),
    ("gpt-5.5", "GPT-5.5"),
];
const POLL: Duration = Duration::from_millis(250);
/// Transcript polls per herdr status check.
const STATUS_EVERY: u32 = 4;
/// Consecutive ready status checks, with no transcript ending, that end a
/// turn anyway (slash commands and interrupted turns write no final message).
const SETTLED_CHECKS: u32 = 3;
/// How long the transcript must stay quiet before a ready status ends a turn.
const SETTLED_QUIET: Duration = Duration::from_secs(3);
const QUIET_START: Duration = Duration::from_secs(20);
const MISSING_AGENT_CHECKS: u32 = 5;
/// Esc presses a cancel spends before the native turn is left to run.
const INTERRUPT_PRESSES: u32 = 3;
/// Status checks, one per [`POLL`], after each Esc press.
const INTERRUPT_CHECKS: u32 = 4;
/// Transcript polls per check, while idle, that the session's native agent
/// still exists in herdr.
const CLOSED_CHECK_EVERY: u32 = 20;
/// How long that check may take before it is skipped as inconclusive.
const CLOSED_CHECK_TIMEOUT: Duration = Duration::from_secs(2);
/// Which coding-agent TUI each session runs.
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

impl TuiAgent {
    /// herdr's `--kind` for the agent, which is also its command.
    pub(crate) fn herdr_kind(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    /// Whether the TUI reports its own status through OSC 7501, which
    /// herdr-core relies on to see it working, blocked, or ready.
    pub(crate) fn reports_status(self) -> bool {
        match self {
            Self::Claude => true,
            Self::Codex => false,
        }
    }

    fn models(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Claude => CLAUDE_MODELS,
            Self::Codex => CODEX_MODELS,
        }
    }

    fn log(self) -> Transcript {
        match self {
            Self::Claude => Transcript::Claude(ClaudeLog::default()),
            Self::Codex => Transcript::Codex(CodexLog::default()),
        }
    }
}

/// A session transcript reader for the agent that writes it.
enum Transcript {
    Claude(ClaudeLog),
    Codex(CodexLog),
}

impl Transcript {
    fn entry(&mut self, line: &str) -> Vec<LogEvent> {
        match self {
            Self::Claude(log) => log.entry(line),
            Self::Codex(log) => log.entry(line),
        }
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
                let params = params.map_or(Value::Null, RawJsonRpcParams::into_value);
                adapter.dispatch(&mut requests, id, method.to_string(), params);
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
    /// directory never read the same Codex rollout.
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
    /// The session's Macro prompts, running or waiting their turn.
    prompts: Mutex<PromptQueue>,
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

impl Session {
    fn new(id: String, cwd: PathBuf, mcp_servers: Vec<McpServer>, model: String) -> Self {
        Self {
            id,
            cwd,
            mcp_servers,
            model: Mutex::new(model),
            effort: Mutex::new(None),
            native_id: Mutex::new(None),
            prompt_pending: AtomicBool::new(false),
            prompts: Mutex::new(PromptQueue::default()),
            credential_stale: AtomicBool::new(false),
            live: tokio::sync::Mutex::new(None),
            cancel: Mutex::new(None),
            always_allowed: Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Take the next place in this session's prompt queue for request `id`,
    /// as the request is read so prompts keep the order they arrived in.
    /// `None` when a prompt with this id is already running or waiting: a
    /// resend, whose first copy's answer settles that id.
    fn enqueue_prompt(self: &Arc<Self>, id: RequestId) -> Option<PromptTicket> {
        let mut queue = lock(&self.prompts);
        if !queue.ids.insert(id.clone()) {
            return None;
        }
        let (done, next) = oneshot::channel();
        Some(PromptTicket {
            session: self.clone(),
            id,
            after: queue.tail.replace(next),
            done: Some(done),
            stopped: queue.stopped.clone(),
        })
    }

    /// Whether any Macro prompt is running or waiting its turn.
    fn prompts_queued(&self) -> bool {
        !lock(&self.prompts).ids.is_empty()
    }

    /// Drop the Macro prompts queued so far that are not running yet.
    fn stop_waiting_prompts(&self) {
        let mut queue = lock(&self.prompts);
        queue.stopped.cancel();
        queue.stopped = CancellationToken::new();
    }
}

/// A session's Macro prompts. Macro may send a prompt while an earlier one is
/// still unanswered; it waits behind it, like input typed into the TUI
/// mid-turn, instead of failing.
#[derive(Default)]
struct PromptQueue {
    /// Resolves once the latest queued prompt is answered or dropped.
    tail: Option<oneshot::Receiver<()>>,
    /// Cancelled by a Stop, dropping the prompts queued before it that have
    /// not started; replaced by a fresh token for the prompts after it.
    stopped: CancellationToken,
    /// Request ids of the prompts running or waiting.
    ids: std::collections::HashSet<RequestId>,
}

/// One Macro prompt's place in its session's queue.
struct PromptTicket {
    session: Arc<Session>,
    id: RequestId,
    /// The prompt before this one; resolves once it is answered or dropped.
    after: Option<oneshot::Receiver<()>>,
    /// Dropped (after the id is released) to let the next prompt go.
    done: Option<oneshot::Sender<()>>,
    stopped: CancellationToken,
}

impl PromptTicket {
    /// Wait for the prompts before this one, then hold
    /// [`Session::prompt_pending`]. `Err` when a Stop came first: the prompt
    /// was never typed in, and the ticket still has to [`pass`](Self::pass).
    async fn admit(mut self) -> Result<PromptPending, Self> {
        let stopped = self.stopped.clone();
        let earlier = async {
            if let Some(after) = self.after.take() {
                let _ = after.await;
            }
        };
        tokio::select! {
            biased;
            () = stopped.cancelled() => return Err(self),
            () = earlier => {}
        }
        self.session.prompt_pending.store(true, Ordering::SeqCst);
        Ok(PromptPending(self))
    }

    /// Give up this place without running, once the prompts before it are
    /// done, so the next one keeps its order.
    async fn pass(mut self) {
        if let Some(after) = self.after.take() {
            let _ = after.await;
        }
    }
}

impl Drop for PromptTicket {
    fn drop(&mut self) {
        lock(&self.session.prompts).ids.remove(&self.id);
        self.done.take();
    }
}

/// Holds [`Session::prompt_pending`] and its queue place for one running
/// Macro prompt. The flag clears before the next prompt may start.
struct PromptPending(PromptTicket);

impl Drop for PromptPending {
    fn drop(&mut self) {
        self.0.session.prompt_pending.store(false, Ordering::SeqCst);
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
    log: Transcript,
    path: Option<PathBuf>,
    cursor: Cursor,
    pending: VecDeque<LogEvent>,
    /// Where the transcript read so far leaves the native turn.
    turn: TranscriptTurn,
    /// This process launched the agent or saw it running. Only such an
    /// agent's disappearance is a close: a session restored after herdr
    /// itself restarted finds every agent gone without anyone closing them.
    seen_alive: bool,
    /// `_session/closed` was sent for this agent. A relaunch starts a new
    /// `Live`, so a later close of the new agent is reported again.
    closed_reported: bool,
}

/// Where a session's transcript leaves the native turn. Turn ends come only
/// from the transcript; a herdr status of `working` is not enough, since
/// Claude Code keeps reporting it after its turn while a background shell runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum TranscriptTurn {
    /// A turn has started and its end is not recorded yet, or nothing has
    /// been read.
    #[default]
    Open,
    /// The latest turn's end is the last thing the transcript recorded.
    Ended,
}

/// How a transcript's turn end reads in Macro: only a cancellation is not a
/// finished turn.
fn finished_as(stop: StopReason) -> TurnOutcome {
    match stop {
        StopReason::Cancelled => TurnOutcome::Cancelled,
        // `StopReason` is `#[non_exhaustive]`: any other end is a finished turn.
        _ => TurnOutcome::Finished,
    }
}

/// Whether a native turn is running: herdr reports the agent `working` and
/// the transcript has not recorded the turn's end. `working` after the end
/// only means background commands are still running, and the agent takes
/// a prompt then. A dialog (`blocked`) is not a running turn here.
fn turn_running(status: AgentStatus, live: &Live) -> bool {
    status == AgentStatus::Working && live.turn == TranscriptTurn::Open
}

/// How pressing Esc to stop a native turn went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Interrupted {
    /// The transcript recorded the turn's end, for this reason.
    Ended(StopReason),
    /// herdr reports the agent stopped; the transcript has not said so yet.
    Stopped,
    /// The turn kept running after every press.
    Running,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Adapter {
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

    /// Answer one request on its own task. A prompt takes its place in its
    /// session's queue here, as it is read, so prompts keep their order and a
    /// Stop read after a prompt reaches it.
    fn dispatch(
        self: &Arc<Self>,
        requests: &mut tokio::task::JoinSet<()>,
        id: RequestId,
        method: String,
        params: Value,
    ) {
        let session = PromptRequest::matches_method(&method)
            .then(|| <PromptRequest as serde::Deserialize>::deserialize(&params).ok())
            .flatten()
            .and_then(|request| self.session(&request.session_id).ok());
        let ticket = match session {
            Some(session) => match session.enqueue_prompt(id.clone()) {
                Some(ticket) => Some(ticket),
                None => {
                    tracing::warn!(
                        session = %session.id,
                        request = ?id,
                        "ignoring a prompt resent while its first copy is unanswered"
                    );
                    return;
                }
            },
            None => None,
        };
        let adapter = self.clone();
        requests.spawn(async move {
            let _pending = match ticket {
                Some(ticket) => match ticket.admit().await {
                    Ok(pending) => Some(pending),
                    Err(stopped) => {
                        adapter.respond(id, Err(not_delivered()));
                        stopped.pass().await;
                        return;
                    }
                },
                None => None,
            };
            adapter.respond_to_request(id, &method, params).await;
        });
    }

    fn cancel(self: &Arc<Self>, session: &SessionId) {
        let Ok(session) = self.session(session) else {
            return;
        };
        session.stop_waiting_prompts();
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
            // Read the status under the lock: a prompt that took the session
            // first leaves an earlier status stale by the time this runs.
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
            // Esc at an idle prompt opens Claude Code's rewind menu, so a
            // turn the transcript already ended gets no press.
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
                "agentInfo": {"name": "macrod-herdr", "version": env!("CARGO_PKG_VERSION")},
            }))
        } else if ListSessionsRequest::matches_method(method) {
            let request: ListSessionsRequest = self::params(params)?;
            serde_json::to_value(self.list_sessions(request.cwd.as_deref()).await?)
                .map_err(Error::into_internal_error)
        } else if NewSessionRequest::matches_method(method) {
            let request: NewSessionRequest = self::params(params.clone())?;
            every_mcp_server_fits(&params, &request.mcp_servers)?;
            self.new_session(request)
        } else if method == SESSION_CREDENTIAL_METHOD {
            self.session_credential(&self::params(params)?).await
        } else if LoadSessionRequest::matches_method(method) {
            let request: LoadSessionRequest = self::params(params.clone())?;
            every_mcp_server_fits(&params, &request.mcp_servers)?;
            self.load_session(request).await
        } else if SetSessionConfigOptionRequest::matches_method(method) {
            let request: SetSessionConfigOptionRequest = self::params(params)?;
            let session = self.session(&request.session_id)?;
            let SessionConfigOptionValue::ValueId { value } = &request.value else {
                return Err(invalid_params("unsupported configuration value"));
            };
            match &*request.config_id.0 {
                MODEL_CONFIG_ID => self.set_model(&session, &value.0).await,
                effort::CONFIG_ID if self.options.kind == TuiAgent::Codex => {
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

    /// `session/list`: stored sessions whose Herdr agent still runs, oldest
    /// first, in `cwd` when given. Read-only: the client's following
    /// `session/load` attaches them. A closed agent is not live, so it is
    /// never reopened; other lookup failures are retried before a session is
    /// left out. Each carries `updatedAt`, its transcript's last write, when
    /// it has one: the client restores recently active sessions at once, so
    /// work typed into the agent's pane keeps reaching Macro.
    async fn list_sessions(&self, cwd: Option<&Path>) -> Result<ListSessionsResponse, Error> {
        use futures::StreamExt as _;
        let Some(herdr) = &self.herdr else {
            return Ok(ListSessionsResponse::new(Vec::new()));
        };
        let stored = self
            .store
            .list()
            .map_err(|error| internal_error(format!("could not list native sessions: {error}")))?;
        let mut records: Vec<Record> = futures::stream::iter(
            stored.into_iter().filter(|record| {
                record.kind == self.options.kind && cwd.is_none_or(|cwd| record.cwd == cwd)
            }),
        )
        .map(|record| async move {
            let name = agent_name(&record.id);
            for _ in 0..LIVE_SESSION_LOOKUPS {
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
        let session = Arc::new(Session::new(
            id.clone(),
            request.cwd,
            request.mcp_servers,
            self.options
                .model
                .clone()
                .unwrap_or_else(|| DEFAULT_MODEL.to_owned()),
        ));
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
            if existing.prompt_pending.load(Ordering::SeqCst) || existing.prompts_queued() {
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
            log: self.options.kind.log(),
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
        let session = Arc::new(Session::new(
            id.to_owned(),
            record.cwd,
            request.mcp_servers,
            record.model.clone(),
        ));
        *lock(&session.native_id) = record.native_id;
        // ACP load stages this complete history until our successful response.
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
        tokio::spawn(async move {
            let mut ticks = 0u32;
            // A turn started in the TUI: only its transcript or a settled
            // native status can end it.
            let mut open = false;
            let mut settled = 0u32;
            let mut last_output = Instant::now();
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => break,
                    () = tokio::time::sleep(POLL) => {}
                }
                let (Some(adapter), Some(session)) = (adapter.upgrade(), session.upgrade()) else {
                    break;
                };
                if session.prompt_pending.load(Ordering::SeqCst) {
                    continue;
                }
                // A Macro prompt owns the reader until its response is sent.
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
                        // A prompt's wait or a Stop may have relayed the
                        // turn's end meanwhile.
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
                if ticks.is_multiple_of(STATUS_EVERY) {
                    adapter.sync_model(&session, live).await;
                    // Interrupted turns, killed CLIs, and CLI events nothing
                    // answers write no turn end; herdr still sees the TUI idle.
                    if open {
                        settled = if adapter.native_idle(live).await {
                            settled + 1
                        } else {
                            0
                        };
                        if settled >= SETTLED_CHECKS && last_output.elapsed() >= SETTLED_QUIET {
                            tracing::info!(session = %session.id, "native turn settled without a transcript ending");
                            adapter.turn_complete(&session.id, TurnOutcome::Finished);
                            live.turn = TranscriptTurn::Ended;
                            open = false;
                            settled = 0;
                        }
                    }
                }
                if ticks.is_multiple_of(CLOSED_CHECK_EVERY)
                    && let Some(herdr) = &adapter.herdr
                {
                    adapter.report_if_closed(herdr, &session, live).await;
                }
            }
        });
    }

    /// Tell the client, once per native agent, that the agent was closed in
    /// herdr - its tab or pane ended by the person or the agent. Only herdr's
    /// explicit `agent_not_found` for an agent this process saw running
    /// counts: a socket error, timeout, or unreadable answer may be transient,
    /// and an agent missing since startup was lost, not closed. The next
    /// prompt still relaunches the session.
    async fn report_if_closed(&self, herdr: &HerdrCli, session: &Session, live: &mut Live) {
        if live.closed_reported {
            return;
        }
        let error =
            match tokio::time::timeout(CLOSED_CHECK_TIMEOUT, herdr.agent_info(&live.name)).await {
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
            json!({"jsonrpc":"2.0", "method":"_session/closed", "params":{"sessionId":session.id}}),
        );
    }

    /// Whether herdr reports the session's native agent done with its turn.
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
            json!({"jsonrpc":"2.0", "method":"_session/turn_complete", "params":notification}),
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
            // Queued like input typed into the TUI mid-turn: the prompt waits
            // for the native turn, which streams and asks for permission
            // meanwhile, and a stop interrupts that turn.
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
                    // Read the transcript after the status, so a turn the
                    // status already shows has its prompt recorded by now.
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
                    // An interrupted native turn ends "cancelled" too; only a
                    // Stop from Macro drops the waiting prompt, which then
                    // answers as not delivered.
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
            return Err(internal_error("the Claude Code window did not start"));
        };

        // Relay whatever the native session did before this prompt, so a
        // turn end already in the transcript never ends this prompt's turn.
        self.catch_up(session, live)?;
        if cancel.is_cancelled() {
            return Err(not_delivered());
        }
        // The observer cannot acquire this session until the turn ends. Publish
        // native settings now, while the freshly started composer is visible.
        self.sync_model(session, live).await;
        if self.options.kind == TuiAgent::Codex
            && let Some(requested) = effort::command(text)
        {
            let requested = requested?;
            let message = tokio::select! {
                () = cancel.cancelled() => return Ok(StopReason::Cancelled),
                result = tokio::time::timeout(Duration::from_secs(20), self.codex_effort(session, live, requested)) => {
                    result.map_err(|_| internal_error("effort change was not confirmed; check the native session in Herdr"))??
                }
            };
            self.notify_update(
                &session.id,
                json!({
                    "sessionUpdate":"agent_message_chunk", "content":{"type":"text","text":message},
                }),
            );
            return Ok(StopReason::EndTurn);
        }
        herdr.prompt_agent(&live.name, text).await?;
        if let Some(command) = commands::native_control(self.options.kind, text) {
            // Herdr acknowledges PTY delivery, not the resulting setting. These
            // commands need not write a transcript entry or start a model turn.
            self.notify_update(&session.id, json!({
                "sessionUpdate": "agent_message_chunk",
                "content": {"type": "text", "text": format!(
                    "Sent `{command}` to {} in Herdr. Check its response and complete any confirmation there.",
                    self.options.kind.herdr_kind(),
                )},
            }));
            return Ok(StopReason::EndTurn);
        }
        let outcome = self.follow(herdr, session, live, &cancel, false).await;
        *lock(&session.cancel) = None;
        self.save(session, guard.as_ref())?;
        outcome
    }

    /// Dismiss the exit confirmation a second Ctrl-C in Herdr leaves behind,
    /// so the prompt waiting on it can run. Returns whether it pressed Esc.
    async fn stay(&self, herdr: &HerdrCli, name: &str) -> Result<bool, Error> {
        let before = herdr.agent_info(name).await?;
        let screen = herdr.read_agent(name).await?;
        if !super::controls::exit_confirmation(self.options.kind, &screen) {
            return Ok(false);
        }
        let after = herdr.agent_info(name).await?;
        let current = herdr.read_agent(name).await?;
        if !super::controls::same_dialog(
            &screen,
            &current,
            before.state_change_seq,
            after.state_change_seq,
            after.status,
        ) {
            return Ok(false);
        }
        herdr.send_keys(name, &["esc"]).await?;
        tracing::info!(
            agent = name,
            "dismissed the native exit confirmation for a queued prompt"
        );
        tokio::time::sleep(POLL).await;
        Ok(true)
    }

    /// Open the session's herdr window and start the agent in it.
    async fn launch(
        &self,
        herdr: &HerdrCli,
        session: &Session,
        first_prompt: &str,
    ) -> Result<Live, Error> {
        let kind = self.options.kind;
        let label = title_from(first_prompt).unwrap_or_else(|| kind.herdr_kind().to_owned());

        let model = lock(&session.model).clone();
        let mut args = Vec::new();
        let resume = lock(&session.native_id).clone();
        if let Some(id) = &resume {
            args.extend([
                if kind == TuiAgent::Claude {
                    "--resume"
                } else {
                    "resume"
                }
                .to_owned(),
                id.clone(),
            ]);
        }
        if model != DEFAULT_MODEL && resume.is_none() {
            args.extend(["--model".to_owned(), model.clone()]);
        }
        if kind == TuiAgent::Claude {
            if resume.is_none() {
                args.extend(["--session-id".to_owned(), session.id.clone()]);
            }
            if let Some(mode) = &self.options.permission_mode {
                args.extend(["--permission-mode".to_owned(), mode.clone()]);
            }
            if let Some(config) = self.write_mcp_config(session)? {
                args.extend([
                    "--mcp-config".to_owned(),
                    config.to_string_lossy().into_owned(),
                ]);
            }
        }
        let mut environment = None;
        if kind == TuiAgent::Codex && !session.mcp_servers.is_empty() {
            let prepared = super::mcp::codex(
                &self.store.0.join("mcp").join(&session.id),
                &session.mcp_servers,
            )
            .map_err(|error| internal_error(error.to_string()))?;
            args.extend(prepared.args);
            environment = Some(prepared.environment);
        }
        args.extend(self.options.agent_args.iter().cloned());
        self.record_launch(session)?;
        let name = agent_name(&session.id);
        let started = std::time::SystemTime::now();
        let window = herdr
            .launch_agent(&AgentLaunch {
                name: &name,
                kind: kind.herdr_kind(),
                reports_status: kind.reports_status(),
                cwd: &session.cwd,
                label: &label,
                focus: !self.options.no_focus,
                environment: environment.as_deref(),
                args: &args,
            })
            .await?;
        tracing::info!(
            session = %session.id,
            pane = %window.pane_id,
            agent = kind.herdr_kind(),
            "agent started in herdr"
        );
        if kind == TuiAgent::Claude {
            *lock(&session.native_id) = Some(session.id.clone());
        }
        Ok(Live {
            session: session.id.clone(),
            cwd: session.cwd.clone(),
            started,
            name,
            log: self.options.kind.log(),
            path: None,
            cursor: Cursor::default(),
            pending: VecDeque::new(),
            turn: TranscriptTurn::default(),
            seen_alive: true,
            closed_reported: false,
        })
    }

    /// Hand Claude Code the MCP servers Macro gave the session, in a file
    /// only this user can read: the entries carry session credentials.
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

    /// Stream the turn from the transcript until it ends. `running` says
    /// the native turn is known to have started, so it may end without
    /// ever reporting `working` (a dialog dismissed in Herdr).
    async fn follow(
        self: &Arc<Self>,
        herdr: &HerdrCli,
        session: &Arc<Session>,
        live: &mut Live,
        cancel: &CancellationToken,
        running: bool,
    ) -> Result<StopReason, Error> {
        let started = Instant::now();
        let mut ticks = 0u32;
        let mut settled = 0u32;
        let mut missing = 0u32;
        let mut active = running;
        let mut open_tool: Option<OpenTool> = None;
        // Bumped whenever a dialog is asked about or goes away, so a late
        // answer from Macro never presses keys into a different dialog.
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
                    // Answering `cancelled` now would end the turn in Macro
                    // while the agent keeps working; follow it to its end.
                    tracing::warn!(session = %session.id, "the native turn kept running after Esc");
                    interrupt_failed = true;
                }
                () = tokio::time::sleep(POLL) => {}
            }
            let (moved, ended) = self.forward(session, live, &mut open_tool)?;
            if moved {
                last_output = Instant::now();
            }
            if let Some(stop) = ended {
                return Ok(stop);
            }

            ticks += 1;
            if !ticks.is_multiple_of(STATUS_EVERY) {
                continue;
            }
            // A startup screen may have hidden the footer before submission.
            // Retry without waiting for a model response to release the observer.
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
                    if missing >= MISSING_AGENT_CHECKS {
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
                        let current = generation.fetch_add(1, Ordering::SeqCst) + 1;
                        self.ask_permission(session, live, open_tool.clone(), current, &generation);
                    }
                }
                // Even after the transcript's turn end: a slash command such
                // as `/compact` works without writing a transcript turn, and
                // only its status shows it took the prompt.
                AgentStatus::Working => {
                    active = true;
                    settled = 0;
                }
                AgentStatus::Idle | AgentStatus::Done => {
                    settled += 1;
                    if active && settled >= SETTLED_CHECKS && last_output.elapsed() >= SETTLED_QUIET
                    {
                        self.forward(session, live, &mut open_tool)?;
                        live.turn = TranscriptTurn::Ended;
                        return Ok(StopReason::EndTurn);
                    }
                    if !active && started.elapsed() > QUIET_START {
                        return Err(internal_error(
                            "the native TUI did not confirm prompt submission; check its input in Herdr",
                        ));
                    }
                }
                AgentStatus::Unknown => {}
            }
        }
    }

    /// Relay new transcript lines. Returns whether anything moved and the
    /// stop reason if the turn ended.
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
        while let Some(event) = live.pending.pop_front() {
            match event {
                LogEvent::ModelChanged(model) => {
                    self.report_model(session, live, &model)?;
                }
                LogEvent::Update(update) => {
                    moved = true;
                    // After a turn end, any new record belongs to a new turn:
                    // a typed prompt or the CLI's own (a background task's
                    // notification).
                    live.turn = TranscriptTurn::Open;
                    // Codex logs a command only once it has run, so its log
                    // never names the call a permission dialog is about.
                    if self.options.kind == TuiAgent::Claude {
                        track_open_tool(open_tool, &update);
                    }
                    self.notify_update(&session.id, update);
                }
                LogEvent::TurnEnded(stop) => {
                    live.turn = TranscriptTurn::Ended;
                    self.turn_complete(&session.id, finished_as(stop));
                    ended = Some(stop);
                    break;
                }
                // A waiting Macro prompt owns the next turn: the item joins
                // it, and only the prompt's own turn end may answer it.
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

    /// Relay everything the transcript has recorded so far.
    fn catch_up(&self, session: &Session, live: &mut Live) -> Result<(), Error> {
        loop {
            let offset = live.cursor.offset;
            self.forward(session, live, &mut None)?;
            if offset == live.cursor.offset && live.pending.is_empty() {
                return Ok(());
            }
        }
    }

    /// Press Esc until herdr reports the agent `idle` or `done` or the
    /// transcript records the turn's end, and say which happened.
    /// One press is not proof: in Claude Code's vim editor mode the first
    /// Esc only leaves insert mode. No press follows a stop, since Esc at an
    /// idle Claude Code prompt opens its rewind menu; while a background
    /// shell runs, Claude Code reports `working` after the stop, so only
    /// the transcript shows it.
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
        let mut presses = 0;
        let outcome = 'pressing: loop {
            // A turn end not yet relayed needs no press.
            if let Some(stop) = self.forward(session, live, open_tool)?.1 {
                break Interrupted::Ended(stop);
            }
            if presses == INTERRUPT_PRESSES {
                break Interrupted::Running;
            }
            presses += 1;
            herdr.send_keys(&live.name, &["esc"]).await?;
            for _ in 0..INTERRUPT_CHECKS {
                tokio::time::sleep(POLL).await;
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

    /// Where the agent writes the session's transcript, once it exists.
    /// Claude Code names it after the id this adapter gave it; Codex mints
    /// its own id, which herdr reports once the session is live.
    fn locate(&self, live: &Live, agent_session: Option<&str>) -> Option<PathBuf> {
        let home = self.home.as_deref()?;
        let path = match self.options.kind {
            TuiAgent::Claude => find_claude_transcript(&home.join(".claude"), &live.session),
            TuiAgent::Codex => {
                let sessions = home.join(".codex").join("sessions");
                let claimed = lock(&self.claimed);
                agent_session
                    .and_then(|id| find_codex_rollout(&sessions, id))
                    .or_else(|| newest_codex_rollout(&sessions, &live.cwd, live.started, &claimed))
            }
        }?;
        lock(&self.claimed).insert(path.clone());
        Some(path)
    }

    /// Read whole new lines from the session's transcript.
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
            .flat_map(|line| live.log.entry(&line))
            .collect())
    }
}

/// When `transcript` was last written, as RFC 3339, or `None` when it cannot
/// be read.
fn last_written(transcript: &Path) -> Option<String> {
    let modified = std::fs::metadata(transcript).ok()?.modified().ok()?;
    Some(
        chrono::DateTime::<chrono::Utc>::from(modified)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    )
}

/// A herdr agent name for the session: `[a-z][a-z0-9_-]{0,31}`.
pub(crate) fn agent_name(session: &str) -> String {
    let short: String = session
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(12)
        .collect::<String>()
        .to_ascii_lowercase();
    format!("macro-{short}")
}

fn config_options(kind: TuiAgent, current: &str) -> Value {
    let mut options = kind
        .models()
        .iter()
        .map(|(value, name)| json!({"value": value, "name": name}))
        .collect::<Vec<_>>();
    if !kind.models().iter().any(|(value, _)| *value == current) {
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

/// ACP `mcpServers` entries in Claude Code's `--mcp-config` shape.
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
            McpServer::Stdio(stdio) => Some((
                stdio.name.clone(),
                json!({
                    "command": stdio.command,
                    "args": stdio.args,
                    "env": stdio
                        .env
                        .iter()
                        .map(|variable| (variable.name.clone(), Value::from(variable.value.clone())))
                        .collect::<serde_json::Map<_, _>>(),
                }),
            )),
            _ => None,
        })
        .collect()
}

fn codex_rollouts(sessions: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![sessions.to_owned()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            if path.is_dir() {
                stack.push(path);
            } else if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(".jsonl"))
            {
                found.push(path);
            }
        }
    }
    found
}

/// The newest unclaimed rollout Codex started in `cwd` since `since`, for
/// when herdr cannot name the Codex session.
fn newest_codex_rollout(
    sessions: &Path,
    cwd: &Path,
    since: std::time::SystemTime,
    claimed: &std::collections::HashSet<PathBuf>,
) -> Option<PathBuf> {
    let since = since
        .checked_sub(Duration::from_secs(2))
        .unwrap_or(std::time::UNIX_EPOCH);
    codex_rollouts(sessions)
        .into_iter()
        .filter(|path| !claimed.contains(path))
        .filter_map(|path| {
            let modified = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok()?;
            (modified >= since).then_some((modified, path))
        })
        .filter(|(_, path)| rollout_cwd(path).is_some_and(|dir| dir == cwd))
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

/// The working directory in a rollout's leading `session_meta` record.
fn rollout_cwd(path: &Path) -> Option<PathBuf> {
    use std::io::BufRead as _;
    let mut first = String::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?)
        .read_line(&mut first)
        .ok()?;
    let meta: Value = serde_json::from_str(&first).ok()?;
    (meta.get("type")?.as_str()? == "session_meta")
        .then(|| meta.pointer("/payload/cwd")?.as_str().map(PathBuf::from))
        .flatten()
}

/// `rollout-<time>-<session>.jsonl` under Codex's dated session folders.
fn find_codex_rollout(sessions: &Path, session: &str) -> Option<PathBuf> {
    if session.is_empty() {
        return None;
    }
    let suffix = format!("-{session}.jsonl");
    codex_rollouts(sessions).into_iter().find(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(&suffix))
    })
}

fn find_claude_transcript(claude_home: &Path, session: &str) -> Option<PathBuf> {
    if session.is_empty() {
        return None;
    }
    let file = format!("{session}.jsonl");
    std::fs::read_dir(claude_home.join("projects"))
        .ok()?
        .filter_map(Result::ok)
        .map(|project| project.path().join(&file))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod test;
