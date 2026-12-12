//! Owner-only local IPC server (embedded in [`crate::daemon::Daemon`]) and
//! client (used by `macrod mcp`).
//!
//! - **Unix:** `~/.macrod/run/<profile>.sock` inside a `0700` directory with
//!   `0600` socket permissions, owner-verified stale-socket cleanup
//!   (`ECONNREFUSED` only; never clobbers a live daemon), and peer
//!   `UID == geteuid()` verification via `UnixStream::peer_cred()`
//!   (`SO_PEERCRED` on Linux, `getpeereid` / `LOCAL_PEERCRED` on macOS/BSD)
//!   before reading any bytes.
//! - **Windows:** Owner-only Named Pipe
//!   (`\\.\pipe\macrod-mcp-<sid_dir_hash>-<profile>`) created with an explicit
//!   Protected DACL granting access only to the current user's SID and
//!   rejecting remote SMB clients.
//! - **Framing:** Single newline-delimited UTF-8 JSON request/response per
//!   connection, capped at [`MAX_IPC_FRAME_BYTES`] (256 KiB) with a strict
//!   15-second timeout.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agent_session_inbound::axum_router::CreateAgentSessionRequest;
use macrod_core::adopted::AdoptRegistration;
use macrod_core::domain::{AdoptedSessionId, SocketPath, SteeringMode, SteeringTarget};
use macrod_core::mcp::{
    ConnectStatus, ConnectToolOutput, DaemonStatus, DisconnectToolOutput, IpcConnectRequest,
    IpcErrorCode, IpcRequest, IpcResponse, IpcSessionLookup, MAX_IPC_FRAME_BYTES, McpError,
    McpTransport, StatusToolOutput, decode_ipc_request, decode_ipc_response,
    determine_steering_mode, encode_ipc_request, encode_ipc_response, validate_steering_target,
};
use tokio::io::{AsyncBufRead, AsyncBufReadExt as _, AsyncWrite, AsyncWriteExt as _, BufReader};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use crate::adopted::AdoptedSessionManager;
use crate::clients::agent_session::{ApiError, HarnessApi};
use crate::config::MacroApi;

/// Hard upper bound for a single local IPC round-trip (connect, read, handle, write).
pub(crate) const IPC_TIMEOUT: Duration = Duration::from_secs(15);

/// Maximum number of concurrent IPC client handlers served by the daemon.
const MAX_CONCURRENT_IPC_CONNS: usize = 32;

/// Known harness transcript roots under `$HOME` allowed for explicit
/// `transcript_path` attachment. Caller-supplied `cwd` is NEVER included.
pub(crate) const ALLOWED_TRANSCRIPT_HOME_SUBDIRS: &[&str] = &[
    ".claude/projects",
    ".codex/sessions",
    ".local/share/opencode",
    ".gemini/antigravity/brain",
    ".gemini/tmp",
];

/// Cancellation-safe RAII drop guard ensuring an adopted record without a
/// persisted Macro session ID is detached if `handle_connect` fails or is
/// cancelled mid-flight (e.g. by [`IPC_TIMEOUT`]).
struct PendingAdoptCleanupGuard {
    manager: Arc<AdoptedSessionManager>,
    acp_session_id: Option<AdoptedSessionId>,
}

impl PendingAdoptCleanupGuard {
    fn new(manager: Arc<AdoptedSessionManager>, acp_session_id: AdoptedSessionId) -> Self {
        Self {
            manager,
            acp_session_id: Some(acp_session_id),
        }
    }

    fn disarm(&mut self) {
        self.acp_session_id = None;
    }
}

impl Drop for PendingAdoptCleanupGuard {
    fn drop(&mut self) {
        if let Some(id) = self.acp_session_id.take() {
            let _ = self.manager.detach(&id);
        }
    }
}

/// Shared daemon state exposed to local MCP IPC handlers.
pub(crate) struct DaemonIpcState {
    profile_name: String,
    adopted_sessions: Arc<AdoptedSessionManager>,
    harness_api: HarnessApi,
    macro_api: MacroApi,
    /// Serializes `Connect` operations so concurrent double-connects for the
    /// same local session never fire duplicate `POST /agent-sessions` calls.
    connect_lock: Mutex<()>,
    #[cfg(test)]
    extra_transcript_roots: std::sync::Mutex<Vec<PathBuf>>,
}

impl DaemonIpcState {
    pub(crate) fn new(
        profile_name: String,
        adopted_sessions: Arc<AdoptedSessionManager>,
        harness_api: HarnessApi,
        macro_api: MacroApi,
    ) -> Arc<Self> {
        Arc::new(Self {
            profile_name,
            adopted_sessions,
            harness_api,
            macro_api,
            connect_lock: Mutex::new(()),
            #[cfg(test)]
            extra_transcript_roots: std::sync::Mutex::new(Vec::new()),
        })
    }

