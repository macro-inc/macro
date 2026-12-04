//! Who and what ran a command: agent or human, user, host, worktree, recipe.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use strum::IntoStaticStr;

/// Whether a coding agent ran the command, and which one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum Agent {
    Human,
    ClaudeCode,
    Codex,
    Cursor,
    Opencode,
    Gemini,
    /// `AI_AGENT` names an agent mj does not know.
    Other,
}

impl Agent {
    /// Detects the agent from the environment variables the agent CLIs set.
    /// `AI_AGENT` (a cross-tool convention, e.g. `claude-code_2-1-3_agent`)
    /// wins; otherwise each CLI's own marker.
    pub fn detect(env: impl Fn(&str) -> Option<String>) -> Agent {
        if let Some(declared) = env("AI_AGENT").filter(|value| !value.is_empty()) {
            return match declared.split(['_', '/', '@']).next().unwrap_or_default() {
                "claude-code" | "claude" => Agent::ClaudeCode,
                "codex" => Agent::Codex,
                "cursor" | "cursor-agent" => Agent::Cursor,
                "opencode" => Agent::Opencode,
                "gemini" | "gemini-cli" => Agent::Gemini,
                _ => Agent::Other,
            };
        }

        let is_set = |name: &str| env(name).is_some_and(|value| !value.is_empty());
        if is_set("CLAUDECODE") {
            Agent::ClaudeCode
        } else if is_set("CODEX_SANDBOX") || is_set("CODEX_THREAD_ID") {
            Agent::Codex
        } else if is_set("CURSOR_AGENT") {
            Agent::Cursor
        } else if is_set("OPENCODE") {
            Agent::Opencode
        } else if is_set("GEMINI_CLI") {
            Agent::Gemini
        } else {
            Agent::Human
        }
    }

    pub fn as_str(self) -> &'static str {
        self.into()
    }
}

/// The login name, or the numeric uid when no name is set.
pub fn user(env: impl Fn(&str) -> Option<String>) -> String {
    env("USER")
        .or_else(|| env("LOGNAME"))
        .filter(|name| !name.is_empty())
        // SAFETY: getuid has no preconditions and cannot fail.
        .unwrap_or_else(|| unsafe { libc::getuid() }.to_string())
}

pub fn hostname() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is valid for its whole length; gethostname writes at
    // most that many bytes.
    let result = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if result != 0 {
        return "unknown".to_string();
    }

    let length = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[..length]).into_owned()
}

/// The checkout the command runs in: the nearest directory with a `.git`
/// entry (a worktree has a `.git` file).
pub fn worktree(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|directory| directory.join(".git").exists())
        .map(Path::to_path_buf)
}

/// Options of `just` that take a value, which the recipe search must skip.
const JUST_OPTIONS_WITH_VALUE: &[&str] = &[
    "-f",
    "--justfile",
    "-d",
    "--working-directory",
    "--shell",
    "--shell-arg",
    "-E",
    "--dotenv-path",
    "--dotenv-filename",
    "--color",
    "--command-color",
    "--tempdir",
    "--timestamp-format",
    "--chooser",
    "--list-heading",
    "--list-prefix",
];
const MAX_RECIPE_LEN: usize = 64;

/// The recipe of a `just` command line: its first argument that is not an
/// option, an option's value or a `NAME=value` override, e.g. `check` for
/// `just --set x 1 check full`, or `apps/web/build-wasm` for a path recipe.
pub fn recipe_from_just_args(arguments: &[OsString]) -> Option<String> {
    let mut arguments = arguments
        .iter()
        .skip(1)
        .filter_map(|argument| argument.to_str());

    while let Some(argument) = arguments.next() {
        if argument == "--set" {
            arguments.next();
            arguments.next();
            continue;
        }
        if JUST_OPTIONS_WITH_VALUE.contains(&argument) {
            arguments.next();
            continue;
        }
        if argument.starts_with('-') || argument.contains('=') {
            continue;
        }

        let is_bounded = argument.len() <= MAX_RECIPE_LEN
            && argument.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'/' | b':' | b'.')
            });
        return is_bounded.then(|| argument.to_string());
    }

    None
}

/// The recipe of the nearest `just` among the parent processes, read from
/// `/proc` (just itself exports nothing the recipe could read). Linux only.
pub fn recipe() -> Option<String> {
    let mut pid = std::os::unix::process::parent_id();

    for _ in 0..MAX_ANCESTORS {
        if pid <= 1 {
            return None;
        }

        let arguments = process_arguments(pid)?;
        let is_just = arguments
            .first()
            .and_then(|program| Path::new(program).file_name())
            .is_some_and(|name| name == "just");
        if is_just {
            return recipe_from_just_args(&arguments);
        }

        pid = parent_of(pid)?;
    }

    None
}

/// Just runs a recipe line through `sh -c`, so its process is the
/// grandparent; a few more levels cover recipes that call scripts.
const MAX_ANCESTORS: usize = 5;

fn process_arguments(pid: u32) -> Option<Vec<OsString>> {
    use std::os::unix::ffi::OsStrExt;

    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(
        raw.split(|byte| *byte == 0)
            .filter(|argument| !argument.is_empty())
            .map(|argument| std::ffi::OsStr::from_bytes(argument).to_os_string())
            .collect(),
    )
}

fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    crate::parsers::parent_pid_from_stat(&stat)
}
