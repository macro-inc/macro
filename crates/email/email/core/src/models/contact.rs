use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// Default maximum recipients returned by email recipient frecency scoring.
pub const DEFAULT_EMAIL_RECIPIENT_SCORE_LIMIT: usize = 500;
/// Hard cap on recipients returned by email recipient frecency scoring.
pub const MAX_EMAIL_RECIPIENT_SCORE_LIMIT: usize = 500;
/// Maximum total recent sent non-draft messages read across all accessible
/// inboxes in one frecency query (divided evenly across accessible inboxes).
pub const EMAIL_RECIPIENT_SCORE_TOTAL_MESSAGE_BUDGET: usize = 2_000;
/// Maximum accessible inboxes aggregated in one frecency query.
pub const MAX_EMAIL_RECIPIENT_SCORE_INBOXES: usize = 20;

/// Sent-mail correspondence score for one recipient across a viewer's
/// accessible inboxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailRecipientScore {
    /// Canonical Macro user identity (`macro|<lowercase email>`).
    pub user_id: MacroUserIdStr<'static>,
    /// Exponential-decay effective correspondence timestamp in Unix
    /// milliseconds (30-day half-life; `To` weighted 1.0, `Cc`/`Bcc` 0.5).
    /// Larger values rank higher in email recipient suggestions.
    pub frecency_ms: i64,
    /// Timestamp in Unix milliseconds of the most recent sent message to this
    /// recipient within the bounded sent-message window.
    pub last_sent_ms: i64,
}

/// Raw per-address sent-mail score returned by the repository before
/// canonical identity parsing and automated-address filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEmailRecipientScore {
    /// Lowercase recipient email address.
    pub email: String,
    /// Exponential-decay effective correspondence timestamp in Unix
    /// milliseconds.
    pub frecency_ms: i64,
    /// Timestamp in Unix milliseconds of the most recent sent message.
    pub last_sent_ms: i64,
}

#[derive(Debug, Clone)]
pub struct Contact {
    pub id: Uuid,
    #[allow(unused)]
    pub thread_id: Uuid,
    pub link_id: Uuid,
    pub name: Option<String>,
    pub email_address: Option<String>,
    pub sfs_photo_url: Option<String>,
}

/// Contact information for a message sender or recipient.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContactInfo {
    /// Email address of the contact.
    pub email: String,
    /// Display name of the contact.
    pub name: Option<String>,
    /// Profile photo URL of the contact.
    pub photo_url: Option<String>,
}

/// The type of recipient for a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipientType {
    /// To recipient.
    To,
    /// Cc recipient.
    Cc,
    /// Bcc recipient.
    Bcc,
}
