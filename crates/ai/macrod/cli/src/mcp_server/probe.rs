//! Deterministic local caller, multiplexer, git, and transcript probing run by
//! `macrod mcp` before sending an IPC request to the local `macrod` daemon.
//!
//! Because `macrod mcp` runs as a stdio child of the coding agent process, it
//! inherits the host harness's exact parent PID chain, working directory, and
//! multiplexer/session environment variables (`HC_TERMINAL_ID`, `CODEX_THREAD_ID`,
//! `ANTIGRAVITY_CONVERSATION_ID`, `TMUX_PANE`, etc.). All classification and
//! safety-validation rules delegate to pure functions in [`macrod_core::mcp`].

use std::collections::HashSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use macrod_core::adapter::claude_code::encode_claude_project_path;
use macrod_core::domain::{
    HarnessKind, NativeSessionId, SteeringTarget, TerminalAddress, WorkdirPath,
};
use macrod_core::mcp::{
    DetectedHost, HerdrEnvValues, MAX_ANCESTRY_HOPS, MAX_IPC_FRAME_BYTES, McpError, ProcessSample,
    classify_ancestry, parse_claude_session_file, resolve_herdr_steering_from_env,
    validate_transcript_path,
};

use super::ipc::{allowed_transcript_roots, user_home_dir};
use crate::native_bridge::transcript_fs::locate_transcript;

/// Freshness window for heuristic fallback transcript discovery when neither
/// PID session files nor open FDs match.
const FALLBACK_TRANSCRIPT_WINDOW: Duration = Duration::from_secs(60);

/// Maximum time spent querying `git remote get-url origin`.
const GIT_REMOTE_TIMEOUT: Duration = Duration::from_secs(2);

mod environment {
    macro_env_var::maybe_env_var! {
        pub struct HcTerminalId;
    }
    macro_env_var::maybe_env_var! {
        pub struct HcBin;
    }
    macro_env_var::maybe_env_var! {
        pub struct HcTerminalSocket;
    }
    macro_env_var::maybe_env_var! {
        pub struct HcScope;
    }
    macro_env_var::maybe_env_var! {
        pub struct HerdrEnv;
    }
    macro_env_var::maybe_env_var! {
        pub struct HerdrBinPath;
    }
    macro_env_var::maybe_env_var! {
        pub struct HerdrPaneId;
    }
    macro_env_var::maybe_env_var! {
        pub struct HerdrAgentName;
    }
    macro_env_var::maybe_env_var! {
        pub struct Tmux;
    }
    macro_env_var::maybe_env_var! {
        pub struct TmuxPane;
    }
    macro_env_var::maybe_env_var! {
        pub struct CodexThreadId;
    }
    macro_env_var::maybe_env_var! {
        pub struct CodexSessionId;
    }
    macro_env_var::maybe_env_var! {
        pub struct Claudecode;
    }
    macro_env_var::maybe_env_var! {
        pub struct AntigravityConversationId;
    }
}

/// All deterministic local context collected for one `macro_remote_*` tool call.
#[derive(Debug, Clone)]
pub(crate) struct ProbeResult {
    pub harness: HarnessKind,
    pub native_session_id: Option<NativeSessionId>,
    pub transcript_path: Option<PathBuf>,
    pub cwd: WorkdirPath,
    pub repo_url: Option<String>,
    pub steering: SteeringTarget,
    pub warnings: Vec<String>,
}

/// Caller overrides passed directly to `macro_remote_connect`.
#[derive(Debug, Default)]
pub(crate) struct ProbeOverrides<'a> {
    pub cwd: Option<&'a Path>,
    pub session_id: Option<&'a NativeSessionId>,
    pub transcript_path: Option<&'a Path>,
}