    #[cfg(test)]
    pub(crate) fn add_test_transcript_root(&self, root: PathBuf) {
        self.extra_transcript_roots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(root);
    }

    pub(crate) async fn handle(&self, request: IpcRequest) -> IpcResponse {
        match request {
            IpcRequest::Ping => IpcResponse::Pong {
                gateway_connected: self.adopted_sessions.is_connected_to_gateway(),
                profile: self.profile_name.clone(),
            },
            IpcRequest::Connect(connect) => self.handle_connect(*connect).await,
            IpcRequest::Status(lookup) => self.handle_status(lookup),
            IpcRequest::Disconnect(lookup) => self.handle_disconnect(lookup),
        }
    }

    fn transcript_roots(&self) -> Vec<PathBuf> {
        #[cfg(test)]
        {
            let mut roots = allowed_transcript_roots();
            let guard = self
                .extra_transcript_roots
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for extra in guard.iter() {
                if let Ok(canon) = std::fs::canonicalize(extra) {
                    roots.push(canon);
                }
            }
            roots
        }
        #[cfg(not(test))]
        {
            allowed_transcript_roots()
        }
    }

    async fn handle_connect(&self, req: IpcConnectRequest) -> IpcResponse {
        // Fast fail when the daemon's gateway WebSocket is offline rather than
        // letting POST /agent-sessions block or fail waiting on `session/load`.
        if !self.adopted_sessions.is_connected_to_gateway() {
            return IpcResponse::Error {
                code: IpcErrorCode::GatewayOffline,
                message: "macrod is running, but its connection to Macro's runtime gateway is currently offline. Check network connectivity and try again.".to_owned(),
                retryable: true,
            };
        }

        // Defense-in-depth: re-verify steering binary path on the daemon side
        // (canonicalized regular executable named strictly `hc` / `herdr`)
        // before persisting into `~/.macrod/adopted/`.
        let steering = match validate_daemon_steering_target(&req.steering) {
            Ok(validated) => validated,
            Err(error) => {
                return IpcResponse::Error {
                    code: IpcErrorCode::InvalidRequest,
                    message: error.to_string(),
                    retryable: false,
                };
            }
        };

        // Defense-in-depth: re-verify caller-provided transcript_path on the
        // daemon side against fixed `$HOME` harness roots ONLY (never `cwd`).
        let roots = self.transcript_roots();
        let transcript_path = match req.transcript_path {
            Some(path) => {
                match super::probe::validate_existing_transcript_path_with_roots(&path, &roots) {
                    Ok(canonical) => Some(canonical),
                    Err(error) => {
                        return IpcResponse::Error {
                            code: IpcErrorCode::InvalidRequest,
                            message: error.to_string(),
                            retryable: false,
                        };
                    }
                }
            }
            None => None,
        };

        let _guard = self.connect_lock.lock().await;

        let registration = AdoptRegistration {
            harness_kind: req.harness,
            native_session_id: req.native_session_id,
            transcript_path: transcript_path.clone(),
            cwd: req.cwd.as_path().to_path_buf(),
            title: req.title.clone(),
            steering,
        };
        let registered = match self.adopted_sessions.register_adopted(registration) {
            Ok(result) => result,
            Err(error) => {
                return IpcResponse::Error {
                    code: IpcErrorCode::Internal,
                    message: format!("could not register local session: {error}"),
                    retryable: false,
                };
            }
        };

        let record = registered.record;
        let has_transcript = record.transcript_path.is_some();
        let mode = determine_steering_mode(&record.steering, has_transcript);

        // Idempotent reconnect: if this live session already has a Macro
        // session ID, return it immediately with `already_connected`.
        if let Some(existing_id) = record.macro_session_id {
            return IpcResponse::Connected(ConnectToolOutput {
                session_id: existing_id,
                url: self.macro_api.session_url(existing_id),
                status: ConnectStatus::AlreadyConnected,
                mode,
                harness: record.harness_kind,
                transport: McpTransport::LocalIpc,
                warnings: req.warnings,
            });
        }

        // Guard any record lacking a Macro session ID so future cancellation
        // (e.g. IPC_TIMEOUT) or API error never leaves an orphan adopted record.
        let mut cleanup_guard = PendingAdoptCleanupGuard::new(
            Arc::clone(&self.adopted_sessions),
            record.acp_session_id,
        );

        let create_request = CreateAgentSessionRequest {
            id: None,
            bot_id: req.bot_id,
            workspace: Some(record.cwd.to_string_lossy().into_owned()),
            prompt: None,
            prompt_action_id: None,
            prompt_attachments: Vec::new(),
            prompt_client_id: None,
            repo_url: req.repo_url,
            repo_branch: None,
            owner: None,
            thread: None,
            instructions: None,
            model: None,
            origin: trigger_context::TriggerOrigin::Unknown,
            acp_session_id: Some(record.acp_session_id.as_wire_string()),
            name: req.title.or_else(|| record.title.clone()),
        };

        let created = match self.harness_api.adopt_session(&create_request).await {
            Ok(response) => response,
            Err(error) => {
                // `cleanup_guard` detaches the orphan record on drop.
                let retryable = match &error {
                    ApiError::Http(_) => true,
                    ApiError::Refused { status, .. } => {
                        status.is_server_error()
                            || *status == reqwest::StatusCode::TOO_MANY_REQUESTS
                    }
                    ApiError::ThreadSessionExists { .. } => false,
                };
                return IpcResponse::Error {
                    code: IpcErrorCode::ApiError,
                    message: format!("could not create Macro session: {error}"),
                    retryable,
                };
            }
        };

        let macro_session_id =
            agent_session_core::model::AgentSessionId::new_from_uuid(created.session.id);
        if let Err(error) = self
            .adopted_sessions
            .set_macro_session_id(&record.acp_session_id, macro_session_id)
        {
            tracing::warn!(
                error = ?error,
                adopted_session_id = %record.acp_session_id,
                "could not persist macro_session_id on adopted record"
            );
        }
        cleanup_guard.disarm();

        // For non-transcript harnesses (`mcp_bridge`), push the initial summary
        // recap so the opened Macro session immediately shows context.
        if mode == SteeringMode::McpBridge
            && let Some(summary) = req.summary.as_deref().map(str::trim)
            && !summary.is_empty()
        {
            let _ = self
                .adopted_sessions
                .push_update(&record.acp_session_id, summary, true);
        }

        IpcResponse::Connected(ConnectToolOutput {
            session_id: macro_session_id,
            url: self.macro_api.session_url(macro_session_id),
            status: ConnectStatus::Connected,
            mode,
            harness: record.harness_kind,
            transport: McpTransport::LocalIpc,
            warnings: req.warnings,
        })
    }

