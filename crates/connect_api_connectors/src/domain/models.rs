//! What a Slack Home shows, and what its disconnect link names.

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Tool calls kept per connection; older ones are deleted as new ones come.
pub const KEPT_CALLS: i64 = 50;
/// Tool calls a Home shows.
pub const SHOWN_CALLS: i64 = 10;

/// One tool call an agent made: never its arguments or its result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    pub tool: String,
    pub ok: bool,
    pub called_at: DateTime<Utc>,
}

/// What a user's Home shows about their Slack connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HomeState {
    pub connection_id: Uuid,
    pub customer_name: String,
    pub connected_at: DateTime<Utc>,
    pub needs_reauth: bool,
    /// Newest first, at most [`SHOWN_CALLS`].
    pub calls: Vec<ToolCall>,
}

/// The connection a disconnect link belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedConnection {
    pub customer_id: Uuid,
    pub customer_name: String,
    pub external_user_id: String,
}
