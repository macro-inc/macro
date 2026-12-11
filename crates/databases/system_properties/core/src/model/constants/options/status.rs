//! Status option enum and Status categories.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Type-safe enum for Status property options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusOption {
    /// Not started.
    NotStarted,
    /// In progress.
    InProgress,
    /// In review.
    InReview,
    /// Completed.
    Completed,
    /// Canceled.
    Canceled,
}

impl TryFrom<&str> for StatusOption {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "Not Started" | "not_started" => Ok(Self::NotStarted),
            "In Progress" | "in_progress" => Ok(Self::InProgress),
            "In Review" | "in_review" => Ok(Self::InReview),
            "Completed" | "completed" => Ok(Self::Completed),
            "Canceled" | "canceled" => Ok(Self::Canceled),
            _ => Err(format!("unknown status option: {s}")),
        }
    }
}

impl StatusOption {
    /// Stable identifier for [`Self::NotStarted`].
    pub const NOT_STARTED_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000001);
    /// Stable identifier for [`Self::InProgress`].
    pub const IN_PROGRESS_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000002);
    /// Stable identifier for [`Self::InReview`].
    pub const IN_REVIEW_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000003);
    /// Stable identifier for [`Self::Completed`].
    pub const COMPLETED_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000004);
    /// Stable identifier for [`Self::Canceled`].
    pub const CANCELED_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000005);
    /// Stable identifier of the system catalog's Backlog option (category backlog).
    /// Like every catalog option, readers go by its category (the option's
    /// group), so it has no variant.
    pub const BACKLOG_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000006);
    /// Stable identifier of the system catalog's Duplicate option (category canceled).
    pub const DUPLICATE_UUID: Uuid = Uuid::from_u128(0x00000001_0000_0000_0002_000000000007);

    /// Get the UUID for this option.
    pub const fn uuid(&self) -> Uuid {
        match self {
            Self::NotStarted => Self::NOT_STARTED_UUID,
            Self::InProgress => Self::IN_PROGRESS_UUID,
            Self::InReview => Self::IN_REVIEW_UUID,
            Self::Completed => Self::COMPLETED_UUID,
            Self::Canceled => Self::CANCELED_UUID,
        }
    }

    /// Get the display value for this option.
    pub const fn display_value(&self) -> &'static str {
        match self {
            Self::NotStarted => "Not Started",
            Self::InProgress => "In Progress",
            Self::InReview => "In Review",
            Self::Completed => "Completed",
            Self::Canceled => "Canceled",
        }
    }

    /// Try to get a StatusOption from an option UUID.
    pub fn from_uuid(uuid: Uuid) -> Option<Self> {
        match uuid {
            u if u == Self::NOT_STARTED_UUID => Some(Self::NotStarted),
            u if u == Self::IN_PROGRESS_UUID => Some(Self::InProgress),
            u if u == Self::IN_REVIEW_UUID => Some(Self::InReview),
            u if u == Self::COMPLETED_UUID => Some(Self::Completed),
            u if u == Self::CANCELED_UUID => Some(Self::Canceled),
            _ => None,
        }
    }
}

/// Lifecycle stage of a Status option, stored as the option's group. Several
/// options, in one catalog or across catalogs, can share a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatusCategory {
    /// Not planned yet.
    Backlog,
    /// Planned, not started.
    Unstarted,
    /// Being worked on.
    Started,
    /// Done.
    Completed,
    /// Closed without being done.
    Canceled,
}

impl StatusCategory {
    /// Every category, in lifecycle order.
    pub const ALL: [Self; 5] = [
        Self::Backlog,
        Self::Unstarted,
        Self::Started,
        Self::Completed,
        Self::Canceled,
    ];

    /// The option group storing this category; the database accepts exactly
    /// these five on Status options.
    pub const fn as_group(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Unstarted => "unstarted",
            Self::Started => "started",
            Self::Completed => "completed",
            Self::Canceled => "canceled",
        }
    }

    /// Read a Status option's group; `None` for anything else.
    pub fn from_group(group: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.as_group() == group)
    }
}