/// Collect caller identity, steering target, git origin, and transcript path.
///
/// When neither a native session ID nor a Herdr terminal is detected (e.g.
/// standalone IDE harnesses such as Cursor, Windsurf, OpenCode, or Gemini CLI),
/// `fallback_session_id` (stable for the lifetime of this `macrod mcp` stdio
/// process) is attached so double-connect idempotency, status, and disconnect
/// work identically across all harnesses.
pub(crate) async fn probe_caller(
    overrides: ProbeOverrides<'_>,
    fallback_session_id: &NativeSessionId,
) -> Result<ProbeResult, McpError> {
    let mut warnings = Vec::new();
    let ancestors = collect_process_ancestry();
    let host = classify_ancestry(&ancestors);

    let codex_env_id = read_codex_env_session_id();
    let antigravity_env_id = read_antigravity_env_session_id();
    let harness = resolve_harness_kind(host, codex_env_id.is_some(), antigravity_env_id.is_some());
    let agent_pid = host.map(|detected| detected.pid);

    let env_values = read_herdr_env();
    let (steering, steering_warning) = resolve_herdr_steering_from_env(&env_values);
    if let Some(warning) = steering_warning {
        warnings.push(warning);
    }

    let home = user_home_dir();
    let mut native_session_id = overrides.session_id.cloned();
    let mut claude_hint_cwd: Option<WorkdirPath> = None;

    // 1. Deterministic Claude Code session discovery via ~/.claude/sessions/<pid>.json.
    if harness == HarnessKind::ClaudeCode
        && let (Some(home_dir), Some(pid)) = (home.as_deref(), agent_pid)
        && let Some(hint) = read_claude_session_hint(home_dir, pid)
    {
        if native_session_id.is_none() {
            native_session_id = Some(hint.session_id);
        }
        claude_hint_cwd = hint.cwd;
    }

    // 2. Deterministic Codex / Antigravity session discovery via inherited env vars.
    if harness == HarnessKind::Codex && native_session_id.is_none() {
        native_session_id = codex_env_id;
    } else if harness == HarnessKind::Antigravity && native_session_id.is_none() {
        native_session_id = antigravity_env_id;
    }

    // 3. Working directory: explicit override > Claude PID session hint > process cwd.
    let cwd = resolve_cwd(overrides.cwd, claude_hint_cwd)?;

    // 4. Transcript path: explicit safe override (strictly under `$HOME` harness roots),
    //    else deterministic per-harness lookup.
    let transcript_path = if let Some(explicit) = overrides.transcript_path {
        Some(validate_existing_transcript_path(explicit)?)
    } else if let Some(home_dir) = home.as_deref() {
        discover_transcript(
            harness,
            home_dir,
            cwd.as_path(),
            agent_pid,
            &mut native_session_id,
        )
    } else {
        None
    };

    // 5. Guarantee a stable session identity for standalone harnesses lacking
    //    both a native session ID and a Herdr terminal address.
    if native_session_id.is_none() && steering.terminal_address().is_none() {
        native_session_id = Some(fallback_session_id.clone());
    }

    // 6. Git origin remote URL (best-effort, bounded 2s timeout, stripped of credentials).
    let repo_url = detect_git_origin(cwd.as_path()).await;

    Ok(ProbeResult {
        harness,
        native_session_id,
        transcript_path,
        cwd,
        repo_url,
        steering,
        warnings,
    })
}

/// Lightweight caller identity probe for `macro_remote_status` and
/// `macro_remote_disconnect` (avoids spawning `git`).
pub(crate) fn probe_lookup(
    fallback_session_id: &NativeSessionId,
) -> (
    HarnessKind,
    Option<NativeSessionId>,
    Option<TerminalAddress>,
) {
    let ancestors = collect_process_ancestry();
    let host = classify_ancestry(&ancestors);
    let codex_env_id = read_codex_env_session_id();
    let antigravity_env_id = read_antigravity_env_session_id();
    let harness = resolve_harness_kind(host, codex_env_id.is_some(), antigravity_env_id.is_some());
    let agent_pid = host.map(|detected| detected.pid);
    let env_values = read_herdr_env();
    let (steering, _) = resolve_herdr_steering_from_env(&env_values);
    let terminal = steering.terminal_address().cloned();

    let mut native_session_id = None;
    if harness == HarnessKind::ClaudeCode
        && let (Some(home_dir), Some(pid)) = (user_home_dir().as_deref(), agent_pid)
        && let Some(hint) = read_claude_session_hint(home_dir, pid)
    {
        native_session_id = Some(hint.session_id);
    } else if harness == HarnessKind::Codex {
        native_session_id = codex_env_id;
    } else if harness == HarnessKind::Antigravity {
        native_session_id = antigravity_env_id;
    }

    if native_session_id.is_none() && terminal.is_none() {
        native_session_id = Some(fallback_session_id.clone());
    }

    (harness, native_session_id, terminal)
}

/// Validate that a caller-supplied `transcript_path` canonicalizes to an
/// existing regular `.jsonl` file strictly inside a known `$HOME` harness
/// session root (never caller-controlled `cwd`).
pub(crate) fn validate_existing_transcript_path(raw_path: &Path) -> Result<PathBuf, McpError> {
    let roots = allowed_transcript_roots();
    validate_existing_transcript_path_with_roots(raw_path, &roots)
}

