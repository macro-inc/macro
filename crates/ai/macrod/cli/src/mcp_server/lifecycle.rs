//! Daemon lifecycle handling for `macrod mcp` tool calls:
//! - Multi-profile discovery & disambiguation
//! - Stable per-process session identity fallback for standalone IDE harnesses
//! - Detached `macrod service --ignore-stdin-eof` auto-start (5 s readiness wait)
//! - Unpaired machine device-code pairing link + background credential claimer
//! - Formatting human-readable + structured MCP tool results

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use macrod_core::domain::{NativeSessionId, SocketPath};
use macrod_core::mcp::{
    ConnectStatus, ConnectToolInput, ConnectToolOutput, DaemonStatus, DisconnectToolInput,
    DisconnectToolOutput, IpcConnectRequest, IpcRequest, IpcResponse, IpcSessionLookup,
    McpToolCall, StatusToolInput, StatusToolOutput, ToolCallKind, tool_result_response,
};
use serde_json::{Value, json};
use tokio_util::task::AbortOnDropHandle;

use super::ipc::{IpcClient, IpcClientError};
use super::probe::{ProbeOverrides, ProbeResult, probe_caller, probe_lookup};
use super::{
    DEFAULT_PROFILE_NAME, auto_start_log_path, ipc_endpoint_for_socket_segment,
    socket_segment_for_named_profile,
};
use crate::clients::pairing::{ClaimStatus, PairingClient, machine_name};
use crate::config::{Config, HarnessCredentials, MacroApi};
use crate::profiles::{self, ConfigSelection, MacrodHome, Pairing, ProfileName, Serving};
use crate::tui::config_form::ConfigForm;
#[cfg(any(windows, test))]
use crate::update::versions::{CORE_EXECUTABLE, VERSIONS_DIRECTORY};

/// How long `macrod mcp` waits for an auto-started daemon's IPC socket and
/// gateway connection to become ready before returning.
const AUTO_START_WAIT: Duration = Duration::from_secs(5);

/// Poll interval while waiting for an auto-started daemon to bind IPC.
const AUTO_START_POLL: Duration = Duration::from_millis(100);

/// Timeout when minting a pairing code for an unpaired machine.
const PAIRING_START_TIMEOUT: Duration = Duration::from_secs(10);

/// Hard ceiling on how long a background pairing claimer will poll.
const MAX_PAIRING_CLAIM_DURATION: Duration = Duration::from_secs(15 * 60);

mod environment {
    macro_env_var::maybe_env_var! {
        pub struct MacrodNoAutoStart;
    }
}

/// Process-lifetime state shared across MCP tool calls within one `macrod mcp`
/// stdio server invocation.
pub(crate) struct McpSessionState {
    /// Stable fallback session ID for harnesses that lack both a native
    /// session ID and a Herdr terminal address (Cursor, Windsurf, OpenCode,
    /// Gemini CLI, Generic), guaranteeing idempotent connect/status/disconnect.
    fallback_session_id: NativeSessionId,
    /// Active background pairing claimers keyed by config path. Dropping
    /// `McpSessionState` cancels all pending pollers cleanly.
    pending_pairings: Mutex<HashMap<PathBuf, AbortOnDropHandle<()>>>,
}

impl McpSessionState {
    pub(crate) fn new() -> Self {
        let fallback_session_id =
            NativeSessionId::try_new(format!("mcp-{}", uuid::Uuid::new_v4().simple()))
                .expect("UUID-based fallback session ID is always valid");
        Self {
            fallback_session_id,
            pending_pairings: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn fallback_session_id(&self) -> &NativeSessionId {
        &self.fallback_session_id
    }

    fn track_pairing_poller(&self, config_path: PathBuf, handle: AbortOnDropHandle<()>) {
        let mut guard = self
            .pending_pairings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(config_path, handle);
    }
}

/// Target daemon profile chosen for a tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetProfile {
    pub name: String,
    pub profile: Option<ProfileName>,
    pub config_path: PathBuf,
    pub socket: SocketPath,
}

/// Outcome of resolving which `macrod` profile an MCP tool call targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProfileResolution {
    Selected(TargetProfile),
    Ambiguous { profiles: Vec<String> },
    Invalid(String),
}

/// Execute one validated MCP `tools/call` against this user's `~/.macrod`.
pub(crate) async fn execute_tool_call(
    call: McpToolCall,
    cli_profile: Option<&str>,
    session_state: &McpSessionState,
) -> Value {
    let home = match MacrodHome::locate() {
        Ok(home) => home,
        Err(error) => {
            return tool_result_response(
                call.id,
                &format!("Could not locate ~/.macrod directory: {error}"),
                None,
                true,
            );
        }
    };
    execute_tool_call_in_home(&home, call, cli_profile, None, session_state).await
}

