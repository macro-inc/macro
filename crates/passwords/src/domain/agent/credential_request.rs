//! An agent's ask, in a channel, for a credential, and a person's answer with a
//! vault item. The value never passes through the request: an answer gives the
//! agent an Agent grant (or opens a reviewed request) on the item, and the agent
//! uses it through the existing vault routes. The need, host and purpose are the
//! agent's untrusted text, shown quoted; never logged or traced.
use super::AgentError;
use crate::domain::models::{ItemId, ItemKind, TeamId};
use agent_wake::WakeId;
use chrono::{DateTime, TimeDelta, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An unanswered request lapses this long after it is made.
pub const REQUEST_LIFETIME: TimeDelta = TimeDelta::hours(24);
/// Longest purpose, in characters.
pub const MAX_PURPOSE: usize = 500;
/// Longest host, in characters (a DNS name).
pub const MAX_HOST: usize = 253;
/// Most people one request may address.
pub const MAX_ADDRESSED: usize = 20;

/// What kind of credential an agent asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordCredentialNeed)]
pub enum CredentialNeed {
    /// A sign-in: username and password.
    Login,
    /// A payment card.
    Card,
    /// A one-time code.
    Code,
    /// An API key.
    ApiKey,
}
impl CredentialNeed {
    /// Stored and wire text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Card => "card",
            Self::Code => "code",
            Self::ApiKey => "api_key",
        }
    }
    /// Parse stored text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "login" => Some(Self::Login),
            "card" => Some(Self::Card),
            "code" => Some(Self::Code),
            "api_key" => Some(Self::ApiKey),
            _ => None,
        }
    }
}

/// Lifecycle of a credential request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordCredentialRequestStatus)]
pub enum CredentialRequestStatus {
    /// Waiting for an answer.
    Open,
    /// Answered with an item the agent may use now.
    Answered,
    /// Answered with an item its reviewers must still approve.
    PendingReview,
    /// A person declined.
    Declined,
    /// Unanswered past its expiry.
    Expired,
}
impl CredentialRequestStatus {
    /// Stored text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Answered => "answered",
            Self::PendingReview => "pending_review",
            Self::Declined => "declined",
            Self::Expired => "expired",
        }
    }
    /// Parse stored text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "open" => Some(Self::Open),
            "answered" => Some(Self::Answered),
            "pending_review" => Some(Self::PendingReview),
            "declined" => Some(Self::Declined),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// How a person settled an open request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settlement {
    /// Answered with an item the agent may use now.
    Answered,
    /// Answered with an item its reviewers must still approve.
    PendingReview,
    /// Declined.
    Declined,
}
impl From<Settlement> for CredentialRequestStatus {
    fn from(settlement: Settlement) -> Self {
        match settlement {
            Settlement::Answered => Self::Answered,
            Settlement::PendingReview => Self::PendingReview,
            Settlement::Declined => Self::Declined,
        }
    }
}

/// A stored credential request.
#[derive(Clone, Debug)]
pub struct StoredCredentialRequest {
    /// Request id, UUIDv7.
    pub id: Uuid,
    /// Team whose vault answers it.
    pub team: TeamId,
    /// The asking agent.
    pub agent: MacroUserIdStr<'static>,
    /// Channel it was asked in.
    pub channel: Uuid,
    /// What it needs.
    pub need: CredentialNeed,
    /// Site, when the agent said; untrusted.
    pub host: Option<String>,
    /// Why, in the agent's words; untrusted.
    pub purpose: String,
    /// People asked to answer: who the announcement mentions. It does not
    /// limit who may answer; any participant who may manage an item can.
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
    /// Stored status; see [`Self::status_at`].
    pub status: CredentialRequestStatus,
    /// Item answered with.
    pub item: Option<ItemId>,
    /// Vault access request opened for review.
    pub access_request: Option<Uuid>,
    /// Who answered or declined.
    pub answered_by: Option<MacroUserIdStr<'static>>,
    /// When.
    pub answered_at: Option<DateTime<Utc>>,
    /// The wake the agent asked in.
    pub wake: WakeId,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
}
impl StoredCredentialRequest {
    /// Status as of `now`: an open request past its expiry is expired even
    /// before it is marked.
    pub fn status_at(&self, now: DateTime<Utc>) -> CredentialRequestStatus {
        if self.status == CredentialRequestStatus::Open && now >= self.expires_at {
            CredentialRequestStatus::Expired
        } else {
            self.status
        }
    }
}

