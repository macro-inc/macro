//! Self-serve signup: a company makes its own account and first key, from an
//! email address alone, in a browser or with one curl call. Connect then mails
//! the address a link that proves it (`email_verification`); until it's
//! followed, the key manages the account but can't reach users' tools.

use std::net::IpAddr;

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use connect_client::wire::{ErrorResponse, SignedUp, SignupRequest};

use super::{accounts, axum_router::ApiState};
use crate::domain::{Signup, SignupError};
use connect_core::inbound::api_error;

pub mod page;

type Failure = (StatusCode, Json<ErrorResponse>);

fn error(status: StatusCode, code: &str) -> Failure {
    (
        status,
        Json(ErrorResponse {
            error: code.to_owned(),
        }),
    )
}

/// The client's IP: the last X-Forwarded-For entry, which the load balancer
/// appends. Without one, every such request shares the `unknown` bucket.
fn client_ip(headers: &HeaderMap) -> String {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(',').next())
        .and_then(|entry| entry.trim().parse::<IpAddr>().ok())
        .map_or_else(|| "unknown".to_owned(), |ip| ip.to_string())
}

fn closed(api: &ApiState) -> bool {
    api.signup_daily_limit.is_none()
}

/// Signs up through the service and answers with the account, as the API
/// shows it.
async fn create(api: &ApiState, ip: &str, request: SignupRequest) -> Result<SignedUp, Failure> {
    let limit = api
        .signup_daily_limit
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let signup = Signup {
        email: request.email,
        name: request.name,
        redirect_origins: request.redirect_origins,
    };
    match api.service.sign_up(signup, ip, &api.limiter, limit).await {
        Ok(signed) => Ok(SignedUp {
            account: accounts::account(&signed.customer),
            key: accounts::api_key(signed.key, None),
            secret: signed.secret.as_str().to_owned(),
        }),
        Err(SignupError::Limited) => Err(error(StatusCode::TOO_MANY_REQUESTS, "signup_limit")),
        Err(SignupError::Failed(failed)) => Err(api_error(failed)),
    }
}

fn content_type(headers: &HeaderMap) -> String {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// A form body's fields, in order; a field may repeat.
fn form_fields(body: &[u8]) -> Vec<(String, String)> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

fn field<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// A signup request from a JSON or form-encoded body.
fn parse_request(headers: &HeaderMap, body: &[u8]) -> Option<SignupRequest> {
    match content_type(headers).as_str() {
        "application/json" => serde_json::from_slice(body).ok(),
        "application/x-www-form-urlencoded" => {
            let fields = form_fields(body);
            Some(SignupRequest {
                // `curl -d email=a+b@c.example` sends the plus unescaped, which a
                // form body reads as a space. No address has a bare space, so
                // one inside it can only have been a plus.
                email: field(&fields, "email")?.trim().replace(' ', "+"),
                name: field(&fields, "name").map(str::to_owned),
                redirect_origins: fields
                    .iter()
                    .filter(|(key, _)| key == "redirect_origin")
                    .map(|(_, value)| value.clone())
                    .collect(),
            })
        }
        _ => None,
    }
}

#[utoipa::path(post, path = "/v1/signup", request_body(content = SignupRequest, description = "JSON, or the same fields form-encoded (`curl -d email=...`), where `redirect_origin` may repeat. Only `email` is required; `name` defaults to it."), description = "Creates an account and its first key, and mails the account email a single-use link that works for 24 hours. Until the link is followed, `account.email_verified` is false and the key gets 403 `email_unverified` from connect sessions, token export, and the MCP gateway; the account routes work, and `POST /v1/account/email/verification` sends a new link. A link that can't be mailed doesn't fail the signup.", responses((status = 201, body = SignedUp, description = "The first key's secret is shown once; a confirmation link is on its way"), (status = 400, body = ErrorResponse, description = "invalid_request, invalid_billing_email, invalid_name, or invalid_redirect_origin"), (status = 404, body = ErrorResponse, description = "Signup is closed"), (status = 429, body = ErrorResponse, description = "signup_limit")))]
pub(crate) async fn signup(
    State(api): State<ApiState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<SignedUp>), Failure> {
    if closed(&api) {
        return Err(error(StatusCode::NOT_FOUND, "not_found"));
    }
    let request = parse_request(&headers, &body)
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "invalid_request"))?;
    create(&api, &client_ip(&headers), request)
        .await
        .map(|signed| (StatusCode::CREATED, Json(signed)))
}

async fn signup_form(State(api): State<ApiState>) -> Response {
    if closed(&api) {
        return StatusCode::NOT_FOUND.into_response();
    }
    Html(page::form(None, "", api.public_base.as_str())).into_response()
}

/// The browser form: `email`, and the honeypot `website` that people leave empty.
async fn submit_form(State(api): State<ApiState>, headers: HeaderMap, body: Bytes) -> Response {
    if closed(&api) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let base = api.public_base.as_str();
    let fields = form_fields(&body);
    let email = field(&fields, "email").unwrap_or_default();
    let refused = |status: StatusCode, code: &str| {
        (status, Html(page::form(Some(code), email, base))).into_response()
    };
    if field(&fields, "website").is_some_and(|website| !website.is_empty()) {
        return refused(StatusCode::BAD_REQUEST, "invalid_request");
    }
    let request = SignupRequest {
        email: email.to_owned(),
        name: None,
        redirect_origins: Vec::new(),
    };
    match create(&api, &client_ip(&headers), request).await {
        Ok(signed) => Html(page::created(&signed, base)).into_response(),
        Err((status, Json(body))) => refused(status, &body.error),
    }
}

/// Signup's public routes. They answer 404 while signup is closed. The
/// router's state holds the per-IP limiter both share.
pub(crate) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/v1/signup", post(signup))
        .route("/signup", get(signup_form).post(submit_form))
}