    fn handle_status(&self, lookup: IpcSessionLookup) -> IpcResponse {
        let daemon_status = if self.adopted_sessions.is_connected_to_gateway() {
            DaemonStatus::Running
        } else {
            DaemonStatus::GatewayOffline
        };
        let found = self.find_record(&lookup);
        match found {
            Some(record) if record.macro_session_id.is_some() => {
                let session_id = record.macro_session_id;
                let url = session_id.map(|id| self.macro_api.session_url(id));
                let mode = Some(determine_steering_mode(
                    &record.steering,
                    record.transcript_path.is_some(),
                ));
                IpcResponse::Status(StatusToolOutput {
                    connected: true,
                    session_id,
                    url,
                    mode,
                    daemon_status,
                })
            }
            _ => IpcResponse::Status(StatusToolOutput {
                connected: false,
                session_id: None,
                url: None,
                mode: None,
                daemon_status,
            }),
        }
    }

    fn handle_disconnect(&self, lookup: IpcSessionLookup) -> IpcResponse {
        let Some(record) = self.find_record(&lookup) else {
            return IpcResponse::Disconnected(DisconnectToolOutput {
                disconnected: false,
                session_id: None,
            });
        };
        match self.adopted_sessions.detach(&record.acp_session_id) {
            Ok(disconnected) => IpcResponse::Disconnected(DisconnectToolOutput {
                disconnected,
                session_id: record.macro_session_id,
            }),
            Err(error) => IpcResponse::Error {
                code: IpcErrorCode::Internal,
                message: format!("could not disconnect session: {error}"),
                retryable: false,
            },
        }
    }

    fn find_record(
        &self,
        lookup: &IpcSessionLookup,
    ) -> Option<macrod_core::adopted::AdoptedRecord> {
        lookup
            .native_session_id
            .as_ref()
            .and_then(|id| self.adopted_sessions.find_by_native(lookup.harness, id))
            .or_else(|| {
                lookup
                    .terminal
                    .as_ref()
                    .and_then(|terminal| self.adopted_sessions.find_by_terminal(terminal))
            })
    }
}