/// Agent request body.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PasswordAgentCredentialRequestBody)]
pub struct CredentialRequestBody {
    /// Channel or DM to ask in; the agent must be in it.
    pub channel_id: Uuid,
    /// What it needs.
    pub need: CredentialNeed,
    /// Site the credential is for, when known; at most 253 characters.
    #[serde(default)]
    pub host: Option<String>,
    /// Why, shown quoted to people; 1 to 500 characters.
    pub purpose: String,
    /// People to ask, each in the channel; default the agent's responsible
    /// human. The announcement mentions them; it does not limit who may
    /// answer: any participant who may manage an item can.
    #[serde(default)]
    #[schema(value_type = Option<Vec<String>>)]
    pub addressed_to: Option<Vec<String>>,
}

/// A validated request body.
pub(crate) struct ValidRequest {
    pub channel: Uuid,
    pub need: CredentialNeed,
    pub host: Option<String>,
    pub purpose: String,
    pub addressed_to: Option<Vec<MacroUserIdStr<'static>>>,
}
impl CredentialRequestBody {
    /// Bound lengths and parse ids; the text itself stays untrusted.
    pub(crate) fn validate(self) -> Result<ValidRequest, AgentError> {
        let purpose = self.purpose.trim().to_owned();
        let purpose_length = purpose.chars().count();
        if purpose_length == 0 || purpose_length > MAX_PURPOSE {
            return Err(AgentError::Invalid);
        }
        let host = match self.host {
            None => None,
            Some(host) => {
                let host = host.trim().to_ascii_lowercase();
                let length = host.chars().count();
                if length == 0
                    || length > MAX_HOST
                    || host.chars().any(|character| character.is_whitespace())
                {
                    return Err(AgentError::Invalid);
                }
                Some(host)
            }
        };
        let addressed_to = match self.addressed_to {
            None => None,
            Some(users) => {
                if users.is_empty() || users.len() > MAX_ADDRESSED {
                    return Err(AgentError::Invalid);
                }
                let mut parsed: Vec<MacroUserIdStr<'static>> = Vec::with_capacity(users.len());
                for user in users {
                    let user = MacroUserIdStr::parse_from_str(&user)
                        .map(macro_user_id::cowlike::CowLike::into_owned)
                        .map_err(|_| AgentError::Invalid)?;
                    if !parsed.iter().any(|seen| seen.as_ref() == user.as_ref()) {
                        parsed.push(user);
                    }
                }
                Some(parsed)
            }
        };
        Ok(ValidRequest {
            channel: self.channel_id,
            need: self.need,
            host,
            purpose,
            addressed_to,
        })
    }
}

/// The item an answer names, as the agent sees it.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PasswordCredentialRequestItem)]
pub struct CredentialRequestItem {
    /// Team of the item.
    pub team_id: TeamId,
    /// Item id.
    pub item_id: ItemId,
    /// Stored kind.
    pub kind: ItemKind,
    /// Committed version.
    pub version: i32,
}

/// A credential request's state, as its agent sees it.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PasswordAgentCredentialRequestState)]
pub struct AgentCredentialRequestState {
    /// Request id.
    pub request_id: Uuid,
    /// Current status.
    pub status: CredentialRequestStatus,
    /// The live item answered with, while there is one.
    pub item: Option<CredentialRequestItem>,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
}

/// Request kinds a card can show; credentials only for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordAgentRequestKind)]
pub enum AgentRequestKind {
    /// A vault credential.
    Credential,
}

/// A credential request as a team member sees it on its card.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PasswordCredentialRequestView)]
pub struct CredentialRequestView {
    /// Request id.
    pub request_id: Uuid,
    /// Always `credential`.
    pub kind: AgentRequestKind,
    /// What the agent needs.
    pub need: CredentialNeed,
    /// Site, in the agent's words; untrusted.
    pub host: Option<String>,
    /// Why, in the agent's words; untrusted, show quoted.
    pub purpose: String,
    /// The asking agent.
    #[schema(value_type = String)]
    pub agent_user_id: MacroUserIdStr<'static>,
    /// Channel it was asked in.
    pub channel_id: Uuid,
    /// Current status.
    pub status: CredentialRequestStatus,
    /// Who answered or declined.
    #[schema(value_type = Option<String>)]
    pub answered_by: Option<MacroUserIdStr<'static>>,
    /// When.
    pub answered_at: Option<DateTime<Utc>>,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
    /// Item answered with.
    pub item_id: Option<ItemId>,
    /// Whether the viewer could answer it now: it is open, and they administer
    /// the team, are the agent's responsible human, or created an item to
    /// answer with.
    pub can_answer: bool,
}

/// A person's answer.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PasswordAnswerCredentialRequest)]
pub struct AnswerCredentialRequest {
    /// A live item of the request's team.
    pub item_id: ItemId,
}
