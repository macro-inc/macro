//! The `mail` area: agent teammates' mailboxes, run by email_service.
//!
//! A stub until the area lands: its one command, `status`, is answered
//! [`AdminError::NotYet`](crate::domain::AdminError::NotYet). Replace the
//! enums with the area's commands and outcomes (or re-export the owning
//! crate's), add its port in `domain/ports.rs` and its handler in
//! `outbound/`.

use serde::{Deserialize, Serialize};

/// One `mail` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(tag = "command", rename_all = "camelCase", deny_unknown_fields)]
#[strum_discriminants(
    name(MailCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum MailCommand {
    /// The area's state.
    Status,
}

/// What a [`MailCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum MailOutcome {
    /// The area's state.
    Status,
}

impl MailCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> MailCommandKind {
        MailCommandKind::from(self)
    }

    /// The id it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Status => None,
        }
    }
}
