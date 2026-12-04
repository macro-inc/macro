//! The `hosts` area: firecracker hosts: registration, admission and overcommit.
//!
//! A stub until the area lands: its one command, `status`, is answered
//! [`AdminError::NotYet`](crate::domain::AdminError::NotYet). Replace the
//! enums with the area's commands and outcomes (or re-export the owning
//! crate's), add its port in `domain/ports.rs` and its handler in
//! `outbound/`.

use serde::{Deserialize, Serialize};

/// One `hosts` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(tag = "command", rename_all = "camelCase", deny_unknown_fields)]
#[strum_discriminants(
    name(HostsCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum HostsCommand {
    /// The area's state.
    Status,
}

/// What a [`HostsCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum HostsOutcome {
    /// The area's state.
    Status,
}

impl HostsCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> HostsCommandKind {
        HostsCommandKind::from(self)
    }

    /// The id it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Status => None,
        }
    }
}
