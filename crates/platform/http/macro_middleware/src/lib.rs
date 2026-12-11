use axum::{
    body::Body,
    extract::Request,
    http::{Method, Response, StatusCode},
    middleware::Next,
    response::IntoResponse,
};
use tracing::Instrument;

#[cfg(feature = "cloud_storage")]
pub mod cloud_storage;

#[cfg(feature = "tracking")]
pub mod tracking;

#[cfg(feature = "cloud_storage")]
mod error_handler;

/// Wraps all POST/PUT/PATCH/DELETE requests in a tokio task to prevent failure in the event the
/// connection is terminated. The task keeps the request's span and its
/// `agent_correlation` attribution.
pub async fn connection_drop_prevention_handler(req: Request, next: Next) -> Response<Body> {
    match req.method() {
        &Method::PUT | &Method::POST | &Method::PATCH | &Method::DELETE => {
            let task = agent_attribution::context::capture(next.run(req).in_current_span());
            match tokio::task::spawn(task).await {
                Ok(response) => response,
                // A panic unwinds the request as it would have inline, never
                // recovered (CS-57): the handler must not panic.
                Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
                Err(_) => {
                    tracing::error!("request task was cancelled before it answered");
                    StatusCode::SERVICE_UNAVAILABLE.into_response()
                }
            }
        }
        _ => next.run(req).await,
    }
}

#[cfg(test)]
mod test;
