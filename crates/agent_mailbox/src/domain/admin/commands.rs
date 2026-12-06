//! The operator's `mail` commands as the teammates control plane carries
//! them: what the harness forwards to email_service's
//! `POST /internal/admin/mail`, what comes back, and how a refusal is
//! answered. They live here, beside the service that runs them, and
//! `teammates_control` re-exports them, as it does every area's.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

/// The path email_service serves the `mail` area at.
pub const MAIL_ADMIN_PATH: &str = "/internal/admin/mail";

/// One `mail` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::EnumDiscriminants)]
#[serde(
    tag = "command",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[strum_discriminants(
    name(MailCommandKind),
    doc = "Which command it is, without its fields.",
    derive(strum::EnumIter, strum::IntoStaticStr),
    strum(serialize_all = "camelCase")
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MailCommand {
    /// Every mailbox the provider account holds, placed by this
    /// environment's records and the owner tag the making environment put
    /// on it.
    List {},
    /// Delete a removed agent's mailbox and its mail, as removing the agent
    /// does, when its removal could not. Refused for an agent still seated
    /// (its mailbox would be made again).
    Release {
        /// The agent's user id.
        agent: MacroUserIdStr<'static>,
        /// The agent's user id as the operator typed it.
        confirm: MacroUserIdStr<'static>,
    },
    /// Delete a mailbox this environment made that none of its agents
    /// holds. Refused for any other.
    DeleteOrphan {
        /// The provider's mailbox id.
        mailbox: String,
        /// The mailbox id as the operator typed it.
        confirm: String,
    },
}

/// What a [`MailCommand`] did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MailOutcome {
    /// Every mailbox the provider account holds.
    Mailboxes {
        /// The environment that placed them.
        environment: String,
        /// The mailboxes.
        mailboxes: Vec<MailboxView>,
    },
    /// This environment records no mailbox for the agent.
    NothingToRelease,
    /// The agent's mailbox and its mail are deleted.
    Released {
        /// The provider's mailbox id.
        mailbox: String,
    },
    /// The orphan and its mail are deleted.
    Deleted {
        /// The provider's mailbox id.
        mailbox: String,
    },
}

/// One provider mailbox as an operator sees it: ids, times and counts,
/// never mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct MailboxView {
    /// The provider's mailbox id.
    pub id: String,
    /// Whose it is.
    pub ownership: MailboxOwnership,
    /// When the provider made it, when it says.
    pub created_at: Option<DateTime<Utc>>,
    /// How many messages it holds, when the provider says.
    pub message_count: Option<u64>,
    /// When its newest message arrived or went out.
    pub newest_mail: NewestMail,
}

/// Whose a provider mailbox is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MailboxOwnership {
    /// This environment's database records it, for this agent.
    ThisEnvironment {
        /// The agent.
        agent: MacroUserIdStr<'static>,
    },
    /// Another environment made it.
    OtherEnvironment {
        /// That environment.
        environment: String,
    },
    /// This environment made it a while ago and no row records it: safe to
    /// delete.
    Orphan,
    /// This environment made it moments ago and no row records it yet.
    Recording,
    /// Made before mailboxes were tagged and not in this database: it may be
    /// another environment's.
    Untagged,
}

impl MailboxOwnership {
    /// Its name in a listing.
    pub fn label(&self) -> &'static str {
        match self {
            Self::ThisEnvironment { .. } => "this-env",
            Self::OtherEnvironment { .. } => "other-env",
            Self::Orphan => "orphan",
            Self::Recording => "recording",
            Self::Untagged => "untagged",
        }
    }
}

/// A mailbox's newest message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum NewestMail {
    /// It holds none.
    None,
    /// It arrived or went out then.
    At {
        /// When.
        at: DateTime<Utc>,
    },
    /// Reading it failed.
    Unknown,
}

impl MailCommand {
    /// Its kind, for spans and tests.
    pub fn kind(&self) -> MailCommandKind {
        MailCommandKind::from(self)
    }

    /// The id it acts on, for spans. An agent's user id carries an email, so
    /// a release names none.
    pub fn target(&self) -> Option<String> {
        match self {
            Self::List {} | Self::Release { .. } => None,
            Self::DeleteOrphan { mailbox, .. } => Some(mailbox.clone()),
        }
    }
}

/// Why a [`MailCommand`] was not done, as email_service answers it: the same
/// JSON as the control plane's own error, which the harness maps it to.
/// Messages name mailbox ids, never an agent's user id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(
    tag = "error",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum MailAdminRefusal {
    /// The command is malformed or unconfirmed.
    #[error("{message}")]
    Invalid {
        /// What is wrong with it.
        message: String,
    },
    /// The mailbox does not exist.
    #[error("{message}")]
    NotFound {
        /// Which.
        message: String,
    },
    /// It is well formed but not allowed.
    #[error("{message}")]
    Refused {
        /// Why.
        message: String,
    },
    /// The mail provider failed.
    #[error("{message}")]
    Upstream {
        /// What failed.
        message: String,
    },
    /// The service failed; its logs say why.
    #[error("email_service failed")]
    Internal,
}