/// Execute a validated MCP `tools/call` rooted at `home` (injectable for tests).
pub(crate) async fn execute_tool_call_in_home(
    home: &MacrodHome,
    call: McpToolCall,
    cli_profile: Option<&str>,
    precomputed_probe: Option<ProbeResult>,
    session_state: &McpSessionState,
) -> Value {
    let id = call.id;
    match call.call {
        ToolCallKind::Connect(input) => {
            handle_connect(
                home,
                id,
                input,
                cli_profile,
                precomputed_probe,
                session_state,
            )
            .await
        }
        ToolCallKind::Status(input) => {
            handle_status(
                home,
                id,
                input,
                cli_profile,
                precomputed_probe,
                session_state,
            )
            .await
        }
        ToolCallKind::Disconnect(input) => {
            handle_disconnect(
                home,
                id,
                input,
                cli_profile,
                precomputed_probe,
                session_state,
            )
            .await
        }
    }
}

/// Resolve which profile a tool call should talk to:
/// 1. Explicit tool `profile` arg or CLI `--profile` arg
/// 2. Default profile if currently running
/// 3. Sole running profile
/// 4. Ambiguous error listing running profiles if >1 are running
/// 5. Default profile if paired, else sole paired profile, else default (unpaired)
pub(crate) fn resolve_target_profile(
    home: &MacrodHome,
    tool_profile: Option<&str>,
    cli_profile: Option<&str>,
) -> ProfileResolution {
    if let Some(requested) = tool_profile.or(cli_profile) {
        return build_explicit_profile(home, requested);
    }

    let listed = match profiles::list(home) {
        Ok(listed) => listed,
        Err(error) => {
            return ProfileResolution::Invalid(format!(
                "could not inspect macrod profiles: {error}"
            ));
        }
    };

    let running: Vec<&profiles::ListedConfig> = listed
        .iter()
        .filter(|item| item.serving == Serving::Running)
        .collect();
    if let Some(default_running) = running.iter().find(|item| item.profile.is_none()) {
        return target_from_listed(home, default_running);
    }
    if running.len() == 1 {
        return target_from_listed(home, running[0]);
    }
    if running.len() > 1 {
        let names = running.into_iter().map(profile_label).collect();
        return ProfileResolution::Ambiguous { profiles: names };
    }

    let paired: Vec<&profiles::ListedConfig> = listed
        .iter()
        .filter(|item| matches!(item.pairing, Pairing::Paired(_)))
        .collect();
    if let Some(default_paired) = paired.iter().find(|item| item.profile.is_none()) {
        return target_from_listed(home, default_paired);
    }
    if paired.len() == 1 {
        return target_from_listed(home, paired[0]);
    }
    if paired.len() > 1 {
        let names = paired.into_iter().map(profile_label).collect();
        return ProfileResolution::Ambiguous { profiles: names };
    }

    build_default_target(home)
}

fn build_default_target(home: &MacrodHome) -> ProfileResolution {
    match ipc_endpoint_for_socket_segment(home.directory(), DEFAULT_PROFILE_NAME) {
        Ok(socket) => ProfileResolution::Selected(TargetProfile {
            name: DEFAULT_PROFILE_NAME.to_owned(),
            profile: None,
            config_path: home.default_config(),
            socket,
        }),
        Err(error) => ProfileResolution::Invalid(error.to_string()),
    }
}

fn build_explicit_profile(home: &MacrodHome, requested: &str) -> ProfileResolution {
    // Prefer a named profile `~/.macrod/profiles/default.toml` only when it
    // actually exists on disk; otherwise `"default"` selects `~/.macrod/macrod.toml`.
    if requested == DEFAULT_PROFILE_NAME {
        if let Ok(named) = requested.parse::<ProfileName>() {
            let named_path = home.profile_config(&named);
            if named_path.exists() && !home.default_config().exists() {
                let segment = socket_segment_for_named_profile(named.as_str());
                return match ipc_endpoint_for_socket_segment(home.directory(), &segment) {
                    Ok(socket) => ProfileResolution::Selected(TargetProfile {
                        name: named.as_str().to_owned(),
                        profile: Some(named),
                        config_path: named_path,
                        socket,
                    }),
                    Err(error) => ProfileResolution::Invalid(error.to_string()),
                };
            }
        }
        return build_default_target(home);
    }
    let parsed: ProfileName = match requested.parse() {
        Ok(name) => name,
        Err(error) => return ProfileResolution::Invalid(error.to_string()),
    };
    let config_path = home.profile_config(&parsed);
    let segment = socket_segment_for_named_profile(parsed.as_str());
    match ipc_endpoint_for_socket_segment(home.directory(), &segment) {
        Ok(socket) => ProfileResolution::Selected(TargetProfile {
            name: parsed.as_str().to_owned(),
            profile: Some(parsed),
            config_path,
            socket,
        }),
        Err(error) => ProfileResolution::Invalid(error.to_string()),
    }
}

