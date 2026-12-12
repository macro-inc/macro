use crate::api::context::SearchHandlerState;
use axum::{
    Json, Router,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use name_search::NameSearchError;
use opensearch_client::error::OpensearchClientError;
use search_service_core::adapters::SearchAdapters;
use search_service_core::admission::AdmissionRefusal;
use search_service_core::email_search::EmailFilterRejection;
use shared_types::response::ErrorResponse;

pub(in crate::api) mod filter;
pub(in crate::api) mod simple_calendar_event;
pub(in crate::api) mod simple_call_record;
pub(in crate::api) mod simple_channel;
pub(in crate::api) mod simple_chat;
pub(in crate::api) mod simple_document;
pub(in crate::api) mod simple_project;
pub mod simple_unified;

pub(in crate::api) mod sources;
#[cfg(test)]
pub(in crate::api::search) mod test_support;

pub fn router<
    Adapters: SearchAdapters<IndexError = opensearch_client::error::OpensearchClientError>,
>() -> Router<SearchHandlerState<Adapters>> {
    Router::new().route("/", post(simple_unified::handler))
}

#[derive(thiserror::Error, Debug)]
pub enum SearchError {
    /// No user id found in user context
    #[error("no user id found in user context")]
    NoUserId,
    /// The endpoint only accepts internal service authentication.
    #[error("internal access required")]
    InternalAccessRequired,
    /// Invalid macro user id. The id stays out of the message, which error
    /// events record: a user id is an email address.
    #[error("invalid macro user id")]
    InvalidUserId,
    /// Invalid page size
    #[error("page_size must be between 0 and 100")]
    InvalidPageSize,
    /// The query holds no search term
    #[error("query must not be empty")]
    EmptyQuery,
    /// Query expands into too many search terms
    #[error("query has too many terms (max 50)")]
    TooManyTerms,
    /// The query's operators leave no word, and a kind it searches needs one
    #[error(
        "type a word to search for beside the operators; only a search of email, or of a sender's messages and calls, runs on operators alone"
    )]
    OperatorsNeedAWord,
    /// Too many `in:#` channel names in one query
    #[error("a search names at most {0} channels with in:#")]
    TooManyChannelNames(usize),
    /// Too many people's names after `from:`, `assignee:` or `author:`
    #[error("a search holds at most {0} distinct names across from:, assignee: and author:")]
    TooManyPersonNames(usize),
    /// Two `from:` in a search of calls, which can't require two speakers
    #[error("a call search names one speaker with from:; join several with OR")]
    SpeakersDontCombine,
    /// `type:` names a file type and a kind of document by its sub type (a
    /// task, a snippet or a skill), which one document filter can't join
    #[error(
        "type: can't join a file type (type:pdf) with tasks, snippets or skills; search for them separately"
    )]
    TypesDontCombine,
    /// No query or terms provided
    #[error("query or terms must be provided")]
    NoQueryOrTermsProvided,
    /// No channel IDs provided
    #[error("at least one channel_id must be provided")]
    NoChannelIds,
    #[error("searching with an invalid cursor")]
    /// Searching with an invalid cursor
    InvalidCursor,
    /// A CRM company filter id was not a valid UUID
    #[error("invalid crm company id: {0}")]
    InvalidCrmCompanyId(String),
    /// An agent-session filter is not a UUID.
    #[error("invalid agent session id: {0}")]
    InvalidAgentSessionId(String),
    /// A channel filter id is not a UUID.
    #[error("invalid channel id: {0}")]
    InvalidChannelId(String),
    /// A channel type filter is not a known channel type.
    #[error("invalid channel type: {0}")]
    InvalidChannelType(String),
    /// An email filter search cannot apply, rejected rather than ignored
    #[error("email_filters.{0} is not supported by search")]
    UnsupportedEmailFilter(&'static str),
    /// Too many Drive folders in one email search
    #[error("email_filters.project_ids takes at most {0} folders")]
    TooManyEmailProjects(usize),

    #[error("time_zone must be an IANA time zone name, such as America/New_York")]
    InvalidTimeZone,
    /// The caller's other searches held every slot of its lane until the wait
    /// ran out
    #[error("too many of your searches are running at once; retry with fewer at once")]
    Busy,
    /// The account's user API keys used their search allowance
    #[error(
        "search rate limit reached for this account's API keys; retry after {retry_after_seconds}s"
    )]
    RateLimited { retry_after_seconds: u64 },
    /// Correspondent autocomplete exceeded its server timeout
    #[error("correspondent suggestion lookup timed out")]
    CorrespondentLookupTimedOut,
    /// Opensearch error occurred
    #[error("unable to search")]
    Search(#[from] OpensearchClientError),
    /// Name search error occurred
    #[error("unable to name search")]
    NameSearch(#[from] NameSearchError),
    /// Internal error occurred
    #[error("internal error")]
    InternalError(#[from] anyhow::Error),
}

impl From<AdmissionRefusal> for SearchError {
    fn from(refusal: AdmissionRefusal) -> Self {
        match refusal {
            AdmissionRefusal::Busy => SearchError::Busy,
            AdmissionRefusal::RateLimited {
                retry_after_seconds,
            } => SearchError::RateLimited {
                retry_after_seconds,
            },
        }
    }
}

impl From<EmailFilterRejection> for SearchError {
    fn from(rejection: EmailFilterRejection) -> Self {
        match rejection {
            EmailFilterRejection::Unsupported(field) => SearchError::UnsupportedEmailFilter(field),
            EmailFilterRejection::TooManyProjects(limit) => {
                SearchError::TooManyEmailProjects(limit)
            }
        }
    }
}

/// How soon a caller refused as busy may search again: by then one of its
/// running searches has usually finished.
const BUSY_RETRY_AFTER_SECONDS: &str = "1";

impl IntoResponse for SearchError {
    fn into_response(self) -> Response {
        let status_code = match self {
            SearchError::NoUserId
            | SearchError::InternalAccessRequired
            | SearchError::InvalidUserId => StatusCode::UNAUTHORIZED,
            SearchError::InvalidPageSize
            | SearchError::EmptyQuery
            | SearchError::TooManyTerms
            | SearchError::OperatorsNeedAWord
            | SearchError::TooManyChannelNames(_)
            | SearchError::TooManyPersonNames(_)
            | SearchError::SpeakersDontCombine
            | SearchError::TypesDontCombine
            | SearchError::InvalidCursor
            | SearchError::InvalidCrmCompanyId(_)
            | SearchError::InvalidAgentSessionId(_)
            | SearchError::InvalidChannelId(_)
            | SearchError::InvalidChannelType(_)
            | SearchError::UnsupportedEmailFilter(_)
            | SearchError::TooManyEmailProjects(_)
            | SearchError::InvalidTimeZone
            | SearchError::NoQueryOrTermsProvided
            | SearchError::NoChannelIds => StatusCode::BAD_REQUEST,
            SearchError::NameSearch(NameSearchError::IncompatibleCursor) => StatusCode::BAD_REQUEST,
            SearchError::Busy | SearchError::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            SearchError::CorrespondentLookupTimedOut
            | SearchError::NameSearch(NameSearchError::TimedOut) => StatusCode::GATEWAY_TIMEOUT,
            SearchError::Search(_) | SearchError::NameSearch(_) | SearchError::InternalError(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };

        let retry_after = match &self {
            SearchError::Busy => Some(BUSY_RETRY_AFTER_SECONDS.to_string()),
            SearchError::RateLimited {
                retry_after_seconds,
            } => Some(retry_after_seconds.to_string()),
            _ => None,
        };
        let body = Json(ErrorResponse {
            message: self.to_string().into(),
        });
        match retry_after {
            Some(seconds) => (status_code, [(header::RETRY_AFTER, seconds)], body).into_response(),
            None => (status_code, body).into_response(),
        }
    }
}
