//! Who and what ran a command: agent or human, and the recipe of a `just`
//! command line.

use std::ffi::OsString;

use sha2::{Digest, Sha256};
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
/// How a run names the person who ran it, on its span and metrics. The one
/// place to change it.
pub const USER_IDENTITY: UserIdentity = UserIdentity::Login;

/// How the login name appears in telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the choices USER_IDENTITY can switch to")
)]
pub enum UserIdentity {
    /// The login name as it is.
    Login,
    /// A stable pseudonym: the first 12 hex digits of its SHA-256.
    Hashed,
    /// Not sent.
    Omitted,
}

impl UserIdentity {
    pub fn of(self, login: &str) -> Option<String> {
        match self {
            UserIdentity::Login => Some(login.to_string()),
            UserIdentity::Hashed => {
                let digest = Sha256::digest(login.as_bytes());
                Some(
                    digest
                        .iter()
                        .take(6)
                        .map(|byte| format!("{byte:02x}"))
                        .collect(),
                )
            }
            UserIdentity::Omitted => None,
        }
    }
}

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

#[cfg(test)]
mod test;