fn target_from_listed(home: &MacrodHome, listed: &profiles::ListedConfig) -> ProfileResolution {
    let name = profile_label(listed);
    let segment = match &listed.profile {
        Some(named) => socket_segment_for_named_profile(named.as_str()),
        None => DEFAULT_PROFILE_NAME.to_owned(),
    };
    match ipc_endpoint_for_socket_segment(home.directory(), &segment) {
        Ok(socket) => ProfileResolution::Selected(TargetProfile {
            name,
            profile: listed.profile.clone(),
            config_path: listed.path.clone(),
            socket,
        }),
        Err(error) => ProfileResolution::Invalid(error.to_string()),
    }
}

fn profile_label(listed: &profiles::ListedConfig) -> String {
    listed.profile.as_ref().map_or_else(
        || DEFAULT_PROFILE_NAME.to_owned(),
        |p| p.as_str().to_owned(),
    )
}

async fn handle_connect(
    home: &MacrodHome,
    id: Value,
    input: ConnectToolInput,
    cli_profile: Option<&str>,
    precomputed_probe: Option<ProbeResult>,
    session_state: &McpSessionState,
) -> Value {
    let target = match resolve_target_profile(home, input.profile.as_deref(), cli_profile) {
        ProfileResolution::Selected(target) => target,
        ProfileResolution::Ambiguous { profiles } => {
            return tool_result_response(
                id,
                &format!(
                    "Multiple macrod profiles are available ({}). Re-run with `profile` set to one of them.",
                    profiles.join(", ")
                ),
                Some(json!({ "available_profiles": profiles })),
                true,
            );
        }
        ProfileResolution::Invalid(reason) => {
            return tool_result_response(id, &reason, None, true);
        }
    };

    let mut probe = match precomputed_probe {
        Some(probe) => probe,
        None => match probe_caller(
            ProbeOverrides {
                cwd: input.cwd.as_deref(),
                session_id: input.session_id.as_ref(),
                transcript_path: input.transcript_path.as_deref(),
            },
            session_state.fallback_session_id(),
        )
        .await
        {
            Ok(probe) => probe,
            Err(error) => {
                return tool_result_response(
                    id,
                    &format!("Could not inspect local session: {error}"),
                    None,
                    true,
                );
            }
        },
    };
    if probe.native_session_id.is_none() && probe.steering.terminal_address().is_none() {
        probe.native_session_id = Some(session_state.fallback_session_id().clone());
    }

    let ipc_request = IpcRequest::Connect(Box::new(IpcConnectRequest {
        harness: probe.harness,
        native_session_id: probe.native_session_id,
        transcript_path: probe.transcript_path,
        cwd: probe.cwd,
        repo_url: probe.repo_url,
        title: input.title,
        summary: input.summary,
        bot_id: input.bot_id,
        steering: probe.steering,
        warnings: probe.warnings,
    }));

    match IpcClient::call(&target.socket, &ipc_request).await {
        Ok(response) => format_connect_response(id, response),
        Err(IpcClientError::NotRunning) => {
            handle_connect_when_daemon_stopped(home, id, &target, &ipc_request, session_state).await
        }
        Err(error) => tool_result_response(
            id,
            &format!("Failed to communicate with local macrod daemon: {error}"),
            None,
            true,
        ),
    }
}

