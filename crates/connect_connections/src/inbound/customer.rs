//! The customer a request's key authenticated, as a handler argument.

use axum::{extract::FromRequestParts, http::StatusCode, http::request::Parts};
use uuid::Uuid;

/// The customer `connect_accounts`' key check authenticated: the id it put in
/// the request's extensions. Without one (a route outside that layer) the
/// answer is the layer's own refusal, a bare 401.
#[derive(Clone, Copy, Debug)]
pub struct CustomerId(pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for CustomerId {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Uuid>()
            .copied()
            .map(Self)
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}
