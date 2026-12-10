//! The internal API's own types: what callers send and get back. Tokens
//! and enrollment environments are secrets, so their types never print them.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

pub use computer_id::ComputerId;
pub use computer_types::EnrollmentGeneration;
pub use macro_user_id::user_id::MacroUserIdStr;
pub use shared_types::authentication::github_token::GithubAccessToken;
pub use shared_types::authentication::google_token::GoogleAccessToken;

/// A value that was empty where the API needs one.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0} is empty")]
pub struct Empty(&'static str);

macro_rules! non_empty_string {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name(String);

        impl $name {
            /// `value`, unless it is empty.
            pub fn try_new(value: impl Into<String>) -> Result<Self, Empty> {
                let value = value.into();
                if value.is_empty() {
                    return Err(Empty(stringify!($name)));
                }
                Ok(Self(value))
            }

            /// The value.
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// The value, owned.
            pub fn into_inner(self) -> String {
                self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

non_empty_string!(
    /// A FusionAuth user's id.
    FusionAuthUserId
);
non_empty_string!(
    /// A FusionAuth identity provider's name, e.g. `google_gmail`.
    IdentityProviderName
);
non_empty_string!(
    /// The email of a linked provider account (an IdP link's display name),
    /// as the caller stores it. FusionAuth may keep another capitalization;
    /// the service matches it case-insensitively.
    LinkedEmail
);
non_empty_string!(
    /// A Stripe customer's id.
    StripeCustomerId
);

/// The Outlook link a Microsoft token is bound to, at the grant and sync
/// generations the caller holds. A token is refused once either moved on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MicrosoftGrantBinding {
    /// The email link.
    pub link_id: Uuid,
    /// The link's grant generation.
    pub generation: i64,
    /// The link's sync generation.
    pub sync_generation: i64,
}

/// An Outlook access token. Secret: `Debug` leaves it out.
#[derive(Clone, PartialEq, Eq)]
pub struct MicrosoftAccessToken {
    /// The token. Never empty.
    pub access_token: String,
    /// The scopes it was granted.
    pub scopes: Vec<String>,
    /// Whether the service answered a cached token; `None` when it does not
    /// say (a disconnect token).
    pub cached: Option<bool>,
}

impl std::fmt::Debug for MicrosoftAccessToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MicrosoftAccessToken")
            .field("scopes", &self.scopes)
            .field("cached", &self.cached)
            .finish_non_exhaustive()
    }
}

/// Non-secret, owner-bound result of a completed Microsoft OAuth attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletedMicrosoftGrant {
    /// Whether the attempt asked for calendar access too.
    pub calendar_requested: bool,
    /// The grant.
    pub grant_id: Uuid,
    /// Its generation.
    pub generation: i64,
    /// The macro user the grant belongs to.
    pub owner: Uuid,
    /// The mailbox's address.
    pub email: String,
    /// The Microsoft tenant.
    pub tenant_id: String,
    /// The mailbox's Microsoft id.
    pub mailbox_id: String,
    /// The scopes granted.
    pub scopes: Vec<String>,
}

/// A released Microsoft grant to revoke: exactly this generation, so a
/// replacement grant is never touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasedMicrosoftGrant {
    /// The grant.
    pub grant_id: Uuid,
    /// The generation released.
    pub generation: i64,
    /// The macro user it belonged to.
    pub owner: String,
}

/// A shared mailbox whose Google grant moves to a dedicated FusionAuth
/// user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxGrantRelocation {
    /// The shared mailbox's address.
    pub email: LinkedEmail,
    /// The connector whose FusionAuth user holds the grant now.
    pub owner_fusionauth_user_id: FusionAuthUserId,
    /// The id to create the dedicated user with, so it matches the
    /// mailbox's minted macro user; `None` lets FusionAuth pick.
    pub desired_user_id: Option<FusionAuthUserId>,
}

/// Where a user's GitHub account link stands.
pub enum GithubLink {
    /// Linked, with a token GitHub still accepts.
    Linked {
        /// The link, which deleting it names.
        link_id: Uuid,
        /// Its token.
        token: GithubAccessToken,
    },
    /// Linked, but GitHub no longer accepts the token: the user must link
    /// again.
    ReauthenticationRequired {
        /// The link, which deleting it names.
        link_id: Uuid,
    },
    /// Never linked, or unlinked since.
    NotLinked,
}

impl std::fmt::Debug for GithubLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Linked { link_id, .. } => formatter
                .debug_struct("Linked")
                .field("link_id", link_id)
                .finish_non_exhaustive(),
            Self::ReauthenticationRequired { link_id } => formatter
                .debug_struct("ReauthenticationRequired")
                .field("link_id", link_id)
                .finish(),
            Self::NotLinked => formatter.write_str("NotLinked"),
        }
    }
}

/// Whose subscription a period is read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionScope {
    /// The payer's personal subscription.
    Personal,
    /// A team's subscription.
    Team {
        /// The team.
        team_id: Uuid,
    },
}

/// A Stripe subscription's current billing period, `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionPeriod {
    /// First instant of the period.
    pub start: DateTime<Utc>,
    /// First instant after the period.
    pub end: DateTime<Utc>,
}

/// An agent's account and guest environment. Values are wiped on drop.
#[derive(PartialEq, Eq)]
pub struct AgentEnrollment {
    /// The account that runs on the guest.
    pub agent_user_id: MacroUserIdStr<'static>,
    environment: BTreeMap<String, String>,
}

impl AgentEnrollment {
    /// Wrap the environment produced by the team-agent service.
    pub fn new(
        agent_user_id: MacroUserIdStr<'static>,
        environment: BTreeMap<String, String>,
    ) -> Self {
        Self {
            agent_user_id,
            environment,
        }
    }

    /// The environment to validate for delivery to the guest.
    pub fn environment(&self) -> &BTreeMap<String, String> {
        &self.environment
    }

    pub(crate) fn take_environment(&mut self) -> BTreeMap<String, String> {
        std::mem::take(&mut self.environment)
    }
}

impl std::fmt::Debug for AgentEnrollment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AgentEnrollment")
            .finish_non_exhaustive()
    }
}

impl Drop for AgentEnrollment {
    fn drop(&mut self) {
        use zeroize::Zeroize;

        for value in self.environment.values_mut() {
            value.zeroize();
        }
    }
}