async fn handle_connect_when_daemon_stopped(
    home: &MacrodHome,
    id: Value,
    target: &TargetProfile,
    ipc_request: &IpcRequest,
    session_state: &McpSessionState,
) -> Value {
    match load_paired_config(&target.config_path) {
        PairedConfigState::Paired(config) => {
            if !auto_start_enabled(&config) {
                let start_cmd = match &target.profile {
                    Some(profile) => format!("macrod --profile {profile}"),
                    None => "macrod".to_owned(),
                };
                return tool_result_response(
                    id,
                    &format!(
                        "macrod is paired but not running (auto-start is disabled). Start it with `{start_cmd}` (or `macrod service --ignore-stdin-eof`) and run `/macro-rc` again."
                    ),
                    Some(json!({ "daemon_status": DaemonStatus::Stopped })),
                    true,
                );
            }

            if let Err(reason) = auto_start_and_wait(home, target).await {
                let log_path =
                    auto_start_log_path(home.directory(), &target.name, target.profile.is_some());
                return tool_result_response(
                    id,
                    &format!(
                        "Attempted to auto-start macrod in the background, but it did not become ready: {reason}. Check {} or start `macrod` manually and try `/macro-rc` again.",
                        log_path.display()
                    ),
                    Some(json!({ "daemon_status": DaemonStatus::Stopped })),
                    true,
                );
            }

            match IpcClient::call(&target.socket, ipc_request).await {
                Ok(response) => format_connect_response(id, response),
                Err(error) => tool_result_response(
                    id,
                    &format!(
                        "macrod auto-started, but the connect request failed: {error}. Try `/macro-rc` again."
                    ),
                    Some(json!({ "daemon_status": DaemonStatus::AutoStarted })),
                    true,
                ),
            }
        }
        PairedConfigState::Unpaired(macro_api) => {
            mint_pairing_response(home, id, target, &macro_api, session_state).await
        }
        PairedConfigState::Invalid(reason) => tool_result_response(
            id,
            &format!(
                "macrod config at {} is invalid ({reason}). Run `macrod` to repair it and try `/macro-rc` again.",
                target.config_path.display()
            ),
            None,
            true,
        ),
    }
}

async fn handle_status(
    home: &MacrodHome,
    id: Value,
    input: StatusToolInput,
    cli_profile: Option<&str>,
    precomputed_probe: Option<ProbeResult>,
    session_state: &McpSessionState,
) -> Value {
    let target = match resolve_target_profile(home, input.profile.as_deref(), cli_profile) {
        ProfileResolution::Selected(target) => target,
        ProfileResolution::Ambiguous { profiles } => {
            return tool_result_response(
                id,
                &format!(
                    "Multiple macrod profiles are available ({}). Pass `profile` to check a specific one.",
                    profiles.join(", ")
                ),
                Some(json!({ "available_profiles": profiles })),
                true,
            );
        }
        ProfileResolution::Invalid(reason) => return tool_result_response(id, &reason, None, true),
    };

    let lookup = build_session_lookup(precomputed_probe, session_state);

    match IpcClient::call(&target.socket, &IpcRequest::Status(lookup)).await {
        Ok(IpcResponse::Status(status)) => format_status_output(id, status),
        Ok(IpcResponse::Error { message, .. }) => tool_result_response(id, &message, None, true),
        Ok(_) => tool_result_response(
            id,
            "Unexpected response from local macrod daemon.",
            None,
            true,
        ),
        Err(IpcClientError::NotRunning) => {
            let daemon_status = match load_paired_config(&target.config_path) {
                PairedConfigState::Paired(_) => DaemonStatus::Stopped,
                PairedConfigState::Unpaired(_) | PairedConfigState::Invalid(_) => {
                    DaemonStatus::Unpaired
                }
            };
            format_status_output(
                id,
                StatusToolOutput {
                    connected: false,
                    session_id: None,
                    url: None,
                    mode: None,
                    daemon_status,
                },
            )
        }
        Err(error) => tool_result_response(
            id,
            &format!("Could not check local macrod status: {error}"),
            None,
            true,
        ),
    }
}

async fn handle_disconnect(
    home: &MacrodHome,
    id: Value,
    input: DisconnectToolInput,
    cli_profile: Option<&str>,
    precomputed_probe: Option<ProbeResult>,
    session_state: &McpSessionState,
) -> Value {
    let target = match resolve_target_profile(home, input.profile.as_deref(), cli_profile) {
        ProfileResolution::Selected(target) => target,
        ProfileResolution::Ambiguous { profiles } => {
            return tool_result_response(
                id,
                &format!(
                    "Multiple macrod profiles are available ({}). Pass `profile` to disconnect from a specific one.",
                    profiles.join(", ")
                ),
                Some(json!({ "available_profiles": profiles })),
                true,
            );
        }
        ProfileResolution::Invalid(reason) => return tool_result_response(id, &reason, None, true),
    };

    let lookup = build_session_lookup(precomputed_probe, session_state);

    match IpcClient::call(&target.socket, &IpcRequest::Disconnect(lookup)).await {
        Ok(IpcResponse::Disconnected(output)) => format_disconnect_output(id, output),
        Ok(IpcResponse::Error { message, .. }) => tool_result_response(id, &message, None, true),
        Ok(_) => tool_result_response(
            id,
            "Unexpected response from local macrod daemon.",
            None,
            true,
        ),
        Err(IpcClientError::NotRunning) => format_disconnect_output(
            id,
            DisconnectToolOutput {
                disconnected: false,
                session_id: None,
            },
        ),
        Err(error) => tool_result_response(
            id,
            &format!("Could not disconnect from local macrod daemon: {error}"),
            None,
            true,
        ),
    }
}

