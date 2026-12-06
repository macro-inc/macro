//! The catalog: every server-side event an agent teammate's computer hears
//! about. Payloads carry ids, never content; the guest reads content through
//! the SDK under its own access.
//!
//! Ids are plain strings and UUIDs, not the producers' newtypes: producers
//! depend on this crate, so it can't depend on them.

#[cfg(test)]
mod test;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::policy::{Coalesce, EventPolicy, STANDARD_RETENTION};

/// One event in an agent teammate's log, as `{"kind": ..., "payload": ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, strum::IntoStaticStr)]
#[serde(tag = "kind", content = "payload")]
pub enum TeammateEvent {
    /// A message the agent must hear about: in a direct message or a thread
    /// it is in, or one that mentions it.
    #[serde(rename = "message.posted")]
    #[strum(serialize = "message.posted")]
    MessagePosted(MessagePosted),
    /// Mail arrived in the agent's mailbox.
    #[serde(rename = "mail.received")]
    #[strum(serialize = "mail.received")]
    MailReceived(MailReceived),
    /// A person took control of the agent's computer.
    #[serde(rename = "computer.control_taken")]
    #[strum(serialize = "computer.control_taken")]
    ComputerControlTaken(ComputerControl),
    /// The person who took control handed the computer back.
    #[serde(rename = "computer.control_returned")]
    #[strum(serialize = "computer.control_returned")]
    ComputerControlReturned(ComputerControl),
    /// The agent's payer, out of AI credits when its work was refused, can
    /// spend again.
    #[serde(rename = "usage.restored")]
    #[strum(serialize = "usage.restored")]
    UsageRestored(UsageRestored),
    /// The agent left too many events unacked, so later ones were dropped:
    /// resync every kind from its source of truth (chat history, mail).
    /// Written only by the log itself.
    #[serde(rename = "events.overflowed")]
    #[strum(serialize = "events.overflowed")]
    EventsOverflowed(EventsOverflowed),
}

/// `message.posted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessagePosted {
    /// The channel it was posted in.
    pub channel_id: Uuid,
    /// The message.
    pub message_id: Uuid,
}

/// `mail.received`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MailReceived {
    /// The mail provider's id of the agent's mailbox.
    pub provider_mailbox_id: String,
    /// The mail provider's id of the message.
    pub message_id: String,
}

/// `computer.control_taken` and `computer.control_returned`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComputerControl {
    /// The drive: one person's control of the computer, from take to return.
    pub drive_id: String,
}

/// `usage.restored`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageRestored {
    /// The credit pause that closed.
    pub pause_id: Uuid,
}

/// `events.overflowed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventsOverflowed {
    /// The seq of the first event that was dropped.
    pub from_seq: u64,
}

impl TeammateEvent {
    /// The dotted kind, as stored and sent.
    pub fn kind(&self) -> &'static str {
        self.into()
    }

    /// Whether it wakes the computer, how it coalesces, how long it is kept.
    pub fn policy(&self) -> EventPolicy {
        match self {
            // Each message and each mail is a turn input of its own.
            Self::MessagePosted(_) | Self::MailReceived(_) => EventPolicy {
                wakes: true,
                coalesce: Coalesce::Never,
                retention: STANDARD_RETENTION,
            },
            // The computer is in use; only a drive's latest phase matters.
            Self::ComputerControlTaken(control) | Self::ComputerControlReturned(control) => {
                EventPolicy {
                    wakes: false,
                    coalesce: Coalesce::Latest(format!("computer.control:{}", control.drive_id)),
                    retention: STANDARD_RETENTION,
                }
            }
            // The agent only needs to know it can spend again.
            Self::UsageRestored(_) => EventPolicy {
                wakes: true,
                coalesce: Coalesce::Latest("usage.restored".to_owned()),
                retention: STANDARD_RETENTION,
            },
            Self::EventsOverflowed(_) => EventPolicy {
                wakes: true,
                coalesce: Coalesce::Latest("events.overflowed".to_owned()),
                retention: STANDARD_RETENTION,
            },
        }
    }
}