/// Daemon-side validation of [`SteeringTarget`]: enforces pure core rules,
/// canonicalizes the binary path on disk, verifies it is an existing regular
/// executable file, and confirms the **canonical** filename still matches
/// `hc` / `herdr` (blocking symlinks named `hc` pointing to `/bin/sh`).
pub(crate) fn validate_daemon_steering_target(
    target: &SteeringTarget,
) -> Result<SteeringTarget, McpError> {
    validate_steering_target(target)?;
    match target {
        SteeringTarget::ObserveOnly => Ok(SteeringTarget::ObserveOnly),
        SteeringTarget::HerdrCore {
            bin,
            terminal_id,
            socket,
        } => {
            let canonical = canonicalize_allowed_executable(bin, &["hc", "hc.exe"])?;
            Ok(SteeringTarget::HerdrCore {
                bin: canonical,
                terminal_id: terminal_id.clone(),
                socket: socket.clone(),
            })
        }
        SteeringTarget::HerdrLegacy {
            bin,
            pane_id,
            agent_name,
        } => {
            let resolved = if bin.is_absolute() {
                bin.clone()
            } else {
                crate::executable::find(&crate::executable::search_paths(), "herdr").ok_or(
                    McpError::InvalidField {
                        field: "steering.bin",
                        reason: "could not locate `herdr` executable on PATH",
                    },
                )?
            };
            let canonical = canonicalize_allowed_executable(&resolved, &["herdr", "herdr.exe"])?;
            Ok(SteeringTarget::HerdrLegacy {
                bin: canonical,
                pane_id: pane_id.clone(),
                agent_name: agent_name.clone(),
            })
        }
    }
}

fn canonicalize_allowed_executable(
    bin: &Path,
    allowed_names: &[&str],
) -> Result<PathBuf, McpError> {
    let canonical = std::fs::canonicalize(bin).map_err(|_| McpError::InvalidField {
        field: "steering.bin",
        reason: "steering binary does not exist or could not be canonicalized",
    })?;
    let meta = std::fs::metadata(&canonical).map_err(|_| McpError::InvalidField {
        field: "steering.bin",
        reason: "steering binary metadata could not be read",
    })?;
    if !meta.is_file() {
        return Err(McpError::InvalidField {
            field: "steering.bin",
            reason: "steering binary must be a regular file",
        });
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err(McpError::InvalidField {
                field: "steering.bin",
                reason: "steering binary is not executable",
            });
        }
    }
    let file_name =
        canonical
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or(McpError::InvalidField {
                field: "steering.bin",
                reason: "canonical steering binary has invalid filename",
            })?;
    if !allowed_names
        .iter()
        .any(|expected| file_name.eq_ignore_ascii_case(expected))
    {
        return Err(McpError::InvalidField {
            field: "steering.bin",
            reason: "canonical steering binary filename does not match expected executable",
        });
    }
    Ok(canonical)
}

/// Running local IPC server owned by [`crate::daemon::Daemon`].
///
/// Dropping this handle cancels the accept loop and removes the bound Unix
/// socket (verifying its `(dev, ino)` so a newer daemon's socket is never
/// unlinked).
pub(crate) struct IpcServer {
    socket: SocketPath,
    cancel: CancellationToken,
    _task: AbortOnDropHandle<()>,
    #[cfg(unix)]
    bound_inode: Option<(u64, u64)>,
    #[cfg(test)]
    state: Arc<DaemonIpcState>,
}

impl IpcServer {
    /// Bind the owner-only local IPC endpoint and begin serving requests.
    pub(crate) fn bind(socket: SocketPath, state: Arc<DaemonIpcState>) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            bind_unix(socket, state)
        }
        #[cfg(windows)]
        {
            bind_windows(socket, state)
        }
    }

    /// The bound socket or named-pipe path.
    pub(crate) fn socket_path(&self) -> &SocketPath {
        &self.socket
    }

    #[cfg(test)]
    pub(crate) fn add_test_transcript_root(&self, root: PathBuf) {
        self.state.add_test_transcript_root(root);
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.cancel.cancel();
        #[cfg(unix)]
        if let Some((expected_dev, expected_ino)) = self.bound_inode {
            use std::os::unix::fs::MetadataExt as _;
            if let Ok(meta) = std::fs::symlink_metadata(self.socket.as_path())
                && meta.dev() == expected_dev
                && meta.ino() == expected_ino
            {
                let _ = std::fs::remove_file(self.socket.as_path());
            }
        }
    }
}