fn build_session_lookup(
    precomputed_probe: Option<ProbeResult>,
    session_state: &McpSessionState,
) -> IpcSessionLookup {
    match precomputed_probe {
        Some(probe) => {
            let terminal = probe.steering.terminal_address().cloned();
            let native_session_id = if probe.native_session_id.is_none() && terminal.is_none() {
                Some(session_state.fallback_session_id().clone())
            } else {
                probe.native_session_id
            };
            IpcSessionLookup {
                harness: probe.harness,
                native_session_id,
                terminal,
            }
        }
        None => {
            let (harness, native_session_id, terminal) =
                probe_lookup(session_state.fallback_session_id());
            IpcSessionLookup {
                harness,
                native_session_id,
                terminal,
            }
        }
    }
}

fn format_connect_response(id: Value, response: IpcResponse) -> Value {
    match response {
        IpcResponse::Connected(output) => {
            let text = render_connect_text(&output);
            let structured = serde_json::to_value(&output).ok();
            tool_result_response(id, &text, structured, false)
        }
        IpcResponse::Error {
            code,
            message,
            retryable,
        } => tool_result_response(
            id,
            &message,
            Some(json!({
                "error_code": code,
                "retryable": retryable,
                "daemon_status": match code {
                    macrod_core::mcp::IpcErrorCode::GatewayOffline => DaemonStatus::GatewayOffline,
                    _ => DaemonStatus::Running,
                }
            })),
            true,
        ),
        _ => tool_result_response(
            id,
            "Unexpected response from local macrod daemon.",
            None,
            true,
        ),
    }
}

fn render_connect_text(output: &ConnectToolOutput) -> String {
    let verb = match output.status {
        ConnectStatus::Connected => "Connected to Macro",
        ConnectStatus::AlreadyConnected => "Already connected to Macro",
    };
    let mode_note = match output.mode {
        macrod_core::domain::SteeringMode::Bidirectional => "live bidirectional steering",
        macrod_core::domain::SteeringMode::ObserveOnly => "live transcript observe-only",
        macrod_core::domain::SteeringMode::McpBridge => "MCP bridge (no native transcript)",
    };
    let mut text = format!("{verb} ({mode_note}): {}", output.url);
    for warning in &output.warnings {
        text.push_str("\nNote: ");
        text.push_str(warning);
    }
    text
}

fn format_status_output(id: Value, status: StatusToolOutput) -> Value {
    let text = if status.connected {
        let url = status.url.as_deref().unwrap_or("");
        let mode = status.mode.map_or("unknown", |m| m.as_str());
        format!("Connected to Macro ({mode}): {url}")
    } else {
        match status.daemon_status {
            DaemonStatus::Running => {
                "Not connected to Macro (local macrod daemon is running). Run `/macro-rc` or call `macro_remote_connect` to link this session.".to_owned()
            }
            DaemonStatus::GatewayOffline => {
                "Not connected to Macro (local macrod daemon is running, but gateway is offline)."
                    .to_owned()
            }
            DaemonStatus::Stopped => {
                "Not connected to Macro (macrod is paired but not currently running).".to_owned()
            }
            DaemonStatus::Unpaired => {
                "Not connected to Macro (macrod is not paired on this machine yet).".to_owned()
            }
            DaemonStatus::AutoStarted => "macrod auto-started; not yet connected.".to_owned(),
        }
    };
    let structured = serde_json::to_value(&status).ok();
    tool_result_response(id, &text, structured, false)
}

fn format_disconnect_output(id: Value, output: DisconnectToolOutput) -> Value {
    let text = if output.disconnected {
        "Disconnected this session from Macro remote control. Existing history remains in Macro."
            .to_owned()
    } else {
        "This session was not connected to Macro remote control.".to_owned()
    };
    let structured = serde_json::to_value(&output).ok();
    tool_result_response(id, &text, structured, false)
}

enum PairedConfigState {
    Paired(Box<Config>),
    Unpaired(MacroApi),
    Invalid(String),
}

