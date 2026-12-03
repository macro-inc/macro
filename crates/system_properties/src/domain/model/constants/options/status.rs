//! Status option enum.

use models_properties::shared::status::StatusCategory;
use models_properties::shared::task_status::BuiltinTaskStatus;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Type-safe enum for Status property options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusOption {
    Backlog,
    NotStarted,
    InProgress,
    InReview,
    Completed,
    Canceled,
    Duplicate,
}

impl TryFrom<&str> for StatusOption {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "Backlog" | "backlog" => Ok(Self::Backlog),
            "Not Started" | "not_started" => Ok(Self::NotStarted),
            "In Progress" | "in_progress" => Ok(Self::InProgress),
            "In Review" | "in_review" => Ok(Self::InReview),
            "Completed" | "completed" => Ok(Self::Completed),
            "Canceled" | "canceled" => Ok(Self::Canceled),
            "Duplicate" | "duplicate" => Ok(Self::Duplicate),
            _ => Err(format!("unknown status option: {s}")),
        }
    }
}

impl StatusOption {
    /// Every selectable system status, in the canonical workflow order.
    pub const ALL: &'static [Self] = &[
        Self::Backlog,
        Self::NotStarted,
        Self::InProgress,
        Self::InReview,
        Self::Completed,
        Self::Canceled,
        Self::Duplicate,
    ];
    pub const BACKLOG_UUID: Uuid = BuiltinTaskStatus::BACKLOG_UUID;
    pub const NOT_STARTED_UUID: Uuid = BuiltinTaskStatus::NOT_STARTED_UUID;
    pub const IN_PROGRESS_UUID: Uuid = BuiltinTaskStatus::IN_PROGRESS_UUID;
    pub const IN_REVIEW_UUID: Uuid = BuiltinTaskStatus::IN_REVIEW_UUID;
    pub const COMPLETED_UUID: Uuid = BuiltinTaskStatus::COMPLETED_UUID;
    pub const CANCELED_UUID: Uuid = BuiltinTaskStatus::CANCELED_UUID;
    pub const DUPLICATE_UUID: Uuid = BuiltinTaskStatus::DUPLICATE_UUID;

    /// Whether new assignments require the shared Backlog and Duplicate rollout.
    pub const fn requires_rollout(self) -> bool {
        matches!(self, Self::Backlog | Self::Duplicate)
    }

    /// Get the UUID for this option.
    pub const fn uuid(&self) -> Uuid {
        self.builtin().uuid()
    }

    /// Get the display value for this option.
    pub const fn display_value(&self) -> &'static str {
        self.builtin().display_value()
    }

    /// Try to get a StatusOption from an option UUID.
    pub fn from_uuid(uuid: Uuid) -> Option<Self> {
        match BuiltinTaskStatus::from_uuid(uuid)? {
            BuiltinTaskStatus::Backlog => Some(Self::Backlog),
            BuiltinTaskStatus::NotStarted => Some(Self::NotStarted),
            BuiltinTaskStatus::InProgress => Some(Self::InProgress),
            BuiltinTaskStatus::InReview => Some(Self::InReview),
            BuiltinTaskStatus::Completed => Some(Self::Completed),
            BuiltinTaskStatus::Canceled => Some(Self::Canceled),
            BuiltinTaskStatus::Duplicate => Some(Self::Duplicate),
        }
    }

    /// Semantic category of this builtin status.
    pub const fn category(self) -> StatusCategory {
        self.builtin().category()
    }

    const fn builtin(self) -> BuiltinTaskStatus {
        match self {
            Self::Backlog => BuiltinTaskStatus::Backlog,
            Self::NotStarted => BuiltinTaskStatus::NotStarted,
            Self::InProgress => BuiltinTaskStatus::InProgress,
            Self::InReview => BuiltinTaskStatus::InReview,
            Self::Completed => BuiltinTaskStatus::Completed,
            Self::Canceled => BuiltinTaskStatus::Canceled,
            Self::Duplicate => BuiltinTaskStatus::Duplicate,
        }
    }
}
