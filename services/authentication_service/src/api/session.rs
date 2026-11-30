// login via session
// generate session via refresh token
use axum::{
    Router,
    routing::{get, post},
};
use tower::ServiceBuilder;
use tower_cookies::CookieManagerLayer;

use crate::api::context::ApiContext;

pub(in crate::api) mod code_challenge;
pub(in crate::api) mod session_creation;
pub(in crate::api) mod session_login;

pub fn router() -> Router<ApiContext> {
    Router::new()
        .route(
            "/login",
            post(session_login::verified_handler)
                .layer(ServiceBuilder::new().layer(CookieManagerLayer::new())),
        )
        .route(
            "/login/{session_code}",
            get(session_login::handler)
                .layer(ServiceBuilder::new().layer(CookieManagerLayer::new())),
        )
        .route("/", post(session_creation::handler))
}
