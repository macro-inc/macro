use axum::{Router, routing::post};

use crate::api::ApiContext;

mod stripe_inbox_replay;

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/stripe_inbox/replay", post(stripe_inbox_replay::handler))
        .route(
            "/stripe_inbox/replay_dead",
            post(stripe_inbox_replay::replay_dead_handler),
        )
}
