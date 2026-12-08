//! The channel message reads that keep the search index in step with
//! Postgres: one message with its mentions, which hits are deleted, and the
//! ordered scan a backfill pages through.

use std::collections::HashMap;
use std::future::Future;

use channel_types::ChannelType;
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// A channel message with the channel facts its search document carries.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ChannelMessageInfo {
    /// Owning channel.
    pub channel_id: Uuid,
    /// Channel name, if the channel has one.
    pub name: Option<String>,
    /// Channel type.
    pub channel_type: ChannelType,
    /// Channel organization, if any.
    pub org_id: Option<i64>,
    /// Message id.
    pub message_id: Uuid,
    /// Thread root, when the message is a reply.
    pub thread_id: Option<Uuid>,
    /// Sender user id.
    pub sender_id: String,
    /// Author text of an imported message whose sender isn't a Macro user.
    pub imported_author: Option<String>,
    /// Message markup.
    pub content: String,
    /// When the message was created.
    pub created_at: DateTime<Utc>,
    /// When the message was last updated.
    pub updated_at: DateTime<Utc>,
    /// When the message was deleted, if it was.
    pub deleted_at: Option<DateTime<Utc>>,
}

/// Search-only projection; fallback author text is not a Macro sender identity.
#[derive(Debug, Clone)]
pub struct ChannelMessageForSearch {
    /// The message and its channel.
    pub message: ChannelMessageInfo,
    /// The message's mentions, each as `entity_type:entity_id`.
    pub mentions: Vec<String>,
}

/// One channel message and its stable search-backfill pagination key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelMessageBackfillRow {
    /// Owning channel (non-channel messages are excluded).
    pub channel_id: Uuid,
    /// Message to publish to search.
    pub message_id: Uuid,
    /// Original creation timestamp; ID breaks ties between messages.
    pub created_at: DateTime<Utc>,
}

/// One page of the channel message scan a search backfill walks.
#[derive(Debug, Clone, Copy)]
pub struct ChannelMessageBackfillPage<'a> {
    /// The most rows to return.
    pub limit: i64,
    /// The `(created_at, message_id)` of the last row already read.
    pub after: Option<(DateTime<Utc>, Uuid)>,
    /// `None` includes all channels, while `Some(&[])` includes none.
    pub channel_ids: Option<&'a [Uuid]>,
    /// `Some(true)` keeps only deleted messages, `Some(false)` only live ones.
    pub only_deleted: Option<bool>,
}

/// Reads channel messages for the search index.
pub trait ChannelMessageSearch: Send + Sync + 'static {
    /// Why a read failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The message in `channel_id` with its mentions, or `None` when no such
    /// message is in that channel.
    fn channel_message(
        &self,
        channel_id: Uuid,
        message_id: Uuid,
    ) -> impl Future<Output = Result<Option<ChannelMessageForSearch>, Self::Err>> + Send;

    /// Each message in `message_ids` that has a row, keyed by id, with its
    /// `deleted_at` when soft-deleted or `None` when live. Ids absent from the
    /// map have no row (hard-deleted or stale index entries) and should not
    /// be surfaced.
    fn message_deletion_states(
        &self,
        message_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, Option<DateTime<Utc>>>, Self::Err>> + Send;

    /// Channel messages in stable `(created_at, id)` order. Each page is a
    /// fresh read, not a snapshot: history committed behind the cursor needs
    /// another scoped run after the import commits. Repeating a run is safe
    /// because downstream indexing upserts by message ID.
    fn channel_messages_for_backfill(
        &self,
        page: ChannelMessageBackfillPage<'_>,
    ) -> impl Future<Output = Result<Vec<ChannelMessageBackfillRow>, Self::Err>> + Send;
}
