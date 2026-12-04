//! [`AdminCommand`] and [`AdminOutcome`]: one variant per area, each the
//! area's own command or outcome. Serialized flat: the area's tag `area`
//! next to the area command's own tag `command` (or `outcome`) and fields,
//! as in `{"area": "runtime", "command": "desired"}`.

use hosted_runtimes::domain::runtime_admin::{RuntimeCommand, RuntimeOutcome};
use serde::{Deserialize, Serialize};

/// One operator command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(tag = "area", rename_all = "camelCase")]
#[strum_discriminants(
    name(AdminCommandKind),
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum AdminCommand {
    /// The desired teammate runtime, and one computer's update.
    Runtime(RuntimeCommand),
}

/// What an [`AdminCommand`] did, in the same area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "area", rename_all = "camelCase")]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub enum AdminOutcome {
    /// A runtime command's outcome.
    Runtime(RuntimeOutcome),
}

impl AdminCommand {
    /// Its area.
    pub fn area(&self) -> AdminCommandKind {
        AdminCommandKind::from(self)
    }

    /// Its command within the area, for spans.
    pub fn command(&self) -> &'static str {
        match self {
            Self::Runtime(command) => command.kind().into(),
        }
    }

    /// The id or version it acts on, for spans.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::Runtime(command) => command.target(),
        }
    }
}
