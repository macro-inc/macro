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
}

/// A stored kind name that is not one.
#[derive(Debug, thiserror::Error)]
#[error("unknown broadcast kind {0}")]
pub struct UnknownKind(String);

impl std::str::FromStr for BroadcastKind {
    type Err = UnknownKind;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "notice" => Ok(Self::Notice),
            "stop" => Ok(Self::Stop),
            "resume" => Ok(Self::Resume),
            _ => Err(UnknownKind(name.to_owned())),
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
    /// The pull request that merged it, when there is one.
    pub pr: Option<u32>,
    /// The commit author's GitHub login.
    pub author: String,
}

/// A broadcast as CI sends it from its file in `teammates/broadcasts/`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBroadcast {
    /// The file's name without `.md`: the same message is sent once,
    /// however often CI sends it.
    pub id: MessageId,
    /// What it asks of the teammates it reaches.
    pub kind: BroadcastKind,
    /// Required for a notice; optional context for a stop or resume.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    /// Which teammates it reaches; none given means all.
    pub targets: Targets,
    /// The commit that added its file.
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
    pub fn content_sha256(&self) -> Result<[u8; 32], serde_json::Error> {
        let content = Content {
            kind: self.kind,
            text: &self.text,
            targets: &self.targets,
        };
        Ok(Sha256::digest(serde_json::to_vec(&content)?).into())
    }
}

/// A broadcast message's id, its file's name: `<NNNN>-<slug>`, four digits,
/// a dash, then lowercase letters, digits and dashes, at most 80 characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MessageId(String);

/// An id that is not `<NNNN>-<slug>`.
#[derive(Debug, thiserror::Error)]
#[error(
    "a broadcast id must be <NNNN>-<slug>: four digits, a dash, lowercase letters, digits and dashes"
)]
pub struct InvalidMessageId;

impl TryFrom<String> for MessageId {
    type Error = InvalidMessageId;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        if valid_id(&id) {
            Ok(Self(id))
        } else {
            Err(InvalidMessageId)
        }
    }
}

impl From<MessageId> for String {
    fn from(id: MessageId) -> Self {
        id.0
    }
}

impl MessageId {
    /// The id as stored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for MessageId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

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
    /// The broadcast's own id, which teammates ack.
    pub id: Uuid,
    /// Its place in the order every teammate applies broadcasts in.
    pub seq: i64,
    /// What it asks of the teammates it reaches.
    pub kind: BroadcastKind,
    /// The text the teammates read.
    pub text: String,
    /// Which teammates it reached.
    pub targets: Targets,
    /// The message's id, its file's name.
    pub message_id: MessageId,
    /// The commit that added its file.
    pub source: Source,
    /// Lowercase hex.
    pub content_sha256: String,
    /// When it was stored.
    pub sent_at: DateTime<Utc>,
}

/// A broadcast sent, with how many teammates got a delivery when it was
/// sent. `replayed` when CI sent the same message again: nothing new was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    /// The broadcast.
    pub broadcast: Broadcast,
    /// How many teammates got a delivery of it when it was sent.
    pub deliveries: u64,
    /// Whether it had been sent before with the same content.
    pub replayed: bool,
}

/// The stop or resume standing for a teammate now: whether it is stopped,
/// whatever deliveries it has seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    /// A stop or a resume.
    pub kind: BroadcastKind,
    /// Its place in the order of broadcasts.
    pub seq: i64,
}

/// What a teammate's pull returns: its unacknowledged deliveries, oldest
/// first, and its standing stop or resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    /// Its unacknowledged deliveries, oldest first.
    pub deliveries: Vec<Delivery>,
    /// The stop or resume that matches it now, if any ever did.
    pub standing: Option<Standing>,
}

/// One broadcast as a teammate pulls it. `id` is the broadcast's, the same
/// on every delivery, so the teammate dedupes by it, and acks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    /// The broadcast's id, which the teammate acks.
    pub id: Uuid,
    /// Its place in the order of broadcasts.
    pub seq: i64,
    /// What it asks of the teammate.
    pub kind: BroadcastKind,
    /// The text the teammate reads.
    pub text: String,
    /// When it was sent.
    pub sent_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// The span that sent it, so the teammate's handling joins its trace.
    pub traceparent: Option<String>,
}

/// A broadcast one teammate received, for its owner's Activity: what it was
/// and when it was read. `seq` is the cursor: the next page is
/// `before_seq = seq` of the last entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Received {
    /// The broadcast's id.
    pub broadcast_id: Uuid,
    /// Its place in the order of broadcasts, the page cursor.
    pub seq: i64,
    /// What it asked of the teammate.
    pub kind: BroadcastKind,
    /// Its text.
    pub text: String,
    /// When it was sent.
    pub sent_at: DateTime<Utc>,
    /// When the teammate first pulled it.
    pub delivered_at: Option<DateTime<Utc>>,
    /// When the teammate said it handled it.
    pub acked_at: Option<DateTime<Utc>>,
}

/// One teammate's receipt of a broadcast, for the audit. The id is the
/// telemetry id (`agent_credentials::telemetry_id`), never the email-bearing
/// user id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    /// The teammate's telemetry id.
    pub agent: String,
    /// When it first pulled the broadcast.
    pub delivered_at: Option<DateTime<Utc>>,
    /// When it said it handled it.
    pub acked_at: Option<DateTime<Utc>>,
}

/// A broadcast and who has it: matched, delivered and acked counts, and
/// each teammate's receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The broadcast.
    pub broadcast: Broadcast,
    /// How many teammates got a delivery.
    pub matched: usize,
    /// How many pulled it.
    pub delivered: usize,
    /// How many acknowledged it.
    pub acked: usize,
    /// Each teammate's receipt.
    pub receipts: Vec<Receipt>,
}

/// Why a broadcast operation failed.
#[derive(Debug, thiserror::Error)]
pub enum BroadcastError {
    /// A message with the same id but different content was already sent.
    #[error("broadcast {0} was already sent with different content")]
    Conflict(MessageId),
    /// The broadcast is malformed.
    #[error("invalid broadcast: {0}")]
    Invalid(&'static str),
    /// Storage failed.
    #[error("broadcast storage failed: {0:?}")]
    Storage(rootcause::Report),
    /// Its content could not be encoded to hash it.
    #[error("could not encode a broadcast: {0}")]
    Encode(#[from] serde_json::Error),
}

#[cfg(test)]
mod test;