/// Error returned by [`IpcClient::call`].
#[derive(Debug, thiserror::Error)]
pub(crate) enum IpcClientError {
    /// No daemon is currently listening on the IPC socket/pipe.
    #[error("local macrod daemon is not running")]
    NotRunning,
    /// The IPC call exceeded [`IPC_TIMEOUT`].
    #[error(
        "timed out waiting for local macrod daemon after {}s",
        IPC_TIMEOUT.as_secs()
    )]
    Timeout,
    /// Transport I/O error.
    #[error("local IPC I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Protocol encoding/decoding error.
    #[error("local IPC protocol error: {0}")]
    Protocol(#[from] macrod_core::mcp::McpError),
}

/// Client for sending one bounded request to the local `macrod` daemon.
pub(crate) struct IpcClient;

impl IpcClient {
    /// Send `request` to `socket` and await one bounded [`IpcResponse`].
    pub(crate) async fn call(
        socket: &SocketPath,
        request: &IpcRequest,
    ) -> Result<IpcResponse, IpcClientError> {
        let encoded = encode_ipc_request(request)?;
        tokio::time::timeout(IPC_TIMEOUT, call_inner(socket, encoded))
            .await
            .map_err(|_| IpcClientError::Timeout)?
    }
}

async fn call_inner(socket: &SocketPath, encoded: String) -> Result<IpcResponse, IpcClientError> {
    #[cfg(unix)]
    {
        let stream = match tokio::net::UnixStream::connect(socket.as_path()).await {
            Ok(stream) => stream,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Err(IpcClientError::NotRunning);
            }
            Err(error) => return Err(IpcClientError::Io(error)),
        };
        let (read, write) = stream.into_split();
        exchange_frame(read, write, &encoded).await
    }
    #[cfg(windows)]
    {
        call_windows(socket, &encoded).await
    }
}

async fn exchange_frame<R, W>(
    read: R,
    mut write: W,
    encoded_request: &str,
) -> Result<IpcResponse, IpcClientError>
where
    R: tokio::io::AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    write.write_all(encoded_request.as_bytes()).await?;
    write.write_all(b"\n").await?;
    write.flush().await?;

    let mut reader = BufReader::new(read);
    let line = read_bounded_line(&mut reader, MAX_IPC_FRAME_BYTES).await?;
    let Some(line) = line else {
        return Err(IpcClientError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "daemon closed local IPC connection before responding",
        )));
    };
    Ok(decode_ipc_response(&line)?)
}

/// Serve a single accepted IPC connection with strict frame-size and timeout bounds.
async fn serve_connection<R, W>(read: R, mut write: W, state: Arc<DaemonIpcState>)
where
    R: tokio::io::AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let work = async {
        let mut reader = BufReader::new(read);
        let line = match read_bounded_line(&mut reader, MAX_IPC_FRAME_BYTES).await {
            Ok(Some(line)) => line,
            Ok(None) => return,
            Err(error) => {
                let response = IpcResponse::Error {
                    code: IpcErrorCode::InvalidRequest,
                    message: error.to_string(),
                    retryable: false,
                };
                if let Ok(encoded) = encode_ipc_response(&response) {
                    let _ = write.write_all(encoded.as_bytes()).await;
                    let _ = write.write_all(b"\n").await;
                    let _ = write.flush().await;
                }
                return;
            }
        };

        let response = match decode_ipc_request(&line) {
            Ok(request) => state.handle(request).await,
            Err(error) => IpcResponse::Error {
                code: IpcErrorCode::InvalidRequest,
                message: error.to_string(),
                retryable: false,
            },
        };

        let encoded = match encode_ipc_response(&response) {
            Ok(encoded) => encoded,
            Err(error) => encode_ipc_response(&IpcResponse::Error {
                code: IpcErrorCode::Internal,
                message: error.to_string(),
                retryable: false,
            })
            .unwrap_or_default(),
        };
        let _ = write.write_all(encoded.as_bytes()).await;
        let _ = write.write_all(b"\n").await;
        let _ = write.flush().await;
    };

    let _ = tokio::time::timeout(IPC_TIMEOUT, work).await;
}

/// Read at most `max_bytes` up to `\n` without allocating unbounded memory if
/// a malicious peer omits newlines. When a line exceeds `max_bytes`, discards
/// the remainder of that line through `\n` (or EOF) so subsequent frames on
/// persistent streams (like MCP stdio) remain aligned.
pub(crate) async fn read_bounded_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    let mut oversized = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            if oversized {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("frame exceeds maximum size of {max_bytes} bytes"),
                ));
            }
            if buf.is_empty() {
                return Ok(None);
            }
            break;
        }
        if let Some(newline_pos) = available.iter().position(|&byte| byte == b'\n') {
            let take = newline_pos + 1;
            if oversized || buf.len().saturating_add(take) > max_bytes + 1 {
                reader.consume(take);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("frame exceeds maximum size of {max_bytes} bytes"),
                ));
            }
            buf.extend_from_slice(&available[..take]);
            reader.consume(take);
            break;
        }
        let len = available.len();
        if !oversized && buf.len().saturating_add(len) <= max_bytes {
            buf.extend_from_slice(available);
        } else {
            oversized = true;
            buf.clear();
        }
        reader.consume(len);
    }

    String::from_utf8(buf).map(Some).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "frame is not valid UTF-8")
    })
}

