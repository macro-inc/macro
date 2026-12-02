use axum::Router;
use context::SearchHandlerState;
use search_service_core::adapters::SearchAdapters;

// Routes
pub mod search;

// Misc
pub mod context;
pub mod swagger;

/// Creates the public search router.
/// Exposes:
/// - POST / - unified search
/// - POST /simple - simple unified search
pub fn router<
    Adapters: SearchAdapters<IndexError = opensearch_client::error::OpensearchClientError>,
>() -> Router<SearchHandlerState<Adapters>> {
    search::router()
}
