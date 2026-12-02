//! What a broadcast is, who may send one, and what a teammate receives.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The longest text a broadcast may carry, in characters.
pub const MAX_TEXT_CHARS: usize = 4000;

/// The most values one target filter may list.
pub const MAX_TARGET_VALUES: usize = 1000;

/// What a broadcast asks of every teammate it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastKind {
    /// Text the teammate must read now and act on.
    Notice,
    /// End running work and computer use now, and take no new work. Stands
    /// until a newer resume matches the teammate.
    Stop,
    /// Lift a stop.
    Resume,
}

impl BroadcastKind {
    /// The name stored and sent on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Notice => "notice",
            Self::Stop => "stop",
            Self::Resume => "resume",
        }
    }

    /// The kind a stored name names.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "notice" => Some(Self::Notice),
            "stop" => Some(Self::Stop),
            "resume" => Some(Self::Resume),
            _ => None,
        }
    }
}

/// Which teammates a broadcast reaches. A filter left out matches every
/// value; filters combine with AND. The environment is not a filter: each
/// environment has its own harness and database, so a broadcast is sent to
/// the environment it is for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Targets {
    /// Teams whose teammates it reaches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teams: Option<Vec<Uuid>>,
    /// Release channels; a computer with none follows the default channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<String>>,
    /// Teammate runtime versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_versions: Option<Vec<String>>,
}

/// Where a broadcast came from: the commit on main that added its file to
/// `teammates/broadcasts/`, the pull request that merged it, and who wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    /// The full commit SHA.
    pub commit: String,
    pub pr: Option<u32>,
    /// The commit author's GitHub login.
    pub author: String,
}

/// A broadcast as CI sends it from its file in `teammates/broadcasts/`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBroadcast {
    /// The file's name without `.md`, `<NNNN>-<slug>`: the same message is
    /// sent once, however often CI sends it.
    pub id: String,
    pub kind: BroadcastKind,
    /// Required for a notice; optional context for a stop or resume.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub targets: Targets,
    pub source: Source,
}

/// What a broadcast says, as hashed: the same id must always say the same.
#[derive(Serialize)]
struct Content<'a> {
    kind: BroadcastKind,
    text: &'a str,
    targets: &'a Targets,
}

impl NewBroadcast {
    /// Why the broadcast can't be sent, if it can't.
    pub fn invalid(&self) -> Option<&'static str> {
        if !valid_id(&self.id) {
            return Some(
                "id must be <NNNN>-<slug>: four digits, a dash, lowercase letters, digits and dashes",
            );
        }

        if !(self.source.commit.len() == 40
            && self
                .source
                .commit
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit()))
        {
            return Some("source.commit must be a full commit SHA");
        }

        if self.source.author.trim().is_empty() {
            return Some("source.author is required");
        }

        if self.text.chars().count() > MAX_TEXT_CHARS {
            return Some("text is longer than 4000 characters");
        }

        if self.kind == BroadcastKind::Notice && self.text.trim().is_empty() {
            return Some("a notice needs text");
        }

        let lengths = [
            self.targets.teams.as_ref().map(Vec::len),
            self.targets.channels.as_ref().map(Vec::len),
            self.targets.runtime_versions.as_ref().map(Vec::len),
        ];
        if lengths.contains(&Some(0)) {
            return Some("a target filter that is given must list at least one value");
        }
        if lengths
            .into_iter()
            .flatten()
            .any(|length| length > MAX_TARGET_VALUES)
        {
            return Some("a target filter lists more than 1000 values");
        }

        None
    }

    /// SHA-256 of what it says (kind, text, targets), for the audit and to
    /// tell a resend from a different message under the same id. Fields
    /// serialize in declaration order, so the same content always hashes the
    /// same; where it came from is not part of it.
    pub fn content_sha256(&self) -> [u8; 32] {
        let content = Content {
            kind: self.kind,
            text: &self.text,
            targets: &self.targets,
        };
        let json = serde_json::to_vec(&content).unwrap_or_default();
        Sha256::digest(json).into()
    }
}

/// `<NNNN>-<slug>`: four digits, a dash, then lowercase letters, digits and
/// dashes, at most 80 characters.
fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() > 5
        && bytes.len() <= 80
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..]
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

/// A broadcast as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Broadcast {
    pub id: Uuid,
    /// Its place in the order every teammate applies broadcasts in.
    pub seq: i64,
    pub kind: BroadcastKind,
    pub text: String,
    pub targets: Targets,
    /// The message's id, its file's name.
    pub message_id: String,
    pub source: Source,
    /// Lowercase hex.
    pub content_sha256: String,
    pub sent_at: DateTime<Utc>,
}

/// A broadcast sent, with how many teammates got a delivery when it was
/// sent. `replayed` when CI sent the same message again: nothing new was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub broadcast: Broadcast,
    pub deliveries: u64,
    pub replayed: bool,
}

/// The stop or resume standing for a teammate now: whether it is stopped,
/// whatever deliveries it has seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    pub kind: BroadcastKind,
    pub seq: i64,
}

/// What a teammate's pull returns: its unacknowledged deliveries, oldest
/// first, and its standing stop or resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub deliveries: Vec<Delivery>,
    pub standing: Option<Standing>,
}

/// One broadcast as a teammate pulls it. `id` is the broadcast's, the same
/// on every delivery, so the teammate dedupes by it, and acks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub id: Uuid,
    pub seq: i64,
    pub kind: BroadcastKind,
    pub text: String,
    pub sent_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
}

/// A broadcast one teammate received, for its owner's Activity: what it was
/// and when it was read. `seq` is the cursor: the next page is
/// `before_seq = seq` of the last entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Received {
    pub broadcast_id: Uuid,
    pub seq: i64,
    pub kind: BroadcastKind,
    pub text: String,
    pub sent_at: DateTime<Utc>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub acked_at: Option<DateTime<Utc>>,
}

/// One teammate's receipt of a broadcast, for the audit. The id is the
/// telemetry id (`agent_credentials::telemetry_id`), never the email-bearing
/// user id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub agent: String,
    pub delivered_at: Option<DateTime<Utc>>,
    pub acked_at: Option<DateTime<Utc>>,
}

/// A broadcast and who has it: matched, delivered and acked counts, and
/// each teammate's receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub broadcast: Broadcast,
    pub matched: u64,
    pub delivered: u64,
    pub acked: u64,
    pub receipts: Vec<Receipt>,
}

/// Why a broadcast operation failed.
#[derive(Debug, thiserror::Error)]
pub enum BroadcastError {
    /// A message with the same id but different content was already sent.
    #[error("broadcast {0} was already sent with different content")]
    Conflict(String),
    /// The broadcast is malformed.
    #[error("invalid broadcast: {0}")]
    Invalid(&'static str),
    /// Storage failed.
    #[error("broadcast storage failed: {0:?}")]
    Storage(rootcause::Report),
}

#[cfg(test)]
mod test;