#[cfg(unix)]
fn bind_unix(socket: SocketPath, state: Arc<DaemonIpcState>) -> std::io::Result<IpcServer> {
    use std::os::unix::fs::{
        DirBuilderExt as _, FileTypeExt as _, MetadataExt as _, PermissionsExt as _,
    };

    let path = socket.as_path();
    let expected_uid = rustix::process::geteuid().as_raw();

    if let Some(parent) = path.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(parent)?;

        let parent_meta = std::fs::symlink_metadata(parent)?;
        if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "IPC run directory {} must be a real directory, not a symlink",
                    parent.display()
                ),
            ));
        }
        if parent_meta.uid() != expected_uid {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "IPC run directory {} is owned by uid {}, expected {}",
                    parent.display(),
                    parent_meta.uid(),
                    expected_uid
                ),
            ));
        }
        std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    }

    // Stale-socket probe: NEVER clobber a live daemon, another user's socket,
    // or a non-socket file.
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.file_type().is_socket() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!(
                        "refusing to remove non-socket file at IPC path {}",
                        path.display()
                    ),
                ));
            }
            if meta.uid() != expected_uid {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "refusing to remove IPC socket {} owned by uid {}, expected {}",
                        path.display(),
                        meta.uid(),
                        expected_uid
                    ),
                ));
            }
            match std::os::unix::net::UnixStream::connect(path) {
                Ok(_) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::AddrInUse,
                        format!(
                            "another macrod daemon is already listening on {}",
                            path.display()
                        ),
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                    std::fs::remove_file(path)?;
                }
                Err(error) => return Err(error),
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let listener = tokio::net::UnixListener::bind(path)?;
    // Clean up newly bound socket if hardening or stat fails before returning.
    if let Err(error) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)) {
        drop(listener);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    let bound_meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(error) => {
            drop(listener);
            let _ = std::fs::remove_file(path);
            return Err(error);
        }
    };
    let bound_inode = Some((bound_meta.dev(), bound_meta.ino()));

    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let semaphore = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_IPC_CONNS));
    #[cfg(test)]
    let state_for_server = Arc::clone(&state);

    let task = tokio::spawn(async move {
        loop {
            let accepted = tokio::select! {
                () = task_cancel.cancelled() => return,
                accepted = listener.accept() => accepted,
            };
            let (stream, _) = match accepted {
                Ok(pair) => pair,
                Err(error) => {
                    tracing::warn!(error = ?error, "local MCP IPC accept failed");
                    continue;
                }
            };

            // Verify peer UID matches our effective UID BEFORE reading any bytes.
            match stream.peer_cred() {
                Ok(cred) if cred.uid() == expected_uid => {}
                Ok(cred) => {
                    tracing::warn!(
                        peer_uid = cred.uid(),
                        expected_uid,
                        "rejected local MCP IPC connection from another UID"
                    );
                    continue;
                }
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        "rejected local MCP IPC connection without verifiable peer credentials"
                    );
                    continue;
                }
            }

            let Ok(permit) = Arc::clone(&semaphore).try_acquire_owned() else {
                tracing::warn!("rejected local MCP IPC connection: concurrency limit reached");
                continue;
            };
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                let _permit = permit;
                let (read, write) = stream.into_split();
                serve_connection(read, write, state).await;
            });
        }
    });

    tracing::info!(socket = %socket, "local MCP IPC server listening");
    Ok(IpcServer {
        socket,
        cancel,
        _task: AbortOnDropHandle::new(task),
        bound_inode,
        #[cfg(test)]
        state: state_for_server,
    })
}

