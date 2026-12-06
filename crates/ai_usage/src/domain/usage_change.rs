//! That an account's AI usage position moved: a wake-up for whoever shows it
//! live. It never carries numbers; each reader recomputes its own position.

use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

/// Whose position a change moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scope", content = "account", rename_all = "snake_case")]
pub enum UsageChange {
    /// One seat's usage changed (a counted row landed, a plan changed). Its
    /// own position moved, and through shared credits possibly its payer's
    /// other seats.
    Seat(MacroUserIdStr<'static>),
    /// A payer's shared position changed (credits, settlement, settings,
    /// period): every seat billed to it moved.
    Payer(MacroUserIdStr<'static>),
}

impl UsageChange {
    /// The account the change names.
    pub fn account(&self) -> &MacroUserIdStr<'static> {
        match self {
            Self::Seat(account) | Self::Payer(account) => account,
        }
    }

    /// `seat` or `payer`, for telemetry.
    pub fn scope(&self) -> &'static str {
        match self {
            Self::Seat(_) => "seat",
            Self::Payer(_) => "payer",
        }
    }
}