/// Core implementation of [`validate_existing_transcript_path`] with explicit
/// canonicalized `allowed_roots` (injectable for isolated unit tests).
pub(crate) fn validate_existing_transcript_path_with_roots(
    raw_path: &Path,
    allowed_roots: &[PathBuf],
) -> Result<PathBuf, McpError> {
    if raw_path.to_string_lossy().contains('\0') {
        return Err(McpError::ContainsNul);
    }
    let canonical = std::fs::canonicalize(raw_path).map_err(|_| {
        McpError::UnsafeTranscriptPath("transcript path does not exist or could not be resolved")
    })?;
    // Verify regular file on the canonical path itself (tightening metadata TOCTOU).
    let metadata = std::fs::metadata(&canonical)
        .map_err(|_| McpError::UnsafeTranscriptPath("transcript path is unreadable"))?;
    if !metadata.is_file() {
        return Err(McpError::UnsafeTranscriptPath(
            "transcript path must point to a regular file",
        ));
    }
    validate_transcript_path(&canonical, allowed_roots)?;
    Ok(canonical)
}

/// Safely read a bounded, non-symlink regular UTF-8 file (e.g.
/// `~/.claude/sessions/<pid>.json`), refusing symlinks, special files/FIFOs,
/// and files larger than `max_bytes` before allocating.
pub(crate) fn read_bounded_regular_file(path: &Path, max_bytes: usize) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > max_bytes as u64 {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let fd_meta = file.metadata().ok()?;
    if !fd_meta.is_file() || fd_meta.len() > max_bytes as u64 {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        if meta.dev() != fd_meta.dev() || meta.ino() != fd_meta.ino() {
            return None;
        }
    }
    let mut buf = Vec::with_capacity(usize::try_from(fd_meta.len()).unwrap_or(0).min(max_bytes));
    let limit = u64::try_from(max_bytes).ok()?.saturating_add(1);
    file.take(limit).read_to_end(&mut buf).ok()?;
    if buf.len() > max_bytes {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn resolve_harness_kind(
    host: Option<DetectedHost>,
    has_codex_env: bool,
    has_antigravity_env: bool,
) -> HarnessKind {
    if let Some(detected) = host {
        return detected.kind;
    }
    if has_codex_env {
        return HarnessKind::Codex;
    }
    if env_non_empty(environment::Claudecode::new().and_then(|v| v.value().map(str::to_owned)))
        .is_some()
    {
        return HarnessKind::ClaudeCode;
    }
    if has_antigravity_env {
        return HarnessKind::Antigravity;
    }
    HarnessKind::Generic
}

fn resolve_cwd(
    explicit_override: Option<&Path>,
    claude_hint_cwd: Option<WorkdirPath>,
) -> Result<WorkdirPath, McpError> {
    if let Some(explicit) = explicit_override {
        return Ok(WorkdirPath::try_new(explicit)?);
    }
    if let Some(hint) = claude_hint_cwd {
        return Ok(hint);
    }
    let current = std::env::current_dir().map_err(|_| McpError::InvalidField {
        field: "cwd",
        reason: "could not determine current working directory",
    })?;
    Ok(WorkdirPath::try_new(current)?)
}

fn read_claude_session_hint(
    home: &Path,
    agent_pid: u32,
) -> Option<macrod_core::mcp::ClaudeSessionHint> {
    let path = home
        .join(".claude")
        .join("sessions")
        .join(format!("{agent_pid}.json"));
    let raw = read_bounded_regular_file(&path, MAX_IPC_FRAME_BYTES)?;
    parse_claude_session_file(&raw).ok()
}

fn discover_transcript(
    harness: HarnessKind,
    home: &Path,
    cwd: &Path,
    agent_pid: Option<u32>,
    native_session_id: &mut Option<NativeSessionId>,
) -> Option<PathBuf> {
    let empty_claimed = HashSet::new();
    let window_start = SystemTime::now()
        .checked_sub(FALLBACK_TRANSCRIPT_WINDOW)
        .unwrap_or(SystemTime::UNIX_EPOCH);

    // Primary deterministic lookup through `HarnessAdapter::transcript_search_plan`.
    if native_session_id.is_some()
        && let Some(found) = locate_transcript(
            harness,
            home,
            cwd,
            native_session_id.as_ref(),
            window_start,
            &empty_claimed,
        )
    {
        return Some(found);
    }

    // Secondary (Linux): inspect `/proc/<agent_pid>/fd` for open native JSONL files.
    #[cfg(target_os = "linux")]
    if let Some(pid) = agent_pid
        && let Some(found) = find_open_transcript_fd_linux(harness, home, pid)
    {
        if native_session_id.is_none()
            && let Some(stem) = found.file_stem().and_then(|stem| stem.to_str())
            && let Ok(parsed) = NativeSessionId::try_new(stem)
        {
            *native_session_id = Some(parsed);
        }
        return Some(found);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = agent_pid;

    // Fallback: harness-specific newest unclaimed transcript in `cwd` modified within 60s.
    match harness {
        HarnessKind::ClaudeCode => {
            let found = newest_claude_transcript_in_cwd(home, cwd, window_start)?;
            if native_session_id.is_none()
                && let Some(stem) = found.file_stem().and_then(|stem| stem.to_str())
                && let Ok(parsed) = NativeSessionId::try_new(stem)
            {
                *native_session_id = Some(parsed);
            }
            Some(found)
        }
        HarnessKind::Codex => {
            locate_transcript(harness, home, cwd, None, window_start, &empty_claimed)
        }
        _ => None,
    }
}

fn newest_claude_transcript_in_cwd(home: &Path, cwd: &Path, since: SystemTime) -> Option<PathBuf> {
    let dir = home
        .join(".claude")
        .join("projects")
        .join(encode_claude_project_path(cwd));
    let entries = std::fs::read_dir(dir).ok()?;
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|ft| ft.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
        })
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
            (modified >= since).then_some((modified, path))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

#[cfg(target_os = "linux")]
fn find_open_transcript_fd_linux(harness: HarnessKind, home: &Path, pid: u32) -> Option<PathBuf> {
    let allowed_root = match harness {
        HarnessKind::ClaudeCode => home.join(".claude").join("projects"),
        HarnessKind::Codex => home.join(".codex").join("sessions"),
        _ => return None,
    };
    let canon_root = std::fs::canonicalize(&allowed_root).ok()?;
    let fd_dir = PathBuf::from(format!("/proc/{pid}/fd"));
    let entries = std::fs::read_dir(fd_dir).ok()?;
    for entry in entries.filter_map(Result::ok) {
        let Ok(target) = std::fs::read_link(entry.path()) else {
            continue;
        };
        if !target.is_file() {
            continue;
        }
        let is_jsonl = target
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"));
        if !is_jsonl {
            continue;
        }
        if harness == HarnessKind::Codex
            && !target
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("rollout-"))
        {
            continue;
        }
        if let Ok(canon) = std::fs::canonicalize(&target)
            && canon.starts_with(&canon_root)
        {
            return Some(canon);
        }
    }
    None
}

async fn detect_git_origin(cwd: &Path) -> Option<String> {
    let output = tokio::time::timeout(
        GIT_REMOTE_TIMEOUT,
        crate::clients::git::git(cwd, &["remote", "get-url", "origin"]),
    )
    .await
    .ok()?
    .ok()?;
    crate::repository::Repository::parse(&output)
        .ok()
        .map(|repo| repo.url)
}

fn read_codex_env_session_id() -> Option<NativeSessionId> {
    let thread =
        env_non_empty(environment::CodexThreadId::new().and_then(|v| v.value().map(str::to_owned)));
    let session = env_non_empty(
        environment::CodexSessionId::new().and_then(|v| v.value().map(str::to_owned)),
    );
    thread
        .or(session)
        .and_then(|raw| NativeSessionId::try_new(raw).ok())
}

fn read_antigravity_env_session_id() -> Option<NativeSessionId> {
    env_non_empty(
        environment::AntigravityConversationId::new().and_then(|v| v.value().map(str::to_owned)),
    )
    .and_then(|raw| NativeSessionId::try_new(raw).ok())
}

fn read_herdr_env() -> HerdrEnvValues {
    HerdrEnvValues {
        hc_terminal_id: env_non_empty(
            environment::HcTerminalId::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        hc_bin: env_non_empty(environment::HcBin::new().and_then(|v| v.value().map(str::to_owned))),
        hc_terminal_socket: env_non_empty(
            environment::HcTerminalSocket::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        hc_scope: env_non_empty(
            environment::HcScope::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        herdr_env: env_non_empty(
            environment::HerdrEnv::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        herdr_bin_path: env_non_empty(
            environment::HerdrBinPath::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        herdr_pane_id: env_non_empty(
            environment::HerdrPaneId::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        herdr_agent_name: env_non_empty(
            environment::HerdrAgentName::new().and_then(|v| v.value().map(str::to_owned)),
        ),
        tmux: env_non_empty(environment::Tmux::new().and_then(|v| v.value().map(str::to_owned))),
        tmux_pane: env_non_empty(
            environment::TmuxPane::new().and_then(|v| v.value().map(str::to_owned)),
        ),
    }
}

fn env_non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

/// Walk parent PIDs up to [`MAX_ANCESTRY_HOPS`] (8 hops).
fn collect_process_ancestry() -> Vec<ProcessSample> {
    #[cfg(target_os = "linux")]
    {
        collect_ancestry_linux()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        collect_ancestry_unix_ps()
    }
    #[cfg(windows)]
    {
        collect_ancestry_windows()
    }
}

#[cfg(target_os = "linux")]
fn collect_ancestry_linux() -> Vec<ProcessSample> {
    let mut samples = Vec::new();
    let mut seen = HashSet::new();
    let mut pid = match rustix::process::getppid() {
        Some(ppid) => ppid.as_raw_nonzero().get() as u32,
        None => return samples,
    };

    for _ in 0..MAX_ANCESTRY_HOPS {
        if pid <= 1 || !seen.insert(pid) {
            break;
        }
        let Some((name, ppid)) = read_proc_stat(pid) else {
            break;
        };
        let cmdline = read_proc_cmdline(pid);
        samples.push(ProcessSample { pid, name, cmdline });
        pid = ppid;
    }
    samples
}

#[cfg(target_os = "linux")]
pub(crate) fn parse_linux_proc_stat(stat: &str) -> Option<(String, u32)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = stat[open + 1..close].to_owned();
    // Fields after ") ": state (0), ppid (1).
    let rest = stat.get(close + 2..)?;
    let ppid = rest.split_whitespace().nth(1)?.parse::<u32>().ok()?;
    Some((comm, ppid))
}

#[cfg(target_os = "linux")]
fn read_proc_stat(pid: u32) -> Option<(String, u32)> {
    let raw = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_linux_proc_stat(&raw)
}

#[cfg(target_os = "linux")]
fn read_proc_cmdline(pid: u32) -> Vec<String> {
    let Ok(bytes) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
        return Vec::new();
    };
    bytes
        .split(|&byte| byte == 0)
        .filter(|segment| !segment.is_empty())
        .map(|segment| String::from_utf8_lossy(segment).into_owned())
        .collect()
}

#[cfg(all(unix, not(target_os = "linux")))]
fn collect_ancestry_unix_ps() -> Vec<ProcessSample> {
    let mut samples = Vec::new();
    let mut seen = HashSet::new();
    let mut pid = match rustix::process::getppid() {
        Some(ppid) => ppid.as_raw_nonzero().get() as u32,
        None => return samples,
    };

    for _ in 0..MAX_ANCESTRY_HOPS {
        if pid <= 1 || !seen.insert(pid) {
            break;
        }
        let Ok(output) = std::process::Command::new("ps")
            .args(["-o", "ppid=,comm=", "-p", &pid.to_string()])
            .output()
        else {
            break;
        };
        if !output.status.success() {
            break;
        }
        let line = String::from_utf8_lossy(&output.stdout);
        let mut parts = line.trim().splitn(2, char::is_whitespace);
        let Some(ppid) = parts.next().and_then(|s| s.trim().parse::<u32>().ok()) else {
            break;
        };
        let name = parts.next().unwrap_or_default().trim().to_owned();
        let cmdline = std::process::Command::new("ps")
            .args(["-o", "args=", "-p", &pid.to_string()])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| {
                let raw = String::from_utf8_lossy(&out.stdout);
                shell_words::split(raw.trim())
                    .unwrap_or_else(|_| raw.split_whitespace().map(str::to_owned).collect())
            })
            .unwrap_or_default();
        samples.push(ProcessSample { pid, name, cmdline });
        pid = ppid;
    }
    samples
}

#[cfg(windows)]
fn collect_ancestry_windows() -> Vec<ProcessSample> {
    use std::collections::HashMap;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    let mut samples = Vec::new();
    // SAFETY: TH32CS_SNAPPROCESS takes a read-only process snapshot owned by this scope.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
        return samples;
    }

    let mut table: HashMap<u32, (u32, String)> = HashMap::new();
    // SAFETY: PROCESSENTRY32W is POD and `dwSize` is initialized before calling Process32FirstW.
    unsafe {
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                table.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
    }

    let mut seen = HashSet::new();
    let self_pid = std::process::id();
    let Some(&(mut pid, _)) = table.get(&self_pid) else {
        return samples;
    };
    for _ in 0..MAX_ANCESTRY_HOPS {
        if pid == 0 || !seen.insert(pid) {
            break;
        }
        let Some((ppid, name)) = table.get(&pid) else {
            break;
        };
        samples.push(ProcessSample {
            pid,
            name: name.clone(),
            cmdline: vec![name.clone()],
        });
        pid = *ppid;
    }
    samples
}
