//! Shared task-status categories, builtin identities, and effective read metadata.

use serde::{Deserialize, Serialize};
use strum::{AsRefStr, EnumString};
use utoipa::ToSchema;
use uuid::Uuid;

/// The stable semantic group of a task status, independent of its label or option ID.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, EnumString, AsRefStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum TaskStatusCategory {
    Backlog,
    Unstarted,
    Started,
    InReview,
    Completed,
    Canceled,
}

impl TaskStatusCategory {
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

    /// Whether the task is neither completed nor canceled.
    pub const fn is_unresolved(self) -> bool {
        !self.is_closed()
    }
}

/// Whether a status remains available for new selections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatusLifecycle {
    Active,
    Retired,
}

/// Stable system task-status identities, independent of rollout availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinTaskStatus {
    Backlog,
    NotStarted,
    InProgress,
    InReview,
    Completed,
    Canceled,
}

impl BuiltinTaskStatus {
    /// ID of the system Status property definition.
    pub const DEFINITION_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0000_000000000002);
    /// System Backlog option ID.
    pub const BACKLOG_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000006);
    /// System Not Started option ID.
    pub const NOT_STARTED_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000001);
    /// System In Progress option ID.
    pub const IN_PROGRESS_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000002);
    /// System In Review option ID.
    pub const IN_REVIEW_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000003);
    /// System Completed option ID.
    pub const COMPLETED_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000004);
    /// System Canceled option ID.
    pub const CANCELED_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000005);

    /// Return the existing option ID.
    pub const fn uuid(self) -> Uuid {
        match self {
            Self::Backlog => Self::BACKLOG_UUID,
            Self::NotStarted => Self::NOT_STARTED_UUID,
            Self::InProgress => Self::IN_PROGRESS_UUID,
            Self::InReview => Self::IN_REVIEW_UUID,
            Self::Completed => Self::COMPLETED_UUID,
            Self::Canceled => Self::CANCELED_UUID,
        }
    }

    /// Return the canonical system label.
    pub const fn display_value(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::NotStarted => "Not Started",
            Self::InProgress => "In Progress",
            Self::InReview => "In Review",
            Self::Completed => "Completed",
            Self::Canceled => "Canceled",
        }
    }

    /// Return the semantic category without relying on the label.
    pub const fn category(self) -> TaskStatusCategory {
        match self {
            Self::Backlog => TaskStatusCategory::Backlog,
            Self::NotStarted => TaskStatusCategory::Unstarted,
            Self::InProgress => TaskStatusCategory::Started,
            Self::InReview => TaskStatusCategory::InReview,
            Self::Completed => TaskStatusCategory::Completed,
            Self::Canceled => TaskStatusCategory::Canceled,
        }
    }

    /// Resolve only existing system option IDs.
    pub const fn from_uuid(id: Uuid) -> Option<Self> {
        match id.as_u128() {
            x if x == Self::BACKLOG_UUID.as_u128() => Some(Self::Backlog),
            x if x == Self::NOT_STARTED_UUID.as_u128() => Some(Self::NotStarted),
            x if x == Self::IN_PROGRESS_UUID.as_u128() => Some(Self::InProgress),
            x if x == Self::IN_REVIEW_UUID.as_u128() => Some(Self::InReview),
            x if x == Self::COMPLETED_UUID.as_u128() => Some(Self::Completed),
            x if x == Self::CANCELED_UUID.as_u128() => Some(Self::Canceled),
            _ => None,
        }
    }
}

/// Effective metadata for an identified status in an authorized catalog.
/// An unknown ID has no metadata; callers retain its original ID instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveTaskStatus {
    /// The exact selected option ID.
    pub id: Uuid,
    /// Stable semantic category.
    pub category: TaskStatusCategory,
    /// Active or retired lifecycle.
    pub lifecycle: TaskStatusLifecycle,
    /// Whether this status is shown for new selections.
    pub status_visible: bool,
    /// Whether its entire category is enabled for new selections.
    pub category_visible: bool,
    /// Whether the status accepts new selections.
    pub is_selectable: bool,
    /// Whether the status has a system option ID.
    pub is_builtin: bool,
}

impl EffectiveTaskStatus {
    /// Build metadata without confusing retained hidden selections with selectable options.
    pub fn new(
        id: Uuid,
        category: TaskStatusCategory,
        lifecycle: TaskStatusLifecycle,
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
            is_selectable: lifecycle == TaskStatusLifecycle::Active
                && status_visible
                && category_visible,
            is_builtin,
        }
    }

    /// Classify an option from stored metadata, never from its label or builtin identity.
    pub fn from_category(
        id: Uuid,
        definition_id: Uuid,
        category: TaskStatusCategory,
    ) -> Option<Self> {
        if definition_id != BuiltinTaskStatus::DEFINITION_UUID {
            return None;
        }
        Some(Self::new(
            id,
            category,
            TaskStatusLifecycle::Active,
            true,
            true,
            BuiltinTaskStatus::from_uuid(id).is_some(),
        ))
    }

    /// Decode stored category metadata without treating an unknown token as a builtin category.
    pub fn from_stored_category(
        id: Uuid,
        definition_id: Uuid,
        category: Option<&str>,
    ) -> Option<Self> {
        Self::from_category(id, definition_id, category?.parse().ok()?)
    }

    /// Describe an existing system option, not an unknown or team-local option.
    pub fn builtin(id: Uuid, definition_id: Uuid) -> Option<Self> {
        if definition_id != BuiltinTaskStatus::DEFINITION_UUID {
            return None;
        }
        let builtin = BuiltinTaskStatus::from_uuid(id)?;
        Some(Self::new(
            id,
            builtin.category(),
            TaskStatusLifecycle::Active,
            true,
            true,
            true,
        ))
    }
}

#[cfg(test)]
mod test;