fn load_paired_config(config_path: &Path) -> PairedConfigState {
    if !config_path.exists() {
        return PairedConfigState::Unpaired(MacroApi::default());
    }
    match Config::load(config_path) {
        Ok(config) => {
            if config
                .credentials
                .as_ref()
                .is_some_and(HarnessCredentials::is_valid)
            {
                PairedConfigState::Paired(Box::new(config))
            } else {
                PairedConfigState::Unpaired(config.macro_api)
            }
        }
        Err(error) => PairedConfigState::Invalid(error.to_string()),
    }
}

fn auto_start_enabled(config: &Config) -> bool {
    if !config.mcp.auto_start {
        return false;
    }
    let env_disabled = environment::MacrodNoAutoStart::new()
        .and_then(|var| var.value().map(str::to_owned))
        .is_some_and(|val| matches!(val.trim(), "1" | "true" | "TRUE" | "yes" | "YES"));
    !env_disabled
}

async fn mint_pairing_response(
    home: &MacrodHome,
    id: Value,
    target: &TargetProfile,
    macro_api: &MacroApi,
    session_state: &McpSessionState,
) -> Value {
    let selection = ConfigSelection {
        path: target.config_path.clone(),
        profile: target.profile.clone(),
    };
    let pairing_name = selection.pairing_name(&machine_name());
    let client = PairingClient::for_macro_api(macro_api);
    let started = tokio::time::timeout(PAIRING_START_TIMEOUT, client.start(pairing_name)).await;
    match started {
        Ok(Ok(created)) => {
            let approval_url = macro_api.pairing_approval_url(&created.code);
            let code = created.code.clone();
            let expires_at = created.expires_at;

            // Keep `pairing_id` and `device_secret` alive in a bounded
            // background poller inside `macrod mcp` so approving the link
            // claims and persists credentials automatically (never logging or
            // returning `device_secret`).
            let poll_home = home.clone();
            let poll_target = target.clone();
            let poll_api = macro_api.clone();
            let handle = AbortOnDropHandle::new(tokio::spawn(async move {
                let _ = claim_pairing_until_done(
                    &poll_home,
                    &poll_target,
                    &poll_api,
                    created.pairing_id,
                    created.device_secret,
                    created.expires_at,
                    Duration::from_secs(created.poll_interval_seconds.max(1)),
                    true,
                )
                .await;
            }));
            session_state.track_pairing_poller(target.config_path.clone(), handle);

            let text = format!(
                "Macro is not paired on this machine yet.\n\
                 1. Open {approval_url} (code: {code}) to approve this machine.\n\
                 2. `macrod` is waiting in the background to save your credentials automatically once approved; then run `/macro-rc` again.",
            );
            tool_result_response(
                id,
                &text,
                Some(json!({
                    "daemon_status": DaemonStatus::Unpaired,
                    "pairing_code": code,
                    "pairing_url": approval_url,
                    "expires_at": expires_at,
                })),
                false,
            )
        }
        Ok(Err(error)) => tool_result_response(
            id,
            &format!(
                "Macro is not paired on this machine yet, and starting pairing failed: {error}. Run `macrod` to pair and try `/macro-rc` again."
            ),
            Some(json!({ "daemon_status": DaemonStatus::Unpaired })),
            true,
        ),
        Err(_) => tool_result_response(
            id,
            "Macro is not paired on this machine yet, and contacting Macro to mint a pairing code timed out. Run `macrod` to pair and try `/macro-rc` again.",
            Some(json!({ "daemon_status": DaemonStatus::Unpaired })),
            true,
        ),
    }
}

