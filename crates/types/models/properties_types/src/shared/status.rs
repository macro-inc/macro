//! Shared semantic categories for status-type properties.

use serde::{Deserialize, Serialize};
use strum::{AsRefStr, EnumString};
use utoipa::ToSchema;

/// The stable semantic group of a status, independent of its label or option ID.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, EnumString, AsRefStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum StatusCategory {
    Backlog,
    Unstarted,
    Started,
    InReview,
    Completed,
    Canceled,
}

impl StatusCategory {
    /// Whether the category represents a successfully finished task.
    pub const fn is_completed(self) -> bool {
        matches!(self, Self::Completed)
    }

    /// Whether the category represents a terminal task.
    pub const fn is_closed(self) -> bool {
        matches!(self, Self::Completed | Self::Canceled)
    }

    /// Whether the category represents work in progress.
    pub const fn is_active_work(self) -> bool {
        matches!(self, Self::Started | Self::InReview)
    }

    /// Whether the status is neither completed nor canceled.
    pub const fn is_unresolved(self) -> bool {
        !self.is_closed()
    }
}

/// Client-facing metadata for a status option, independent of its option identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatusOptionMetadata {
    /// Stable semantic category.
    pub category: StatusCategory,
}

impl StatusOptionMetadata {
    /// Decode stored category metadata without inferring it from a label or option ID.
    pub fn from_stored_category(category: Option<&str>) -> Option<Self> {
        Some(Self {
            category: category?.parse().ok()?,
        })
    }
}
