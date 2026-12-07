//! Email search conditions a unified search carries.

/// The part of a message an [`EmailTextCondition`] matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailTextFields {
    /// Every field a search term matches.
    Any,
    /// The subject.
    Subject,
    /// The sender's name or address.
    From,
    /// The names and addresses of every recipient: To, Cc and Bcc.
    To,
    /// The names and addresses of the Cc recipients.
    Cc,
    /// The names and addresses of the Bcc recipients.
    Bcc,
}

/// A word or phrase every hit must, or must not, match in one part of the
/// message, by the same rules as a search term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailTextCondition {
    /// The part of the message the text is matched in.
    pub fields: EmailTextFields,
    /// The word or phrase.
    pub text: String,
    /// Whether a hit must not match it.
    pub exclude: bool,
}

/// Messages whose sender's address is one of `addresses`, exactly, never one
/// that only contains it or a display name holding it; or, with `exclude`,
/// from none of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailSenderCondition {
    /// The sender addresses, matched whole.
    pub addresses: Vec<String>,
    /// Whether a hit must be from none of them.
    pub exclude: bool,
}

/// A tag or provider label every hit's thread must, or must not, carry: any
/// of `labels` or of the tag options `tag_option_ids`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailLabelCondition {
    /// Provider labels, any of which counts.
    pub labels: Vec<String>,
    /// Tag option ids, any of which counts.
    pub tag_option_ids: Vec<String>,
    /// Whether a hit's thread must not carry one.
    pub exclude: bool,
}
