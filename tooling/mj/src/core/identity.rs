//! Who and what ran a command: agent or human, and the recipe of a `just`
//! command line.

use std::ffi::OsString;

use nom::Parser;
use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::combinator::{all_consuming, rest};
use nom::sequence::preceded;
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
    Antigravity,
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
                "antigravity" | "agy" => Agent::Antigravity,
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
        } else if is_set("ANTIGRAVITY_AGENT") {
            Agent::Antigravity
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

/// The parts of a `just` command line that name what it runs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JustInvocation {
    /// The `-f`/`--justfile` value, when given.
    pub justfile: Option<OsString>,
    /// The plain words: not options, option values or `NAME=value` overrides.
    pub words: Vec<String>,
}

/// What a justfile or module (with its imports) declares that the recipe
/// search follows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Declarations {
    pub modules: Vec<String>,
    /// `(alias, target)`, the target possibly a `module::recipe` path.
    pub aliases: Vec<(String, String)>,
}

/// The justfile of `--justfile=<path>` or `-f<path>`.
fn attached_justfile(argument: &str) -> Option<&str> {
    let mut option = all_consuming(preceded(
        alt((
            tag::<&str, &str, nom::error::Error<&str>>("--justfile="),
            tag("-f"),
        )),
        rest,
    ));
    let (_, justfile) = option.parse(argument).ok()?;
    (!justfile.is_empty()).then_some(justfile)
}

/// Bounds the search when aliases point at aliases.
const MAX_RECIPE_STEPS: usize = 16;

impl JustInvocation {
    pub fn parse(arguments: &[OsString]) -> JustInvocation {
        let mut invocation = JustInvocation::default();
        let mut arguments = arguments.iter().skip(1);

        while let Some(argument) = arguments.next() {
            let Some(text) = argument.to_str() else {
                continue;
            };
            if text == "--set" {
                arguments.next();
                arguments.next();
                continue;
            }
            if text == "-f" || text == "--justfile" {
                invocation.justfile = arguments.next().cloned();
                continue;
            }
            if let Some(justfile) = attached_justfile(text) {
                invocation.justfile = Some(OsString::from(justfile));
                continue;
            }
            if JUST_OPTIONS_WITH_VALUE.contains(&text) {
                arguments.next();
                continue;
            }
            if text.starts_with('-') || text.contains('=') {
                continue;
            }
            invocation.words.push(text.to_string());
        }
        invocation
    }

    /// The recipe it runs, with its module path joined by `::`: `rust::clippy`
    /// for `just rust clippy`, `just rust::clippy` or an `alias clippy :=
    /// rust::clippy`; `check` for `just check full`; `apps/web/build-wasm`
    /// for a path recipe. `declarations` gives what a module path declares
    /// (the root's for an empty path). `None` when no recipe is named or the
    /// result is too long or has other characters.
    pub fn recipe(&self, declarations: impl Fn(&[String]) -> Declarations) -> Option<String> {
        let mut segments: std::collections::VecDeque<String> = self
            .words
            .iter()
            .flat_map(|word| word.split("::").map(str::to_string).collect::<Vec<_>>())
            .collect();
        let mut path: Vec<String> = Vec::new();

        for _ in 0..MAX_RECIPE_STEPS {
            let segment = segments.pop_front()?;
            let declared = declarations(&path);
            if let Some((_, target)) = declared.aliases.iter().find(|(name, _)| *name == segment) {
                for part in target.rsplit("::") {
                    segments.push_front(part.to_string());
                }
                continue;
            }
            if !segments.is_empty() && declared.modules.contains(&segment) {
                path.push(segment);
                continue;
            }
            path.push(segment);
            let recipe = path.join("::");
            let is_bounded = recipe.len() <= MAX_RECIPE_LEN
                && recipe.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'/' | b':' | b'.')
                });
            return is_bounded.then_some(recipe);
        }
        None
    }
}

#[cfg(test)]
mod test;