/// Pure hash helper scoping Windows Named Pipes by `(user_sid, normalized_macrod_dir)`
/// so different users and different `--config` roots / test tempdirs never collide.
///
/// Strips Windows verbatim prefixes (`\\?\` and `\\?\UNC\`) and normalizes path
/// separators before lowercasing so paths hash identically both before and after
/// `~/.macrod` exists on disk (since `std::fs::canonicalize` adds `\\?\` on Windows).
#[cfg(any(windows, test))]
pub(crate) fn windows_pipe_name_for(
    sid: Option<&str>,
    macrod_dir: &Path,
    socket_segment: &str,
) -> Result<SocketPath, macrod_core::domain::DomainError> {
    use sha2::{Digest as _, Sha256};

    let canonical = std::fs::canonicalize(macrod_dir).unwrap_or_else(|_| macrod_dir.to_path_buf());
    let raw = canonical.to_string_lossy();
    let stripped = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(plain) = raw.strip_prefix(r"\\?\") {
        plain.to_owned()
    } else {
        raw.into_owned()
    };
    let normalized_dir = stripped
        .replace('/', r"\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();

    let mut hasher = Sha256::new();
    if let Some(sid) = sid {
        hasher.update(sid.as_bytes());
    }
    hasher.update(b"\0");
    hasher.update(normalized_dir.as_bytes());
    let digest = hex::encode(hasher.finalize());
    let short_hash = &digest[..16];
    let name = format!(r"\\.\pipe\macrod-mcp-{short_hash}-{socket_segment}");
    SocketPath::try_new_windows_pipe(&name)
}

#[cfg(windows)]
pub(crate) fn windows_pipe_endpoint(
    macrod_dir: &Path,
    socket_segment: &str,
) -> Result<SocketPath, macrod_core::domain::DomainError> {
    let sid = windows_current_user_sid_string().ok();
    windows_pipe_name_for(sid.as_deref(), macrod_dir, socket_segment)
}

#[cfg(windows)]
struct HandleGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle was returned by OpenProcessToken and is owned exclusively here.
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
struct OwnedSecurityDescriptor(windows_sys::Win32::Security::PSECURITY_DESCRIPTOR);

#[cfg(windows)]
impl Drop for OwnedSecurityDescriptor {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: descriptor was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe {
                windows_sys::Win32::Foundation::LocalFree(self.0);
            }
        }
    }
}

#[cfg(windows)]
struct OwnedLocalWideString(*mut u16);

#[cfg(windows)]
impl Drop for OwnedLocalWideString {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: string was allocated by ConvertSidToStringSidW and freed via LocalFree.
            unsafe {
                windows_sys::Win32::Foundation::LocalFree(self.0.cast());
            }
        }
    }
}

#[cfg(windows)]
fn windows_current_user_sid_string() -> std::io::Result<String> {
    use std::ptr;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo-handle; OpenProcessToken writes a valid handle on success.
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let _token_guard = HandleGuard(token);

    let mut needed: u32 = 0;
    // SAFETY: probing required buffer size with null pointer is documented Win32 usage.
    unsafe {
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
    }
    let min_size = std::mem::size_of::<TOKEN_USER>();
    if (needed as usize) < min_size {
        return Err(std::io::Error::last_os_error());
    }

    // Allocate pointer-aligned storage (`usize`) satisfying `align_of::<TOKEN_USER>()`.
    let word_count = (needed as usize).div_ceil(std::mem::size_of::<usize>());
    let mut buffer = vec![0usize; word_count];
    let byte_len = u32::try_from(buffer.len() * std::mem::size_of::<usize>()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "TOKEN_USER buffer size overflow",
        )
    })?;
    let mut returned: u32 = 0;
    // SAFETY: `buffer` is pointer-aligned and at least `needed >= size_of::<TOKEN_USER>()` bytes.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            byte_len,
            &mut returned,
        )
    };
    if ok == 0 || (returned as usize) < min_size {
        return Err(std::io::Error::last_os_error());
    }

    // SAFETY: `buffer` is aligned to `usize` (>= `align_of::<TOKEN_USER>()`) and
    // `returned >= size_of::<TOKEN_USER>()`.
    let token_user = unsafe { std::ptr::read_unaligned(buffer.as_ptr().cast::<TOKEN_USER>()) };
    let sid = token_user.User.Sid;
    let mut wide_ptr: *mut u16 = ptr::null_mut();
    // SAFETY: ConvertSidToStringSidW allocates a NUL-terminated UTF-16 string freed via OwnedLocalWideString.
    let converted = unsafe { ConvertSidToStringSidW(sid, &mut wide_ptr) };
    if converted == 0 || wide_ptr.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let wide_guard = OwnedLocalWideString(wide_ptr);
    let mut len = 0usize;
    // SAFETY: `wide_guard.0` is NUL-terminated by Win32 and stays valid until `wide_guard` drops.
    let text = unsafe {
        while *wide_guard.0.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(wide_guard.0, len);
        String::from_utf16_lossy(slice)
    };
    Ok(text)
}

