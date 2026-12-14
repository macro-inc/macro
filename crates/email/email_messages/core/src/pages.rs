//! Paging through a thread's messages newest first.

use chrono::{DateTime, Utc};
use email_types::service::message::ParsedSearchMessage;
use uuid::Uuid;

/// Where a newest-first read of a thread's messages stands: the sort key of
/// the last message it read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadMessageKey {
    /// The message's date, or when it was stored if it has none.
    pub date: DateTime<Utc>,
    /// The message's id, which orders messages with the same date.
    pub id: Uuid,
}

/// One page of a thread's messages, newest first.
#[derive(Debug)]
pub struct ThreadMessagesPage {
    /// The page's messages, newest first.
    pub messages: Vec<ParsedSearchMessage>,
    /// The key of the page's last message, which the next page reads after.
    pub last: Option<ThreadMessageKey>,
}
