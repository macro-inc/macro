//! Pure adopted-session domain records, registration types, and idempotent
//! matching/merging rules.
//!
//! Persistence and async tailing/steering live in `macrod_cli::adopted`.

use std::path::PathBuf;

use agent_session_id::AgentSessionId;
use serde::{Deserialize, Serialize};

use crate::domain::{
    AdoptedSessionId, HarnessKind, NativeSessionId, SteeringTarget, TerminalAddress,
};

/// Current on-disk adopted-session record schema version.
pub const RECORD_VERSION: u32 = 1;

/// Durable identity and steering metadata for one adopted local session.
///
/// No prompts or credentials are stored here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptedRecord {
    pub version: u32,
    pub acp_session_id: AdoptedSessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macro_session_id: Option<AgentSessionId>,
    pub harness_kind: HarnessKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_session_id: Option<NativeSessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_path: Option<PathBuf>,
    pub cwd: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub steering: SteeringTarget,
    pub started_at: u64,
}

impl AdoptedRecord {
    /// Whether this record matches `(kind, native_id)`.
    #[must_use]
    pub fn matches_native(&self, kind: HarnessKind, native_id: &NativeSessionId) -> bool {
        self.harness_kind == kind && self.native_session_id.as_ref() == Some(native_id)
    }

    /// Whether this record is bound to `terminal`.
    #[must_use]
    pub fn matches_terminal(&self, terminal: &TerminalAddress) -> bool {
        self.steering.terminal_address() == Some(terminal)
    }
}

/// Parameters for adopting an existing local coding-agent session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptRegistration {
    pub harness_kind: HarnessKind,
    pub native_session_id: Option<NativeSessionId>,
    pub transcript_path: Option<PathBuf>,
    pub cwd: PathBuf,
    pub title: Option<String>,
    pub steering: SteeringTarget,
}

/// Result of an idempotent adoption registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedRegistrationResult {
    pub record: AdoptedRecord,
    pub already_existed: bool,
}

/// Merge newly discovered fields from `incoming` into an `existing` adopted
/// record without downgrading bidirectional steering or clobbering existing
/// metadata. Returns `true` if `existing` changed.
pub fn merge_registration(existing: &mut AdoptedRecord, incoming: AdoptRegistration) -> bool {
    let mut changed = false;
    if existing.transcript_path.is_none() && incoming.transcript_path.is_some() {
        existing.transcript_path = incoming.transcript_path;
        changed = true;
    }
    if existing.title.is_none() && incoming.title.is_some() {
        existing.title = incoming.title;
        changed = true;
    }
    if !existing.steering.is_bidirectional() && incoming.steering.is_bidirectional() {
        existing.steering = incoming.steering;
        changed = true;
    }
    changed
}
