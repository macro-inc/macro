//! `GET /health` on both listeners. It answers from a value fixed at startup
//! and never calls the core, so a load balancer's checks cost nothing.

#[cfg(test)]
mod test;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;

/// What the health route reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// Every startup check passed, the catalog check included.
    Ready,
    /// TEMPORARY (`CONNECTOR_TEMPORARY_SKIP_CORE_CHECK`, local only): the
    /// catalog check was skipped because the core is still a stub, so the
    /// service must not report healthy. Delete with that flag.
    CoreUnchecked,
}

const READY_BODY: &str = "healthy";
const CORE_UNCHECKED_BODY: &str = "unhealthy: the catalog check was skipped \
    (CONNECTOR_TEMPORARY_SKIP_CORE_CHECK); the core is still a stub";

/// A router with only `GET /health`, to merge into each listener's router.
pub fn router(health: Health) -> Router {
    Router::new().route("/health", get(move || answer(health)))
}

async fn answer(health: Health) -> (StatusCode, &'static str) {
    match health {
        Health::Ready => (StatusCode::OK, READY_BODY),
        Health::CoreUnchecked => (StatusCode::SERVICE_UNAVAILABLE, CORE_UNCHECKED_BODY),
    }
}