/// Poll `PairingClient::claim` until the pairing is approved, gone, or expired,
/// persisting credentials atomically (0600) and optionally starting the daemon.
#[expect(
    clippy::too_many_arguments,
    reason = "explicit injected pairing parameters keep tests deterministic without globals"
)]
pub(crate) async fn claim_pairing_until_done(
    home: &MacrodHome,
    target: &TargetProfile,
    macro_api: &MacroApi,
    pairing_id: pairing_id::PairingId,
    device_secret: String,
    expires_at: chrono::DateTime<chrono::Utc>,
    poll_interval: Duration,
    auto_start_after_claim: bool,
) -> bool {
    let client = PairingClient::for_macro_api(macro_api);
    let hard_deadline = Instant::now() + MAX_PAIRING_CLAIM_DURATION;

    loop {
        tokio::time::sleep(poll_interval).await;
        if Instant::now() >= hard_deadline || expires_at <= chrono::Utc::now() {
            tracing::info!(pairing_id = %pairing_id, "background pairing claim expired");
            return false;
        }
        let claim_result = tokio::time::timeout(
            PAIRING_START_TIMEOUT,
            client.claim(pairing_id, &device_secret),
        )
        .await;
        match claim_result {
            Ok(Ok(ClaimStatus::Pending)) => {}
            Ok(Ok(ClaimStatus::Unavailable(reason))) => {
                tracing::warn!(
                    pairing_id = %pairing_id,
                    reason = %reason,
                    "transient error polling pairing claim"
                );
            }
            Ok(Ok(ClaimStatus::Claimed(credentials))) => {
                if let Err(error) =
                    persist_claimed_credentials(&target.config_path, macro_api, &credentials)
                {
                    tracing::warn!(
                        error = ?error,
                        path = %target.config_path.display(),
                        "claimed pairing credentials but could not persist config"
                    );
                    return false;
                }
                tracing::info!(
                    harness_id = %credentials.harness_id,
                    "background pairing completed and saved credentials"
                );
                if let Ok(config) = Config::load(&target.config_path) {
                    let mcp_config = config.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::mcp_setup::auto_configure_after_pairing(&mcp_config)
                    })
                    .await;
                    if auto_start_after_claim && auto_start_enabled(&config) {
                        let _ = auto_start_and_wait(home, target).await;
                    }
                }
                return true;
            }
            Ok(Ok(ClaimStatus::Gone(_))) => {
                tracing::info!(pairing_id = %pairing_id, "background pairing is no longer claimable");
                return false;
            }
            Ok(Err(error)) => {
                tracing::warn!(
                    error = ?error,
                    pairing_id = %pairing_id,
                    "transient error polling pairing claim"
                );
            }
            Err(_) => {
                tracing::warn!(
                    pairing_id = %pairing_id,
                    "pairing claim poll timed out; retrying"
                );
            }
        }
    }
}

/// Persist claimed harness credentials into `config_path` atomically (`0600`),
/// creating a minimal MCP-only config file if none exists yet.
fn persist_claimed_credentials(
    config_path: &Path,
    macro_api: &MacroApi,
    credentials: &HarnessCredentials,
) -> rootcause::Result<()> {
    if config_path.exists() {
        let mut form = ConfigForm::load(config_path)?;
        return form.persist_credentials(credentials);
    }

    if let Some(parent) = config_path.parent() {
        let mut dir_builder = std::fs::DirBuilder::new();
        dir_builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            dir_builder.mode(0o700);
        }
        dir_builder.create(parent)?;
    }

    let workspace = std::env::current_dir()
        .or_else(|_| {
            super::ipc::user_home_dir().ok_or_else(|| std::io::Error::other("no home dir"))
        })
        .unwrap_or_else(|_| PathBuf::from("."));

    let mut doc = toml_edit::DocumentMut::new();
    let default_api = MacroApi::default();
    if macro_api.api_url != default_api.api_url
        || macro_api.storage_url != default_api.storage_url
        || macro_api.web_url != default_api.web_url
    {
        let mut macro_table = toml_edit::Table::new();
        macro_table["api_url"] = toml_edit::value(macro_api.api_url.clone());
        macro_table["storage_url"] = toml_edit::value(macro_api.storage_url.clone());
        macro_table["web_url"] = toml_edit::value(macro_api.web_url.clone());
        doc["macro"] = toml_edit::Item::Table(macro_table);
    }

    let mut workspace_table = toml_edit::Table::new();
    workspace_table["path"] = toml_edit::value(workspace.to_string_lossy().into_owned());
    doc["workspace"] = toml_edit::Item::Table(workspace_table);

    let mut creds_table = toml_edit::Table::new();
    creds_table["harness_id"] = toml_edit::value(credentials.harness_id.to_string());
    creds_table["token"] = toml_edit::value(credentials.token.clone());
    doc["credentials"] = toml_edit::Item::Table(creds_table);

    crate::private_file::write(config_path, doc.to_string().as_bytes())?;
    Ok(())
}

/// Resolve the stable executable path to spawn for auto-starting `macrod`.
///
/// On Windows versioned installs (`<root>\versions\<tag>\macrod-core.exe`),
/// prefers the stable `<root>\macrod.exe` launcher when present so updates do
/// not leave background services pinned to an old version folder.
pub(crate) fn resolve_daemon_executable(current_exe: &Path) -> PathBuf {
    #[cfg(any(windows, test))]
    if current_exe
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case(CORE_EXECUTABLE))
        && let Some(tag_dir) = current_exe.parent()
        && let Some(versions_dir) = tag_dir.parent()
        && versions_dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == VERSIONS_DIRECTORY)
        && let Some(install_root) = versions_dir.parent()
    {
        let launcher = install_root.join("macrod.exe");
        if launcher.is_file() {
            return launcher;
        }
    }
    current_exe.to_path_buf()
}

