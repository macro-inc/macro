//! [`AdminError`]: why a command was not done, the same for every area.

use serde::{Deserialize, Serialize};

/// Why an [`AdminCommand`](crate::domain::AdminCommand) was not done.
/// Messages name ids, versions and counts, never what a request carried.
#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error, strum::IntoStaticStr,
)]
#[serde(
    tag = "error",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[strum(serialize_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum AdminError {
    /// The caller did not present the operator key.
    #[error("not an operator: present the teammates operator key")]
    Unauthorized,
    /// The command is malformed or unconfirmed.
    #[error("{message}")]
    Invalid {
        /// What is wrong with it.
        message: String,
    },
    /// What it names does not exist.
    #[error("{message}")]
    NotFound {
        /// What is missing.
        message: String,
    },
    /// What it was decided from changed since: read again and retry.
    #[error("{message}")]
    Conflict {
        /// What it is now.
        message: String,
    },
    /// Something holds what it acts on for now, such as a runtime update
    /// holding a computer: nothing changed, retry shortly.
    #[error("{message}")]
    Busy {
        /// What holds it.
        message: String,
    },
    /// It is well formed but not allowed, such as a version that is no
    /// release.
    #[error("{message}")]
    Refused {
        /// Why.
        message: String,
    },
    /// This service does not serve the command's area.
    #[error("{message}")]
    Unavailable {
        /// What is not served.
        message: String,
    },
    /// A service the command needs failed.
    #[error("{message}")]
    Upstream {
        /// Which.
        message: String,
    },
    /// The command's area is not built yet.
    #[error("the {area} area is not built yet")]
    NotYet {
        /// The area.
        area: String,
    },
    /// Storage or the service failed; its logs say why.
    #[error("the control plane failed")]
    Internal,
}

impl AdminError {
    /// Its kind, for spans.
    pub fn kind(&self) -> &'static str {
        self.into()
    }
}
