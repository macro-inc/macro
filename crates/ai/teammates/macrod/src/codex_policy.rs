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

use serde_json::Value;
use {
    agent_runtime_protocol_core::turn::FailureNotice,
    agent_runtime_protocol_core::turn::FailureNoticeKind,
};

#[cfg(test)]
mod test;

/// JSON-RPC's internal error, which codex-acp answers every Codex failure with.
const INTERNAL_ERROR: i64 = -32603;

/// A Codex sandbox mode, as Codex's constraint error spells it (its `Debug`
/// form of `SandboxModeRequirement`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString)]
pub(crate) enum CodexSandboxMode {
    ReadOnly,
    WorkspaceWrite,
    DangerFullAccess,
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

/// The part of the host policy that refused the mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PolicyRestriction {
    /// `allowed_sandbox_modes`: the modes it allows, in Codex's order.
    AllowedModes(Vec<CodexSandboxMode>),
    /// File-read denials, which only a confined mode can enforce. Codex
    /// checks them after the allowed modes and writes a fixed
    /// `[read-only, workspace-write]`, which is not the policy's allowed set.
    FileReadDenials,
}

/// The way out of a refused unconfined mode: never a looser policy.
const START_IN_ALLOWED_MODE: &str = " Start the agent in a mode the policy allows.";

/// The fixed allowed set of Codex's file-read denial check.
const FILE_READ_DENIAL_SET: &str = "read-only, workspace-write";

/// Codex refused a sandbox mode because its host policy does not allow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SandboxModeDenial {
    /// The mode the session asked for.
    pub(crate) requested: CodexSandboxMode,
    /// What refused it.
    pub(crate) restriction: PolicyRestriction,
}

impl SandboxModeDenial {
    /// Read Codex's constraint message, e.g. ``invalid value for
    /// `sandbox_mode`: `WorkspaceWrite` is not in the allowed set [ReadOnly,
    /// DangerFullAccess] (set by …)``, possibly behind a context prefix, or
    /// the file-read denial check's ``… is not in the allowed set
    /// [read-only, workspace-write] (set by …)``. `None` for any other text,
    /// or a mode name this version does not know.
    pub(crate) fn parse(details: &str) -> Option<Self> {
        let (_, requested, allowed) = lazy_regex::regex_captures!(
            r"(?:^|: )invalid value for `sandbox_mode`: `([A-Za-z]+)` is not in the allowed set \[((?:[A-Za-z]+, )*[A-Za-z]+|read-only, workspace-write)?\] \(set by .+\)$",
            details
        )?;
        let restriction = match allowed {
            FILE_READ_DENIAL_SET => PolicyRestriction::FileReadDenials,
            "" => PolicyRestriction::AllowedModes(Vec::new()),
            names => PolicyRestriction::AllowedModes(
                names
                    .split(", ")
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .ok()?,
            ),
        };
        Some(Self {
            requested: requested.parse().ok()?,
            restriction,
        })
    }

    fn message(&self) -> String {
        let requested = self.requested.policy_name();
        match self.restriction {
            PolicyRestriction::AllowedModes(_) => {
                format!("Codex's sandbox policy on this machine does not allow {requested}")
            }
            PolicyRestriction::FileReadDenials => {
                format!("Codex's file-read policy on this machine does not allow {requested}")
            }
        }
    }

    fn notice(&self) -> FailureNotice {
        let requested = self.requested.policy_name();
        let cause = match &self.restriction {
            PolicyRestriction::AllowedModes(allowed) => {
                let allowed = if allowed.is_empty() {
                    "none".to_owned()
                } else {
                    allowed
                        .iter()
                        .map(|mode| mode.policy_name())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                // Never ask for a policy to be loosened to an unconfined
                // mode: the way out is a mode the policy already allows.
                if self.requested.is_unconfined() {
                    format!(
                        "The session's mode needs {requested}, which this machine's Codex \
                         policy does not allow.{START_IN_ALLOWED_MODE} \
                         The policy allows only: {allowed}."
                    )
                } else {
                    format!(
                        "Ask whoever manages this machine's Codex policy to allow {requested}. \
                         The policy allows only: {allowed}."
                    )
                }
            }
            PolicyRestriction::FileReadDenials => format!(
                "The session's mode needs {requested}, but this machine's Codex policy \
                 restricts which files Codex may read, which only read-only or \
                 workspace-write can enforce.{START_IN_ALLOWED_MODE}"
            ),
        };
        FailureNotice {
            kind: FailureNoticeKind::SandboxModeNotAllowed,
            title: "Codex's policy on this machine blocked this session".to_owned(),
            body: format!(
                "{cause} Codex refused before any model call, so trying again fails the \
                 same way until the mode or the policy changes."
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
    let notice = serde_json::to_value(denial.notice())
        .inspect_err(|error| tracing::warn!(error = %error, "could not encode a sandbox notice"))
        .ok()?;
    error.insert("message".to_owned(), Value::String(denial.message()));
    error.insert("data".to_owned(), notice);
    Some(denial)
}
