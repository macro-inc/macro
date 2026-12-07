//! An agent's ask, in a channel, to approve one dangerous action, and a
//! person's answer. The purpose is the agent's untrusted question, shown
//! quoted; never logged or traced.
use agent_approval_events::{AgentApprovalDanger, AgentApprovalScreenshot};
use chrono::{DateTime, TimeDelta, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An unanswered request lapses, and an unused approval stops authorizing,
/// this long after it is made.
pub const REQUEST_LIFETIME: TimeDelta = TimeDelta::hours(1);
/// Longest purpose, in characters.
pub const MAX_PURPOSE: usize = 500;
/// Longest screenshot file id, in characters.
pub const MAX_FILE_ID: usize = 200;
/// Most people one request may address.
pub const MAX_ADDRESSED: usize = 20;

/// Lifecycle of an approval request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = AgentApprovalStatus)]
pub enum ApprovalStatus {
    /// Waiting for an answer.
    Open,
    /// Approved: the agent may take the action once, before it expires.
    Approved,
    /// A person declined.
    Declined,
    /// Unanswered past its expiry.
    Expired,
}

impl ApprovalStatus {
    /// Stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Approved => "approved",
            Self::Declined => "declined",
            Self::Expired => "expired",
        }
    }

    /// Parse stored text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "open" => Some(Self::Open),
            "approved" => Some(Self::Approved),
            "declined" => Some(Self::Declined),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// How a person answers an open request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Approve the action, once.
    Approve,
    /// Decline it.
    Decline,
}

impl From<Answer> for ApprovalStatus {
    fn from(answer: Answer) -> Self {
        match answer {
            Answer::Approve => Self::Approved,
            Answer::Decline => Self::Declined,
        }
    }
}

/// A stored approval request.
#[derive(Clone, Debug)]
pub struct StoredApprovalRequest {
    /// Request id, UUIDv7.
    pub id: Uuid,
    /// The agent's team.
    pub team: Uuid,
    /// The asking agent.
    pub agent: MacroUserIdStr<'static>,
    /// Channel it was asked in.
    pub channel: Uuid,
    /// What makes the action dangerous.
    pub danger: AgentApprovalDanger,
    /// The question, in the agent's words; untrusted.
    pub purpose: String,
    /// What the agent is about to do, when it sent a screenshot.
    pub screenshot: Option<AgentApprovalScreenshot>,
    /// People asked to answer.
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
    /// Stored status; see [`Self::status_at`].
    pub status: ApprovalStatus,
    /// Who approved or declined.
    pub answered_by: Option<MacroUserIdStr<'static>>,
    /// When.
    pub answered_at: Option<DateTime<Utc>>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// When an unanswered request lapses and an unused approval stops
    /// authorizing.
    pub expires_at: DateTime<Utc>,
    /// When the agent spent the approval.
    pub used_at: Option<DateTime<Utc>>,
}

impl StoredApprovalRequest {
    /// Status as of `now`: an open request past its expiry is expired even
    /// before it is marked.
    pub fn status_at(&self, now: DateTime<Utc>) -> ApprovalStatus {
        if self.status == ApprovalStatus::Open && now >= self.expires_at {
            ApprovalStatus::Expired
        } else {
            self.status
        }
    }

    /// Whether `user` is one of the people asked.
    pub fn addresses(&self, user: &MacroUserIdStr<'_>) -> bool {
        self.addressed_to
            .iter()
            .any(|addressed| addressed.as_ref() == user.as_ref())
    }
}

/// Agent request body.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = AgentApprovalRequestBody)]
pub struct ApprovalRequestBody {
    /// Channel or DM to ask in; the agent must be in it.
    pub channel_id: Uuid,
    /// What makes the action dangerous.
    pub danger: AgentApprovalDanger,
    /// The question, shown quoted to people; 1 to 500 characters.
    pub purpose: String,
    /// What the agent is about to do.
    #[serde(default)]
    pub screenshot: Option<AgentApprovalScreenshot>,
    /// People to ask, each in the channel; empty asks the agent's responsible
    /// human.
    #[serde(default)]
    pub addressed_to: Vec<String>,
}

/// A validated request body.
pub(crate) struct ValidRequest {
    pub channel: Uuid,
    pub danger: AgentApprovalDanger,
    pub purpose: String,
    pub screenshot: Option<AgentApprovalScreenshot>,
    /// Empty when the agent named nobody.
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
}

impl ApprovalRequestBody {
    /// Bound lengths and parse ids; the text itself stays untrusted.
    pub(crate) fn validate(self) -> Option<ValidRequest> {
        let purpose = self.purpose.trim().to_owned();
        let purpose_length = purpose.chars().count();
        if purpose_length == 0 || purpose_length > MAX_PURPOSE {
            return None;
        }

        if let Some(screenshot) = &self.screenshot {
            let file_id_length = screenshot.file_id.chars().count();
            if file_id_length == 0
                || file_id_length > MAX_FILE_ID
                || screenshot.width == 0
                || screenshot.height == 0
                || i32::try_from(screenshot.width).is_err()
                || i32::try_from(screenshot.height).is_err()
            {
                return None;
            }
        }

        if self.addressed_to.len() > MAX_ADDRESSED {
            return None;
        }
        let mut addressed_to: Vec<MacroUserIdStr<'static>> =
            Vec::with_capacity(self.addressed_to.len());
        for user in self.addressed_to {
            let user = MacroUserIdStr::parse_from_str(&user)
                .map(CowLike::into_owned)
                .ok()?;
            if !addressed_to
                .iter()
                .any(|seen| seen.as_ref() == user.as_ref())
            {
                addressed_to.push(user);
            }
        }

        Some(ValidRequest {
            channel: self.channel_id,
            danger: self.danger,
            purpose,
            screenshot: self.screenshot,
            addressed_to,
        })
    }
}

/// The agent spending an approval names the action it is about to take.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = AgentApprovalUseBody)]
pub struct UseApprovalBody {
    /// Must be the request's danger.
    pub danger: AgentApprovalDanger,
}

/// An approval request's state, as its agent sees it.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentApprovalState)]
pub struct AgentApprovalState {
    /// Request id.
    pub request_id: Uuid,
    /// Current status.
    pub status: ApprovalStatus,
    /// What makes the action dangerous.
    pub danger: AgentApprovalDanger,
    /// When an unanswered request lapses and an unused approval stops
    /// authorizing.
    pub expires_at: DateTime<Utc>,
    /// When a person answered.
    pub answered_at: Option<DateTime<Utc>>,
    /// When the agent spent the approval.
    pub used_at: Option<DateTime<Utc>>,
}

/// An approval request's state, as a person in its channel sees it on its card.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequestState {
    /// Current status.
    pub status: ApprovalStatus,
    /// Who approved or declined.
    #[schema(value_type = Option<String>)]
    pub answered_by: Option<MacroUserIdStr<'static>>,
    /// When.
    pub answered_at: Option<DateTime<Utc>>,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
    /// Whether the viewer may approve or decline now: an addressed person,
    /// while the request is open.
    pub can_answer: bool,
}
