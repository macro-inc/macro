use axum::{
    Router,
    routing::{get, post},
};

use crate::api::ApiContext;

use super::user::post_get_names;

// needs to be public in api crate for swagger
mod artifact_credential;
mod post_get_existing_users;
mod stripe_inbox_replay;

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route("/artifact_credential", post(artifact_credential::handler))
        .route("/get_names", post(post_get_names::handler_internal))
        .route("/get_existing_users", get(post_get_existing_users::handler))
        .route("/stripe_inbox/replay", post(stripe_inbox_replay::handler))
        .route(
            "/stripe_inbox/replay_dead",
            post(stripe_inbox_replay::replay_dead_handler),
        )
}
