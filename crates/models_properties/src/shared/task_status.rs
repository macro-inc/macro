//! Permanent task-specific builtin identities and initial category defaults.

use super::status::StatusCategory;
use uuid::Uuid;

/// Stable system task-status identities, independent of rollout availability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinTaskStatus {
    Backlog,
    NotStarted,
    InProgress,
    InReview,
    Completed,
    Canceled,
    Duplicate,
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

    /// System Duplicate option ID.
    pub const DUPLICATE_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000007);
    /// Return the existing option ID.
    pub const fn uuid(self) -> Uuid {
        match self {
            Self::Backlog => Self::BACKLOG_UUID,
            Self::NotStarted => Self::NOT_STARTED_UUID,
            Self::InProgress => Self::IN_PROGRESS_UUID,
            Self::InReview => Self::IN_REVIEW_UUID,
            Self::Completed => Self::COMPLETED_UUID,
            Self::Canceled => Self::CANCELED_UUID,
            Self::Duplicate => Self::DUPLICATE_UUID,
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
            Self::Duplicate => "Duplicate",
        }
    }

    /// Return the semantic category without relying on the label.
    pub const fn category(self) -> StatusCategory {
        match self {
            Self::Backlog => StatusCategory::Backlog,
            Self::NotStarted => StatusCategory::Unstarted,
            Self::InProgress => StatusCategory::Started,
            Self::InReview => StatusCategory::InReview,
            Self::Completed => StatusCategory::Completed,
            Self::Canceled | Self::Duplicate => StatusCategory::Canceled,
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
            x if x == Self::DUPLICATE_UUID.as_u128() => Some(Self::Duplicate),
            _ => None,
        }
    }
}

#[cfg(test)]
mod test;
