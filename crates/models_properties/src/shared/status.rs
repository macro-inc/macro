//! Shared status category and lifecycle for selectable properties.

use serde::{Deserialize, Serialize};
use strum::{AsRefStr, EnumString};
use utoipa::ToSchema;
use uuid::Uuid;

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

/// Whether a status remains available for new selections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatusLifecycle {
    Active,
    /// The option no longer accepts new selections while replacement progresses.
    Retiring,
    Retired,
}

/// Client-facing metadata for a status option, independent of its option identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatusOptionMetadata {
    /// Stable semantic category.
    pub category: StatusCategory,
    /// Whether the option accepts new selections.
    pub lifecycle: StatusLifecycle,
}

impl StatusOptionMetadata {
    /// Decode stored category metadata without inferring it from a label or option ID.
    pub fn from_stored_category(category: Option<&str>) -> Option<Self> {
        Some(Self {
            category: category?.parse().ok()?,
            lifecycle: StatusLifecycle::Active,
        })
    }
}

/// Effective metadata for an identified status in an authorized catalog.
/// An unknown ID has no metadata; callers retain its original ID instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveStatus {
    /// The exact selected option ID.
    pub id: Uuid,
    /// Stable semantic category.
    pub category: StatusCategory,
    /// Active or retired lifecycle.
    pub lifecycle: StatusLifecycle,
    /// Whether this status is shown for new selections.
    pub status_visible: bool,
    /// Whether its entire category is enabled for new selections.
    pub category_visible: bool,
    /// Whether the status accepts new selections.
    pub is_selectable: bool,
    /// Whether the status has a system option ID.
    pub is_builtin: bool,
}

impl EffectiveStatus {
    /// Build metadata without confusing retained hidden selections with selectable options.
    pub fn new(
        id: Uuid,
        category: StatusCategory,
        lifecycle: StatusLifecycle,
        status_visible: bool,
        category_visible: bool,
        is_builtin: bool,
    ) -> Self {
        Self {
            id,
            category,
            lifecycle,
            status_visible,
            category_visible,
            is_selectable: lifecycle == StatusLifecycle::Active
                && status_visible
                && category_visible,
            is_builtin,
        }
    }
}
