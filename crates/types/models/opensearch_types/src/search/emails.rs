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

/// The mail of one sender narrowed to some of its threads. A message whose
/// sender is `address`, exactly, matches the `from:` condition only in one of
/// `thread_ids`; mail whose other sender address or name that condition
/// matches is not narrowed. The index sorts every match by a time it cannot
/// skip by, so a busy sender's newest threads are read elsewhere instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarrowedSender {
    /// The text of the `From` condition narrowed, as that condition carries it.
    pub condition_text: String,
    /// The sender's address, lowercased as the index stores it.
    pub address: String,
    /// The threads the sender's own mail may match in.
    pub thread_ids: Vec<String>,
}

impl NarrowedSender {
    /// Whether `condition` is the one narrowed.
    pub fn narrows(&self, condition: &EmailTextCondition) -> bool {
        condition.fields == EmailTextFields::From
            && !condition.exclude
            && condition.text == self.condition_text
    }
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

/// Which correspondent headers an autocomplete aggregation reads in `emails`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailCorrespondentRole {
    /// Message `sender` (`from:` / `-from:`).
    From,
    /// Message `recipients`, `cc`, and `bcc` (`to:` / `-to:`).
    To,
}

/// Bounded OpenSearch aggregation arguments for `from:` and `to:` suggestions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailCorrespondentAggregationArgs {
    /// Readable non-deleting inbox links (`link_id`).
    pub link_ids: Vec<String>,
    /// Which correspondent fields to match and aggregate.
    pub role: EmailCorrespondentRole,
    /// Trimmed non-empty search text typed after the operator.
    pub query: String,
    /// Maximum buckets requested per aggregated field.
    pub bucket_size: usize,
}

/// One aggregated correspondent address from the `emails` index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailCorrespondentBucket {
    /// Lowercased email address from `doc_values`.
    pub email: String,
    /// Number of matching message documents carrying this address.
    pub doc_count: u64,
    /// Most recent `sent_at_millis` among matching messages, when present.
    pub latest_sent_at_millis: Option<i64>,
}

/// Aggregated correspondent buckets together with whether OpenSearch hit its
/// collector timeout or task cancellation interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailCorrespondentAggregationResult {
    /// Merged buckets ordered by most recent sent timestamp, then count.
    pub buckets: Vec<EmailCorrespondentBucket>,
    /// True when OpenSearch returned `timed_out: true` or cancelled the task.
    pub timed_out: bool,
}

/// Bridges `noreply` and `no-reply` local-part prefixes once typing passes the
/// hyphen boundary (`nor`..`noreply` <-> `no-r`..`no-reply`).
pub fn noreply_spelling_variant(lower_query: &str) -> Option<String> {
    if lower_query.len() >= 3 && "noreply".starts_with(lower_query) {
        Some(format!("no-{}", &lower_query[2..]))
    } else if lower_query.len() >= 4 && "no-reply".starts_with(lower_query) {
        Some(format!("no{}", &lower_query[3..]))
    } else {
        None
    }
}

/// Minimum query gate before hitting OpenSearch for `from:` and `to:`
/// correspondent suggestions; shorter inputs rely on the in-memory local
/// people directory.
///
/// - `@domain`: no whitespace, and at least one `>= 3`-character alphanumeric
///   segment after `@` (skips `@a` and `@co`).
/// - `local@...`: no whitespace, and either `>= 2` alphanumeric characters
///   before `@` (`hr@`) or `>= 1` before `@` with `>= 3` total (`a@bc`).
/// - Non-`@`: `>= 3` alphanumeric characters and at least one `>= 3`-character
///   alphanumeric word (or `no-r`..`no-reply`, whose variant is `>= 3` chars).
pub fn has_min_correspondent_query_length(raw_query: &str) -> bool {
    let lower = raw_query.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }

    if lower.starts_with('@') {
        let domain = lower.trim_start_matches('@').trim();
        return !domain.is_empty()
            && !domain.chars().any(char::is_whitespace)
            && domain
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.chars().count() >= 3);
    }

    if let Some((local, _)) = lower.split_once('@') {
        if lower.chars().any(char::is_whitespace) {
            return false;
        }
        let local_alnum = local.chars().filter(|c| c.is_alphanumeric()).count();
        let total_alnum = lower.chars().filter(|c| c.is_alphanumeric()).count();
        return local_alnum >= 2 || (local_alnum >= 1 && total_alnum >= 3);
    }

    let total_alnum = lower.chars().filter(|c| c.is_alphanumeric()).count();
    total_alnum >= 3
        && (lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word.chars().count() >= 3)
            || noreply_spelling_variant(&lower).is_some())
}
