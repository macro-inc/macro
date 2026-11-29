//! Turns Codex's refusal of a sandbox mode its host policy forbids into a
//! notice the person who prompted can act on.
//!
//! An administrator can limit the sandbox modes Codex may use on a machine
//! (Codex's managed requirements, `allowed_sandbox_modes`). codex-acp still
//! advertises and defaults to modes the policy forbids, so ACP carries no
//! allowed set to choose from before a prompt, and Codex refuses the prompt
//! instead, before any model call. codex-acp answers that `session/prompt`
//! with a bare JSON-RPC internal error whose `data.details` holds Codex's
//! constraint message, which names the policy file's path on this machine.
//!
//! The bridge rewrites that one recognized shape before it leaves the
//! machine: the error keeps its code, its message names the refused mode, and
//! its `data` becomes a [`FailureNotice`] the fold shows instead of "Internal
//! error". The raw details never reach the service. Anything else passes
//! through unchanged, and nothing is remembered between answers, so a policy
//! that changes takes effect on the next prompt.

use agent_runtime_protocol::domain::turn::{FailureNotice, FailureNoticeKind};
use serde_json::Value;

#[cfg(test)]
mod test;

/// JSON-RPC's internal error, which codex-acp answers every Codex failure with.
const INTERNAL_ERROR: i64 = -32603;

/// A Codex sandbox mode, as Codex's constraint errors spell it: the `Debug`
/// form of `SandboxModeRequirement`, or (in the allowed set of the
/// deny-read check) its policy spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString)]
pub(crate) enum CodexSandboxMode {
    #[strum(serialize = "ReadOnly", serialize = "read-only")]
    ReadOnly,
    #[strum(serialize = "WorkspaceWrite", serialize = "workspace-write")]
    WorkspaceWrite,
    #[strum(serialize = "DangerFullAccess", serialize = "danger-full-access")]
    DangerFullAccess,
    #[strum(serialize = "ExternalSandbox", serialize = "external-sandbox")]
    ExternalSandbox,
}

impl CodexSandboxMode {
    /// The mode as an administrator writes it in `allowed_sandbox_modes`.
    pub(crate) fn policy_name(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::WorkspaceWrite => "workspace-write",
            Self::DangerFullAccess => "danger-full-access",
            Self::ExternalSandbox => "external-sandbox",
        }
    }

    /// Whether the mode lifts the sandbox rather than confining the agent.
    /// A policy that forbids one is never worth asking to loosen for it.
    fn is_unconfined(self) -> bool {
        match self {
            Self::ReadOnly | Self::WorkspaceWrite => false,
            Self::DangerFullAccess | Self::ExternalSandbox => true,
        }
    }
}

/// Codex refused a sandbox mode because its host policy does not allow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SandboxModeDenial {
    /// The mode the session asked for.
    pub(crate) requested: CodexSandboxMode,
    /// The modes the policy allows, in Codex's order.
    pub(crate) allowed: Vec<CodexSandboxMode>,
}

impl SandboxModeDenial {
    /// Read Codex's constraint message, e.g. ``invalid value for
    /// `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly,
    /// DangerFullAccess] (set by …)``, possibly behind a context prefix; the
    /// deny-read check writes the allowed set as `[read-only, workspace-write]`.
    /// `None` for any other text, or a mode name this version does not know.
    pub(crate) fn parse(details: &str) -> Option<Self> {
        let (_, requested, allowed) = lazy_regex::regex_captures!(
            r"(?:^|: )invalid value for `sandbox_mode`: `([A-Za-z]+)` is not in the allowed set \[((?:[A-Za-z]+(?:-[a-z]+)*, )*[A-Za-z]+(?:-[a-z]+)*)?\] \(set by .+\)$",
            details
        )?;
        let allowed = if allowed.is_empty() {
            Vec::new()
        } else {
            allowed
                .split(", ")
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?
        };
        Some(Self {
            requested: requested.parse().ok()?,
            allowed,
        })
    }

    fn message(&self) -> String {
        format!(
            "Codex's sandbox policy on this machine does not allow {}",
            self.requested.policy_name()
        )
    }

    fn notice(&self) -> FailureNotice {
        let allowed = if self.allowed.is_empty() {
            "none".to_owned()
        } else {
            self.allowed
                .iter()
                .map(|mode| mode.policy_name())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let requested = self.requested.policy_name();
        // Never ask for a policy to be loosened to an unconfined mode: the
        // way out is a mode the policy already allows.
        let action = if self.requested.is_unconfined() {
            format!(
                "The session's mode needs {requested}, which this machine's Codex policy \
                 does not allow. Start the agent in a mode the policy allows."
            )
        } else {
            format!("Ask whoever manages this machine's Codex policy to allow {requested}.")
        };
        FailureNotice {
            kind: FailureNoticeKind::SandboxModeNotAllowed,
            title: "Codex's policy on this machine blocked this session".to_owned(),
            body: format!(
                "{action} The policy allows only: {allowed}. Codex refused before any \
                 model call, so trying again fails the same way until the mode or the \
                 policy changes."
            ),
            link: None,
        }
    }
}

/// Rewrite `message` in place when it is Codex's sandbox policy refusal,
/// returning the denial it found.
pub(crate) fn explain_denial(message: &mut Value) -> Option<SandboxModeDenial> {
    let error = message.get_mut("error")?.as_object_mut()?;
    if error.get("code").and_then(Value::as_i64) != Some(INTERNAL_ERROR) {
        return None;
    }
    let details = error.get("data")?.get("details")?.as_str()?;
    let denial = SandboxModeDenial::parse(details)?;
    let notice = serde_json::to_value(denial.notice()).ok()?;
    error.insert("message".to_owned(), Value::String(denial.message()));
    error.insert("data".to_owned(), notice);
    Some(denial)
}
