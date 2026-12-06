//! What a Slack Home shows, what its disconnect link names, and what the
//! vendor REST APIs answer.

use chrono::{DateTime, Utc};
use connect_core::domain::vendor::VendorFailure;
use uuid::Uuid;

/// Tool calls kept per connection; older ones are deleted as new ones come.
pub const KEPT_CALLS: i64 = 50;
/// Tool calls a Home shows.
pub const SHOWN_CALLS: i64 = 10;

/// One tool call an agent made: never its arguments or its result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    /// The tool's name.
    pub tool: String,
    /// Whether it worked.
    pub ok: bool,
    /// When the agent called it.
    pub called_at: DateTime<Utc>,
}

/// What a user's Home shows about their Slack connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeState {
    /// The user's Slack connection.
    pub connection_id: Uuid,
    /// The customer the user connected Slack to.
    pub customer_name: String,
    /// When the user connected.
    pub connected_at: DateTime<Utc>,
    /// Whether the user must connect again.
    pub needs_reauth: bool,
    /// Newest first, at most [`SHOWN_CALLS`].
    pub calls: Vec<ToolCall>,
}

/// The connection a disconnect link belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedConnection {
    /// The connection's customer.
    pub customer_id: Uuid,
    /// Its name, for the disconnect pages.
    pub customer_name: String,
    /// The customer's id for the user.
    pub external_user_id: String,
}

/// A vendor REST call that didn't work: Google's, Slack's and HighLevel's
/// read alike. `service` names which API, for the message a caller reads.
#[derive(Debug)]
pub enum RestError {
    /// The access token was rejected; refresh it and call again.
    Unauthorized,
    /// The vendor answered with an error, in its own words.
    Api {
        /// The API, as a caller reads it.
        service: &'static str,
        /// The HTTP status.
        status: u16,
        /// The vendor's message.
        message: String,
    },
    /// The vendor never answered, or answered with something unreadable.
    Transport {
        /// The API, as a caller reads it.
        service: &'static str,
        /// Whether to try again.
        failure: VendorFailure,
    },
}

/// Drive didn't answer, or answered with something unreadable.
pub const TRANSPORT: RestError = RestError::Transport {
    service: "Google Drive API",
    failure: VendorFailure::Transient,
};

impl RestError {
    /// What the failure means. A stale token is final here: the connector
    /// refreshes it and calls again, rather than resending the same token.
    pub fn failure(&self) -> VendorFailure {
        match self {
            Self::Unauthorized => VendorFailure::Final,
            // Slack refuses with a 200 and `ok: false`.
            Self::Api { status, .. } => {
                VendorFailure::of_status(*status).unwrap_or(VendorFailure::Final)
            }
            Self::Transport { failure, .. } => *failure,
        }
    }
}

/// Bytes read from a vendor, stopping at a caller's limit.
pub struct Download {
    /// What was read.
    pub bytes: Vec<u8>,
    /// Whether the limit cut it short.
    pub truncated: bool,
}

/// An APS answer: its status, its Retry-After, and its body, unread.
#[derive(Debug)]
pub struct ApsAnswer {
    /// The HTTP status.
    pub status: u16,
    /// A 429's Retry-After, as APS sent it.
    pub retry_after: Option<String>,
    /// The body.
    pub body: Vec<u8>,
}

/// An APS call that didn't succeed.
#[derive(Debug)]
pub enum ApsError {
    /// APS answered with something other than a 2xx.
    Refused(ApsAnswer),
    /// Nothing came back, or the body broke off. `transient` unless the
    /// request couldn't even be built.
    Unreachable {
        /// Whether to try again.
        transient: bool,
    },
}

impl ApsError {
    /// Sent again: no answer, or APS failing. A rate limit isn't, since its
    /// Retry-After outlasts any retry here; nor is a refusal.
    pub fn is_transient(&self) -> bool {
        match self {
            Self::Refused(answer) => answer.status >= 500,
            Self::Unreachable { transient } => *transient,
        }
    }
}

/// Why a Home wasn't published. Never carries the token.
#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    /// The bot's token is dead: forget it.
    #[error("Slack says the bot token is dead")]
    BotGone,
    /// Anything else, as Slack or the transport put it.
    #[error("{0}")]
    Failed(String),
}

/// The HTTP methods HighLevel's tools write with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HighLevelMethod {
    /// A read.
    Get,
    /// A create, or an action.
    Post,
    /// An update.
    Put,
}

/// What a tool call came to, short of a stale token.
#[derive(Debug)]
pub(crate) enum ToolError {
    /// The call was refused before reaching the vendor, or the vendor said no.
    Failed(String),
    /// Refresh the token and call again.
    Unauthorized,
}

/// A vendor that failed rather than refused may answer a moment later: its
/// text says so. A refusal reads as the vendor put it.
impl From<RestError> for ToolError {
    fn from(value: RestError) -> Self {
        let transient = value.failure().is_transient();
        let text = match value {
            RestError::Unauthorized => return Self::Unauthorized,
            RestError::Api {
                service,
                status,
                message,
            } => format!("{service} returned {status}: {message}"),
            RestError::Transport { service, .. } => format!("Couldn't reach the {service}"),
        };
        if transient && !text.contains("try again") {
            Self::Failed(format!("{text}; try again"))
        } else {
            Self::Failed(text)
        }
    }
}
