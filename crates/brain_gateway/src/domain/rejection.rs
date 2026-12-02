//! Why the gateway answered a request itself, without the provider.

use std::borrow::Cow;
use std::time::Duration;

use teammate_billing::domain::ports::CapRefusal;

use super::ports::CallerRefusal;

/// The kind of refusal, which fixes its status and span outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum RejectionKind {
    /// No key, or not a live agent's: 401.
    Unauthenticated,
    /// Agent teammates are off for the agent, or admission refused: 403.
    Forbidden,
    /// The request breaks the gateway's policy: 400.
    InvalidRequest,
    /// The model is not on Macro credits here: 400.
    ModelNotAllowed,
    /// The path is not one the gateway serves: 404.
    UnsupportedEndpoint,
    /// A person drives the agent's computer: 503 with `Retry-After`.
    AgentHeld,
    /// A lookup failed: 503.
    Unavailable,
    /// The agent's month reached its spending limit: 429.
    BudgetReached,
    /// The provider could not be reached, or its answer broke before it
    /// could be passed on: 503.
    UpstreamUnreachable,
    /// The provider refused a call whose error text stays inside Macro: its
    /// own status, with none of its words.
    ProviderRefused(u16),
}

impl RejectionKind {
    /// The HTTP status.
    pub fn status(self) -> u16 {
        match self {
            Self::Unauthenticated => 401,
            Self::Forbidden => 403,
            Self::InvalidRequest | Self::ModelNotAllowed => 400,
            Self::UnsupportedEndpoint => 404,
            Self::BudgetReached => 429,
            Self::AgentHeld | Self::Unavailable | Self::UpstreamUnreachable => 503,
            Self::ProviderRefused(status) => status,
        }
    }

    /// The low-cardinality span outcome.
    pub fn outcome(self) -> &'static str {
        self.into()
    }
}

/// A refusal, said in the provider's own error shape by the inbound adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    /// What went wrong.
    pub kind: RejectionKind,
    /// What the caller is told.
    pub message: Cow<'static, str>,
    /// Sent as `Retry-After`.
    pub retry_after: Option<Duration>,
}

impl Rejection {
    /// A refusal with a fixed message.
    pub const fn new(kind: RejectionKind, message: &'static str) -> Self {
        Self {
            kind,
            message: Cow::Borrowed(message),
            retry_after: None,
        }
    }

    /// The request breaks the gateway's policy.
    pub const fn invalid(message: &'static str) -> Self {
        Self::new(RejectionKind::InvalidRequest, message)
    }

    /// The provider could not be reached.
    pub const UPSTREAM_UNREACHABLE: Self = Self::new(
        RejectionKind::UpstreamUnreachable,
        "the provider could not be reached",
    );

    /// The provider refused with `status`; its words stay inside Macro.
    pub fn provider_refused(status: u16, retry_after: Option<Duration>) -> Self {
        Self {
            kind: RejectionKind::ProviderRefused(status),
            message: Cow::Borrowed("the model's provider refused the request"),
            retry_after,
        }
    }

    /// `requested` is not on Macro credits; `allowed` are.
    pub fn model_not_allowed(requested: &str, allowed: &[String]) -> Self {
        Self {
            kind: RejectionKind::ModelNotAllowed,
            message: format!(
                "model `{requested}` is not available on Macro credits; use one of: {}",
                allowed.join(", ")
            )
            .into(),
            retry_after: None,
        }
    }
}

impl From<CapRefusal> for Rejection {
    fn from(refusal: CapRefusal) -> Self {
        match refusal {
            CapRefusal::Reached => Self::new(
                RejectionKind::BudgetReached,
                "teammate_budget_reached: this teammate reached this month's spending limit; its team can raise it",
            ),
            CapRefusal::Unavailable => Self {
                kind: RejectionKind::Unavailable,
                message: Cow::Borrowed(
                    "the teammate's spending limit could not be checked; try again",
                ),
                retry_after: Some(Duration::from_secs(10)),
            },
        }
    }
}

impl From<CallerRefusal> for Rejection {
    fn from(refusal: CallerRefusal) -> Self {
        match refusal {
            CallerRefusal::Unauthenticated => Self::new(
                RejectionKind::Unauthenticated,
                "send the agent teammate's Macro API key as `Authorization: Bearer`",
            ),
            CallerRefusal::Forbidden => Self::new(
                RejectionKind::Forbidden,
                "this agent may not spend Macro credits on its brain",
            ),
            CallerRefusal::Unavailable => Self::new(
                RejectionKind::Unavailable,
                "the agent could not be checked; try again",
            ),
            CallerRefusal::Held { retry_after } => Self {
                kind: RejectionKind::AgentHeld,
                message: Cow::Borrowed(
                    "a person is driving this agent's computer; retry after they hand it back",
                ),
                retry_after: Some(retry_after),
            },
        }
    }
}
