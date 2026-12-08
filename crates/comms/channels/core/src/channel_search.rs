//! Channel reads for search: which channels a user may search, the caller's
//! history with the channels a search hit, and whether a channel still exists
//! for the search indexer.

use std::collections::HashMap;
use std::future::Future;

use uuid::Uuid;

use crate::models::ChannelHistoryInfo;

/// Channel reads for search and the search indexer.
pub trait ChannelSearchReads: Send + Sync + 'static {
    /// Why a read failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Whether the channel's row exists.
    fn channel_exists(
        &self,
        channel_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// The channels `user_id` takes part in and has not left, newest first.
    fn user_channel_ids(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;

    /// Each existing channel of `channel_ids` with `user_id`'s view and
    /// interaction times on it. Channels that no longer exist are absent.
    fn channel_history_info(
        &self,
        user_id: &str,
        channel_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, ChannelHistoryInfo>, Self::Err>> + Send;
}
