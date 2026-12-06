//! A self-serve customer proves its account email (the rules are in
//! `domain::service::verification`): asking for a new link, and the page the
//! mailed link opens. Until the email is proven the gateway routes answer
//! 403 `email_unverified` (see `require_verified_email`).
//!
//! The token is read from the query and handed to the service; neither it
//! nor the link is ever logged.

use askama::Template;
use axum::{
    Extension, Json, Router,
    extract::{RawQuery, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use connect_client::wire::ErrorResponse;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    axum_router::ApiState,
    filters::{self, render},
};
use crate::domain::{ResendError, service::error_kind};
use connect_core::inbound::api_error;
use connect_site::render::bare;

type Failure = (StatusCode, Json<ErrorResponse>);

fn failure(status: StatusCode, code: &str) -> Failure {
    (
        status,
        Json(ErrorResponse {
            error: code.to_owned(),
        }),
    )
}

#[utoipa::path(post, path = "/v1/account/email/verification", responses((status = 202, description = "`{\"status\": \"sent\"}`: a new link is on its way to the account email; it works for 24 hours and once"), (status = 401), (status = 409, body = ErrorResponse, description = "email_verified: already proven; billing_email_required: no email to prove; mail_not_configured"), (status = 429, body = ErrorResponse, description = "verification_limit: three links an hour"), (status = 502, body = ErrorResponse, description = "mail_failed: the mail could not be sent; try again later")), security(("customer_key" = [])))]
pub(crate) async fn resend(
    State(api): State<ApiState>,
    Extension(customer_id): Extension<Uuid>,
) -> Result<(StatusCode, Json<Value>), Failure> {
    match api.service.resend_verification(customer_id).await {
        Ok(()) => Ok((StatusCode::ACCEPTED, Json(json!({"status": "sent"})))),
        Err(ResendError::EmailVerified) => Err(failure(StatusCode::CONFLICT, "email_verified")),
        Err(ResendError::NoEmail) => Err(failure(StatusCode::CONFLICT, "billing_email_required")),
        Err(ResendError::Limited) => {
            Err(failure(StatusCode::TOO_MANY_REQUESTS, "verification_limit"))
        }
        Err(ResendError::MailFailed) => Err(failure(StatusCode::BAD_GATEWAY, "mail_failed")),
        Err(ResendError::Other(error)) => Err(api_error(error)),
    }
}

/// The page the mailed link opens. Whatever is wrong with the token, the
/// answer is the same 400 page.
async fn verify(State(api): State<ApiState>, RawQuery(query): RawQuery) -> Response {
    let token = query.as_deref().and_then(|query| {
        url::form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == "token")
            .map(|(_, value)| zeroize::Zeroizing::new(value.into_owned()))
    });
    let token = token.as_deref().map_or("", String::as_str);
    match api.service.verify_email(token).await {
        Ok(true) => no_store(StatusCode::OK, confirmed_page()),
        Ok(false) => no_store(
            StatusCode::BAD_REQUEST,
            expired_page(api.public_base.as_str()),
        ),
        Err(error) => {
            tracing::error!(error.kind = error_kind(&error), "email verification failed");
            no_store(StatusCode::INTERNAL_SERVER_ERROR, failed_page())
        }
    }
}

/// The token is in the URL, so the page is neither cached nor leaked onward.
fn no_store(status: StatusCode, page: String) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(page),
    )
        .into_response()
}

#[derive(Template)]
#[template(path = "verification_confirmed.html")]
struct Confirmed;

fn confirmed_page() -> String {
    bare("Email confirmed", &render(&Confirmed))
}

#[derive(Template)]
#[template(path = "verification_expired.html")]
struct Expired<'a> {
    base: &'a str,
}

fn expired_page(base: &str) -> String {
    bare("This link expired", &render(&Expired { base }))
}

#[derive(Template)]
#[template(path = "verification_failed.html")]
struct Failed;

fn failed_page() -> String {
    bare("Couldn't confirm", &render(&Failed))
}

/// The page the mailed link opens.
pub(crate) fn routes() -> Router<ApiState> {
    Router::new().route("/verify", get(verify))
}

#[cfg(test)]
mod test;
