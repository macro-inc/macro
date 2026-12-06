//! Arguments and results of the channel content search.

use search_cursor_types::SearchCursorOption;

use super::model::SearchHit;

/// Args for the dedicated channel content search endpoint.
#[derive(Debug, Default, Clone)]
pub struct ChannelSearchArgs {
    /// The searching user; hits are limited to what they can read.
    pub user_id: String,
    /// Hits per page; one extra is fetched to detect a next page.
    pub page_size: u32,
    /// `exact`, `partial` or `regexp`.
    pub match_type: String,
    /// Where to resume a previous page.
    pub cursor: SearchCursorOption,
    /// Terms to match in message content.
    pub terms: Vec<String>,
    /// Channels to search; access comes from this list.
    pub channel_ids: Vec<String>,
    /// Restricts hits to these threads when non-empty.
    pub thread_ids: Vec<String>,
    /// Restricts hits to messages mentioning these ids when non-empty.
    pub mentions: Vec<String>,
    /// Restricts hits to these senders when non-empty.
    pub sender_ids: Vec<String>,
    /// Order of the hits.
    pub sort_mode: ChannelSortMode,
}

/// One page of channel content search.
pub struct ChannelSearchResults {
    /// The hits of this page.
    pub hits: Vec<SearchHit>,
    /// Cursor for the next page, or done.
    pub next_cursor: SearchCursorOption,
    /// Total matching messages, as OpenSearch counted them.
    pub total: i64,
}

/// Sort mode for the channel content endpoint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ChannelSortMode {
    /// Sort by sent_at/updated_at (millis), entity_id as tiebreaker.
    #[default]
    Message,
    /// Sort by thread_id, message_id as tiebreaker.
    Thread,
}