/// Reap an auto-started background daemon on a detached OS thread so it never
/// becomes a `<defunct>` zombie while `macrod mcp` stays alive AND never blocks
/// `tokio::runtime::Runtime::drop` when `macrod mcp` exits.
pub(crate) fn reap_detached_child(mut child: std::process::Child) {
    let _ = std::thread::Builder::new()
        .name("macrod-reap".to_owned())
        .spawn(move || {
            let _ = child.wait();
        });
}

async fn auto_start_and_wait(home: &MacrodHome, target: &TargetProfile) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map(|path| resolve_daemon_executable(&path))
        .unwrap_or_else(|_| PathBuf::from("macrod"));
    let log_path = auto_start_log_path(home.directory(), &target.name, target.profile.is_some());
    let log_file = open_private_log(&log_path)
        .map_err(|error| format!("could not open log file {}: {error}", log_path.display()))?;
    let stderr_file = log_file
        .try_clone()
        .map_err(|error| format!("could not clone log file handle: {error}"))?;

    let mut command = std::process::Command::new(exe);
    command
        .arg("service")
        .arg("--ignore-stdin-eof")
        .arg("--config")
        .arg(&target.config_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(log_file))
        .stderr(std::process::Stdio::from(stderr_file));

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        // Detach the auto-started daemon into its own session so closing the
        // coding agent's terminal or MCP child never tears down the daemon.
        // SAFETY: `setsid()` is async-signal-safe per POSIX.1-2008.
        unsafe {
            command.pre_exec(|| {
                rustix::process::setsid().map_err(std::io::Error::from)?;
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // `CREATE_NO_WINDOW` and `DETACHED_PROCESS` are mutually exclusive in
        // Win32; pair `CREATE_NO_WINDOW` with `CREATE_NEW_PROCESS_GROUP`.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("could not spawn `macrod service`: {error}"))?;

    let deadline = Instant::now() + AUTO_START_WAIT;
    let mut socket_up = false;
    while Instant::now() < deadline {
        match IpcClient::call(&target.socket, &IpcRequest::Ping).await {
            Ok(IpcResponse::Pong {
                gateway_connected: true,
                ..
            }) => {
                reap_detached_child(child);
                return Ok(());
            }
            Ok(IpcResponse::Pong {
                gateway_connected: false,
                ..
            }) => {
                socket_up = true;
            }
            _ => {}
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("`macrod service` exited immediately with {status}"));
        }
        tokio::time::sleep(AUTO_START_POLL).await;
    }

    reap_detached_child(child);

    if socket_up {
        // IPC is accepting requests; let the Connect handler return the clear
        // GatewayOffline retryable message immediately.
        Ok(())
    } else {
        Err(format!(
            "IPC socket did not become ready within {}s",
            AUTO_START_WAIT.as_secs()
        ))
    }
}

/// Open an append-only private log file (`0600`) inside a private (`0700`)
/// directory, refusing symlinks or non-regular files and tightening existing
/// loose permissions on both the directory and the file.
pub(crate) fn open_private_log(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        let mut dir_builder = std::fs::DirBuilder::new();
        dir_builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            dir_builder.mode(0o700);
        }
        dir_builder.create(parent)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
            let expected_uid = rustix::process::geteuid().as_raw();
            let parent_meta = std::fs::symlink_metadata(parent)?;
            if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "log parent directory must be a real directory, not a symlink",
                ));
            }
            if parent_meta.uid() != expected_uid {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "log parent directory is owned by another user",
                ));
            }
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        }
    }

    // Refuse symlinks or special files if the log file already exists.
    let pre_existing_meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "refusing to write daemon log to symlink or non-regular file",
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt as _;
                if meta.uid() != rustix::process::geteuid().as_raw() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "refusing to write daemon log owned by another user",
                    ));
                }
            }
            Some(meta)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };

    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    let fd_meta = file.metadata()?;
    if !fd_meta.is_file() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "opened daemon log is not a regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        if let Some(prev) = pre_existing_meta
            && (prev.dev() != fd_meta.dev() || prev.ino() != fd_meta.ino())
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "daemon log file changed while opening",
            ));
        }
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = pre_existing_meta;
    Ok(file)
}
