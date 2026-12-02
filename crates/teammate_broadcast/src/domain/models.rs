//! What a broadcast is, who may send one, and what a teammate receives.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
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

/// A broadcast as a staff member asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewBroadcast {
    pub kind: BroadcastKind,
    /// Required for a notice; optional context for a stop or resume.
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub targets: Targets,
}

impl NewBroadcast {
    /// Why the broadcast can't be sent, if it can't.
    pub fn invalid(&self) -> Option<&'static str> {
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

    /// SHA-256 of the broadcast as sent: its JSON, which serializes its
    /// fields in declaration order, so the same broadcast always hashes the
    /// same.
    pub fn content_sha256(&self) -> [u8; 32] {
        let json = serde_json::to_vec(self).unwrap_or_default();
        Sha256::digest(json).into()
    }
}

/// The staff members allowed to send broadcasts: the service's required
/// configuration, a comma-separated list of Macro user ids
/// (`macro|name@macro.com`). Each must be Macro staff, and the list can't
/// be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Senders(Vec<MacroUserIdStr<'static>>);

/// Why a sender list was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SendersError {
    #[error("the broadcast sender list is empty")]
    Empty,
    #[error("a broadcast sender is not a Macro user id: {0}")]
    NotAUserId(String),
    #[error("a broadcast sender is not Macro staff: {0}")]
    NotStaff(String),
}

impl Senders {
    /// Parses `macro|a@macro.com,macro|b@macro.com`.
    pub fn parse(list: &str) -> Result<Self, SendersError> {
        let senders = list
            .split(',')
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(|id| {
                let user = MacroUserIdStr::try_from(id.to_owned())
                    .map_err(|_| SendersError::NotAUserId(id.to_owned()))?;
                if user.is_macro_staff() {
                    Ok(user)
                } else {
                    Err(SendersError::NotStaff(id.to_owned()))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        if senders.is_empty() {
            return Err(SendersError::Empty);
        }
        Ok(Self(senders))
    }

    /// Whether `user` may send broadcasts.
    pub fn allows(&self, user: &MacroUserIdStr<'_>) -> bool {
        self.0.iter().any(|sender| sender.as_ref() == user.as_ref())
    }
}

impl<'de> Deserialize<'de> for Senders {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let list = String::deserialize(deserializer)?;
        Self::parse(&list).map_err(serde::de::Error::custom)
    }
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
    pub sent_by: String,
    /// Lowercase hex.
    pub content_sha256: String,
    pub sent_at: DateTime<Utc>,
}

/// A broadcast sent, with how many teammates matched it then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub broadcast: Broadcast,
    pub matched: u64,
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
    /// The caller is not on the sender list.
    #[error("not allowed to send broadcasts")]
    NotAllowed,
    /// The broadcast is malformed.
    #[error("invalid broadcast: {0}")]
    Invalid(&'static str),
    /// Storage failed.
    #[error("broadcast storage failed: {0:?}")]
    Storage(rootcause::Report),
}

#[cfg(test)]
mod test;
