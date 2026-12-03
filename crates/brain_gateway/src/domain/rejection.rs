//! Why the gateway answered a request itself, without the provider.

use std::borrow::Cow;
use std::time::Duration;

use super::ports::CallerRefusal;

/// The stable code of a refusal a runtime acts on: the refusal message's
/// leading token (`out_of_ai_credits: ...`, [`RefusalCode::message`]), the
/// [`REFUSAL_HEADER`]'s value, and an OpenAI error's `code`. A runtime
/// matches it, never the message's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum RefusalCode {
    /// The agent's payer is out of AI credits.
    OutOfAiCredits,
}

impl RefusalCode {
    /// The code as it is sent.
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    /// A refusal's message, led by the code.
    pub fn message(self, words: &str) -> String {
        format!("{}: {words}", self.as_str())
    }
}

/// The response header naming a refusal's [`RefusalCode`].
pub const REFUSAL_HEADER: &str = "x-macro-refusal";

/// The kind of refusal, which fixes its status and span outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum RejectionKind {
    /// No key, or not a live agent's: 401.
    Unauthenticated,
    /// Agent teammates are off for the agent: 403.
    Forbidden,
    /// The agent's payer is out of AI credits: 403, coded
    /// [`RefusalCode::OutOfAiCredits`].
    OutOfAiCredits,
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
            Self::Forbidden | Self::OutOfAiCredits => 403,
            Self::InvalidRequest | Self::ModelNotAllowed => 400,
            Self::UnsupportedEndpoint => 404,
            Self::AgentHeld | Self::Unavailable | Self::UpstreamUnreachable => 503,
            Self::ProviderRefused(status) => status,
        }
    }

    /// The low-cardinality span outcome.
    pub fn outcome(self) -> &'static str {
        self.into()
    }

    /// The stable code sent as [`REFUSAL_HEADER`], for the refusals a
    /// runtime acts on.
    pub fn refusal_code(self) -> Option<RefusalCode> {
        match self {
            Self::OutOfAiCredits => Some(RefusalCode::OutOfAiCredits),
            _ => None,
        }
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
            CallerRefusal::OutOfAiCredits { message } => Self {
                kind: RejectionKind::OutOfAiCredits,
                message: RefusalCode::OutOfAiCredits.message(message).into(),
                retry_after: None,
            },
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
