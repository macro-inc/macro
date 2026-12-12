#![deny(missing_docs)]
//! This crate contains queries to search over macro db entities by their name

mod channel;
mod chat;
mod highlight;

pub use channel::{ChannelNameSearchScope, search_channel_names};
pub use chat::search_chat_names;
pub use highlight::highlight_name;
pub use opensearch_types::SearchEntityType;
use search_cursor_types::{PaginatedResult, SearchCursorAttributes};
/// Escapes special regex characters in a search term
pub fn escape_regex(term: &str) -> String {
    let special_chars = [
        '\\', '.', '+', '*', '?', '(', ')', '[', ']', '{', '}', '^', '$', '|',
    ];
    let mut escaped = String::with_capacity(term.len() * 2);
    for c in term.chars() {
        if special_chars.contains(&c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Escapes `LIKE` wildcards in a search term so it matches literally.
pub fn escape_like(term: &str) -> String {
    let mut escaped = String::with_capacity(term.len() * 2);
    for c in term.chars() {
        if matches!(c, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Errors for name search crate
#[derive(Debug, thiserror::Error)]
pub enum NameSearchError {
    /// Database error
    #[error("database error occurred")]
    DatabaseError(#[from] sqlx::Error),
    /// Empty search term
    #[error("empty search term provided")]
    EmptySearchTerm,
    /// Empty ids provided with ids only set to true
    #[error("empty ids provided with ids only set to true")]
    EmptyIdsWithIdsOnly,
    /// Cursor variant doesn't match this search method.
    #[error("incompatible cursor variant for name search")]
    IncompatibleCursor,
    /// The statement ran past its time limit and was cancelled.
    #[error("name search ran out of time")]
    TimedOut,
}

/// Postgres cancelled the statement: it ran past its `statement_timeout`.
const QUERY_CANCELED: &str = "57014";

/// Records how a name search ended on the current span. Running out of time
/// is an outcome unified search handles, so only another failure is logged
/// as an error.
fn record_search_outcome<T>(result: &Result<T, NameSearchError>) {
    let outcome = match result {
        Ok(_) => "found",
        Err(NameSearchError::TimedOut) => "timed_out",
        Err(error) => {
            tracing::error!(error = %error, "name search failed");
            "failed"
        }
    };
    tracing::Span::current().record("outcome", outcome);
}

/// [`NameSearchError::TimedOut`] for a statement Postgres cancelled, else the
/// database error.
fn database_error(error: sqlx::Error) -> NameSearchError {
    match &error {
        sqlx::Error::Database(database) if database.code().as_deref() == Some(QUERY_CANCELED) => {
            NameSearchError::TimedOut
        }
        _ => NameSearchError::DatabaseError(error),
    }
}

/// Name search result match
#[derive(Debug, Clone, serde::Serialize)]
pub struct NameSearchResult {
    /// The id of the entity
    pub entity_id: uuid::Uuid,
    /// The type of the entity
    pub entity_type: SearchEntityType,
    /// The name that was matched
    pub name: String,
    /// The timestamp used for cursor-based pagination
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl SearchCursorAttributes for NameSearchResult {
    fn entity_id(&self) -> uuid::Uuid {
        self.entity_id
    }

    fn updated_at(&self) -> chrono::DateTime<chrono::Utc> {
        self.updated_at
    }
}
