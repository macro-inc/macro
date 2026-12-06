//! Which stored messages notify as new mail, for Gmail's inbox sync and
//! Outlook's projection alike.

use chrono::{DateTime, Duration, Utc};

#[cfg(test)]
mod test;

/// How long before Macro stored it a message can be dated and still notify.
/// Gmail and Outlook date mail by when they received it, so older mail reached
/// the mailbox some other way: an import, or a move back from elsewhere. Mail
/// Macro syncs late after a short outage or during a long first import is
/// dated within it; unread mail from a gap longer than that syncs without a
/// notification.
const MAX_AGE_WHEN_STORED: Duration = Duration::days(7);

/// Whether a message that is new to Macro notifies as new mail, judged from
/// the stored row when Macro decides. Mail already read by then was read in
/// another app first, or is old mail imported or moved into the mailbox, and
/// mail dated more than [`MAX_AGE_WHEN_STORED`] before it was stored is old
/// mail too: neither notifies, so a provider-side import never raises one per
/// message.
pub(super) fn notifies_as_new_mail(
    is_read: bool,
    dated: Option<DateTime<Utc>>,
    stored_at: DateTime<Utc>,
) -> bool {
    !is_read && dated.is_none_or(|dated| stored_at - dated <= MAX_AGE_WHEN_STORED)
}
