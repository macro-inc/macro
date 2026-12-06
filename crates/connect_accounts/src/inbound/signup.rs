//! Self-serve signup: a company makes its own account and first key, from an
//! email address alone, in a browser or with one curl call. Connect then mails
//! the address a link that proves it (`email_verification`); until it's
//! followed, the key manages the account but can't reach users' tools.

use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Instant,
};

use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use chrono::{Duration, Utc};
use connect_client::wire::{ErrorResponse, SignedUp, SignupRequest};

use crate::{
    domain as domain_accounts,
    domain::NewCustomer,
    inbound::{AccountsState, accounts, email_verification},
};
use connect_core::{domain::Error, inbound::api_error};

pub mod page;

/// Accounts one client IP may create per rolling hour.
const ACCOUNTS_PER_IP_PER_HOUR: usize = 5;
/// The rolling window `ACCOUNTS_PER_IP_PER_HOUR` counts over.
const IP_WINDOW: std::time::Duration = std::time::Duration::from_secs(60 * 60);
/// Self-serve accounts one billing email may have created in the last 24 hours.
const ACCOUNTS_PER_EMAIL_PER_DAY: u64 = 3;

type Failure = (StatusCode, Json<ErrorResponse>);

fn error(status: StatusCode, code: &str) -> Failure {
    (
        status,
        Json(ErrorResponse {
            error: code.to_owned(),
        }),
    )
}

/// The accounts each client IP created within the last `IP_WINDOW`, in memory.
/// Only IPs that created an account are kept, and old entries are pruned on
/// every record, so it holds at most a window's worth of signups.
#[derive(Default)]
pub struct IpLimiter {
    created: Mutex<HashMap<String, Vec<Instant>>>,
}

impl IpLimiter {
    fn allows(&self, ip: &str) -> bool {
        let created = self
            .created
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        created.get(ip).is_none_or(|times| {
            times
                .iter()
                .filter(|time| time.elapsed() < IP_WINDOW)
                .count()
                < ACCOUNTS_PER_IP_PER_HOUR
        })
    }

    fn record(&self, ip: &str) {
        let mut created = self
            .created
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        created.retain(|_, times| {
            times.retain(|time| time.elapsed() < IP_WINDOW);
            !times.is_empty()
        });
        created
            .entry(ip.to_owned())
            .or_default()
            .push(Instant::now());
    }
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

fn closed(state: &AccountsState) -> bool {
    state.signup_daily_limit.is_none()
}

/// Validates, applies the limits, and creates the account.
async fn create(
    state: &AccountsState,
    limiter: &IpLimiter,
    ip: &str,
    request: SignupRequest,
) -> Result<SignedUp, Failure> {
    let limit = state
        .signup_daily_limit
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let email = domain_accounts::valid_billing_email(&request.email).map_err(api_error)?;
    let name = domain_accounts::valid_name(
        request
            .name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(&email),
    )
    .map_err(api_error)?;
    request
        .redirect_origins
        .iter()
        .try_for_each(|origin| connect_core::domain::models::validate_origin(origin))
        .map_err(api_error)?;

    let too_many = || error(StatusCode::TOO_MANY_REQUESTS, "signup_limit");
    if !limiter.allows(ip) {
        return Err(too_many());
    }
    let since = Utc::now() - Duration::hours(24);
    let accounts_port = &state.accounts;
    if accounts_port
        .signups_by_email_since(&email, since)
        .await
        .map_err(api_error)?
        >= ACCOUNTS_PER_EMAIL_PER_DAY
    {
        return Err(too_many());
    }
    if accounts_port
        .signups_since(since)
        .await
        .map_err(api_error)?
        >= u64::from(limit)
    {
        return Err(too_many());
    }

    let customer = NewCustomer {
        name,
        redirect_origins: request.redirect_origins,
        billing_email: Some(email),
        self_serve: true,
    };
    let (id, secret) = accounts::provision(state, &customer)
        .await
        .map_err(api_error)?;
    limiter.record(ip);
    // The account stands even when the link can't be sent: it stays unproven,
    // and its key asks for another link.
    if let Some(email) = &customer.billing_email
        && let Err(error) = email_verification::send(state, id, email).await
    {
        tracing::warn!(%error, customer_id = %id, "signup verification link was not sent");
    }
    let account = accounts::account_of(state, id).await.map_err(api_error)?;
    let key = accounts_port
        .keys(id)
        .await
        .map_err(api_error)?
        .into_iter()
        .next()
        .ok_or_else(|| api_error(Error::NotFound))?;
    Ok(SignedUp {
        account,
        key: accounts::api_key(key, None),
        secret: secret.as_str().to_owned(),
    })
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

#[utoipa::path(post, path = "/v1/signup", request_body(content = SignupRequest, description = "JSON, or the same fields form-encoded (`curl -d email=...`), where `redirect_origin` may repeat. Only `email` is required; `name` defaults to it."), description = "Creates an account and its first key, and mails the billing email a single-use link that works for 24 hours. Until the link is followed, `account.email_verified` is false and the key gets 403 `email_unverified` from connect sessions, token export, and the MCP gateway; the account routes work, and `POST /v1/account/email/verification` sends a new link. A link that can't be mailed doesn't fail the signup.", responses((status = 201, body = SignedUp, description = "The first key's secret is shown once; a confirmation link is on its way"), (status = 400, body = ErrorResponse, description = "invalid_request, invalid_billing_email, invalid_name, or invalid_redirect_origin"), (status = 404, body = ErrorResponse, description = "Signup is closed"), (status = 429, body = ErrorResponse, description = "signup_limit")))]
pub async fn signup(
    State(state): State<AccountsState>,
    Extension(limiter): Extension<Arc<IpLimiter>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<SignedUp>), Failure> {
    if closed(&state) {
        return Err(error(StatusCode::NOT_FOUND, "not_found"));
    }
    let request = parse_request(&headers, &body)
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "invalid_request"))?;
    create(&state, &limiter, &client_ip(&headers), request)
        .await
        .map(|signed| (StatusCode::CREATED, Json(signed)))
}

async fn signup_form(State(state): State<AccountsState>) -> Response {
    if closed(&state) {
        return StatusCode::NOT_FOUND.into_response();
    }
    Html(page::form(None, "", state.public_base.as_str())).into_response()
}

/// The browser form: `email`, and the honeypot `website` that people leave empty.
async fn submit_form(
    State(state): State<AccountsState>,
    Extension(limiter): Extension<Arc<IpLimiter>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if closed(&state) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let base = state.public_base.as_str();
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
    match create(&state, &limiter, &client_ip(&headers), request).await {
        Ok(signed) => Html(page::created(&signed, base)).into_response(),
        Err((status, Json(body))) => refused(status, &body.error),
    }
}

/// Signup's public routes. They answer 404 while signup is closed.
pub fn routes() -> Router<AccountsState> {
    Router::new()
        .route("/v1/signup", post(signup))
        .route("/signup", get(signup_form).post(submit_form))
        .layer(Extension(Arc::new(IpLimiter::default())))
}
