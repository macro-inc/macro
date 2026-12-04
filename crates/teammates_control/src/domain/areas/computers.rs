//! The `computers` area: one computer: show, move, retry, redeliver, wake, clear a hold.
//!
//! A stub until the area lands: its one command, `status`, is answered
//! [`AdminError::NotYet`](crate::domain::AdminError::NotYet). Replace the
//! enums with the area's commands and outcomes (or re-export the owning
//! crate's), add its port in `domain/ports.rs` and its handler in
//! `outbound/`.

use serde::{Deserialize, Serialize};

/// One `computers` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(tag = "command", rename_all = "camelCase", deny_unknown_fields)]
#[strum_discriminants(
    name(ComputersCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum ComputersCommand {
    /// The area's state.
    Status,
}

/// What a [`ComputersCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum ComputersOutcome {
    /// The area's state.
    Status,
}

impl ComputersCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> ComputersCommandKind {
        ComputersCommandKind::from(self)
    }

    /// The id it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Status => None,
        }
    }
}