#[cfg(windows)]
fn create_windows_pipe_instance(
    pipe_name: &Path,
    sddl_wide: &[u16],
    first_instance: bool,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use std::ptr;
    use tokio::net::windows::named_pipe::ServerOptions;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: sddl_wide is NUL-terminated UTF-16; sd is freed via OwnedSecurityDescriptor.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_wide.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        )
    };
    if ok == 0 || sd.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let _sd_guard = OwnedSecurityDescriptor(sd);

    let mut sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    };

    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first_instance)
        .reject_remote_clients(true);
    // SAFETY: `sa` and `sd` remain valid for the duration of the synchronous CreateNamedPipeW call.
    unsafe {
        options.create_with_security_attributes_raw(
            pipe_name,
            (&mut sa as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

#[cfg(windows)]
fn bind_windows(socket: SocketPath, state: Arc<DaemonIpcState>) -> std::io::Result<IpcServer> {
    let sid = windows_current_user_sid_string()?;
    // Protected DACL granting GENERIC_ALL exclusively to the current user's SID.
    let sddl = format!("D:P(A;;GA;;;{sid})");
    let sddl_wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();

    let pipe_path = socket.as_path().to_path_buf();
    let initial = create_windows_pipe_instance(&pipe_path, &sddl_wide, true)?;

    let cancel = CancellationToken::new();
    let task_cancel = cancel.clone();
    let semaphore = Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_IPC_CONNS));
    #[cfg(test)]
    let state_for_server = Arc::clone(&state);

    let task = tokio::spawn(async move {
        let mut current = initial;
        let mut backoff = Duration::from_millis(50);
        loop {
            let connected = tokio::select! {
                () = task_cancel.cancelled() => return,
                result = current.connect() => result,
            };
            if let Err(error) = connected {
                tracing::warn!(error = ?error, "local MCP named pipe accept failed; recreating pipe instance");
                tokio::select! {
                    () = task_cancel.cancelled() => return,
                    () = tokio::time::sleep(backoff) => {}
                }
                backoff = (backoff * 2).min(Duration::from_secs(1));
                match create_windows_pipe_instance(&pipe_path, &sddl_wide, false) {
                    Ok(replacement) => {
                        current = replacement;
                        continue;
                    }
                    Err(create_err) => {
                        tracing::warn!(error = ?create_err, "could not recreate named pipe instance");
                        continue;
                    }
                }
            }
            backoff = Duration::from_millis(50);
            let next = loop {
                match create_windows_pipe_instance(&pipe_path, &sddl_wide, false) {
                    Ok(server) => break server,
                    Err(error) => {
                        tracing::warn!(error = ?error, "could not create replacement named pipe instance; retrying");
                        tokio::select! {
                            () = task_cancel.cancelled() => return,
                            () = tokio::time::sleep(backoff) => {}
                        }
                        backoff = (backoff * 2).min(Duration::from_secs(1));
                    }
                }
            };
            backoff = Duration::from_millis(50);
            let connected_pipe = std::mem::replace(&mut current, next);
            let Ok(permit) = Arc::clone(&semaphore).try_acquire_owned() else {
                tracing::warn!("rejected local MCP IPC connection: concurrency limit reached");
                continue;
            };
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                let _permit = permit;
                let (read, write) = tokio::io::split(connected_pipe);
                serve_connection(read, write, state).await;
            });
        }
    });

    tracing::info!(pipe = %socket, "local MCP named pipe server listening");
    Ok(IpcServer {
        socket,
        cancel,
        _task: AbortOnDropHandle::new(task),
        #[cfg(test)]
        state: state_for_server,
    })
}

#[cfg(windows)]
async fn call_windows(socket: &SocketPath, encoded: &str) -> Result<IpcResponse, IpcClientError> {
    use tokio::net::windows::named_pipe::ClientOptions;

    const ERROR_PIPE_BUSY: i32 = 231;

    let client = loop {
        match ClientOptions::new().open(socket.as_path()) {
            Ok(client) => break client,
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Err(IpcClientError::NotRunning);
            }
            Err(error) => return Err(IpcClientError::Io(error)),
        }
    };
    let (read, write) = tokio::io::split(client);
    exchange_frame(read, write, encoded).await
}

/// Allowed root directories under `$HOME` for validating caller-supplied
/// transcript paths. Caller-supplied `cwd` is deliberately excluded so a
/// caller cannot bypass containment with `cwd: "/"`.
pub(crate) fn allowed_transcript_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = user_home_dir() {
        for rel in ALLOWED_TRANSCRIPT_HOME_SUBDIRS {
            if let Ok(canon) = std::fs::canonicalize(home.join(rel)) {
                roots.push(canon);
            }
        }
    }
    roots
}

pub(crate) fn user_home_dir() -> Option<PathBuf> {
    crate::config::macrod_directory().and_then(|dir| dir.parent().map(Path::to_path_buf))
}
