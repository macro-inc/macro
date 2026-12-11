pub(in crate::api) mod edit_thread;
pub(in crate::api) mod get_thread_access_level;
pub(in crate::api) mod get_thread_channel_shares;

use crate::api::context::ApiContext;
use axum::Router;
use axum::routing::{get, patch};

pub fn router() -> Router<ApiContext> {
    Router::new()
        // No ensure_thread_exists: it would run, and write, before the handler
        // authenticates. The handler creates the share permission itself.
        .route("/{thread_id}", patch(edit_thread::edit_thread_handler))
        .route(
            "/{thread_id}/channel-shares",
            get(get_thread_channel_shares::handler),
        )
}
