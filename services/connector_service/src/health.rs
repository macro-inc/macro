//! `GET /health` on both listeners. The router is merged only after every
//! startup check (the provider catalog's included) has passed, so it always
//! answers 200 and never calls the core: a load balancer's checks cost
//! nothing.

#[cfg(test)]
mod test;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;

const READY_BODY: &str = "healthy";

/// A router with only `GET /health`, to merge into each listener's router.
pub fn router() -> Router {
    Router::new().route("/health", get(|| async { (StatusCode::OK, READY_BODY) }))
}
