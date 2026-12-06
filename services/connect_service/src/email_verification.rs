//! A self-serve customer proves its billing email: Connect mails a single-use
//! link at signup (and on request, and after the email changes), and following
//! it marks the email proven. Until then the gateway routes answer 403
//! `email_unverified` (see `require_verified_email` in `main.rs`).
//!
//! Links are stored only as the SHA-256 of their token, and neither the token
//! nor the link is ever logged.

use axum::{
    Extension, Json, Router,
    extract::{RawQuery, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use connect_client::wire::ErrorResponse;
use rand::RngCore as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use crate::{
    AppState, api_error,
    domain::{
        Error,
        accounts::{Customer, EMAIL_VERIFICATION_HOURS, Period},
    },
    site,
};

/// Links one customer may be sent in an hour.
const LINKS_PER_HOUR: u64 = 3;

/// Mails the customer a new verification link for `email`. Without a mailer
/// this is `Conflict("mail_not_configured")`; a delivery that fails is logged
/// and is `Conflict("mail_failed")`, which `resend` answers as a 502. The link
/// is stored before it's sent, so a failed delivery still counts against the
/// hourly limit.
pub async fn send(state: &AppState, customer_id: Uuid, email: &str) -> Result<(), Error> {
    let mailer = state
        .mailer
        .as_ref()
        .ok_or(Error::Conflict("mail_not_configured"))?;
    let mut bytes = zeroize::Zeroizing::new([0_u8; 32]);
    rand::rng().fill_bytes(&mut *bytes);
    let token = zeroize::Zeroizing::new(URL_SAFE_NO_PAD.encode(*bytes));
    let expires_at = Utc::now() + Duration::hours(EMAIL_VERIFICATION_HOURS);
    state
        .service
        .accounts()
        .create_email_verification(customer_id, email, &token_hash(&token), expires_at)
        .await?;
    let link = zeroize::Zeroizing::new(format!(
        "{}/verify?token={}",
        state.oauth.public_base(),
        token.as_str()
    ));
    if let Err(error) = mailer.deliver_verification(email, &link).await {
        tracing::warn!(%error, %customer_id, "verification link was not delivered");
        return Err(Error::Conflict("mail_failed"));
    }
    Ok(())
}

/// After a billing email change: mails the new address a link when the change
/// left a self-serve customer unproven, within the hourly limit. A link that
/// isn't sent is logged; the change stands, and the customer can ask again.
pub async fn email_changed(state: &AppState, customer: &Customer, previous: Option<&str>) {
    let Some(email) = customer.billing_email.as_deref() else {
        return;
    };
    if !customer.email_unverified()
        || previous.is_some_and(|previous| previous.eq_ignore_ascii_case(email))
    {
        return;
    }
    let since = Utc::now() - Duration::hours(1);
    let result = match state
        .service
        .accounts()
        .email_verifications_since(customer.id, since)
        .await
    {
        Ok(sent) if sent >= LINKS_PER_HOUR => Err(Error::Conflict("verification_limit")),
        Ok(_) => send(state, customer.id, email).await,
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        tracing::warn!(%error, customer_id = %customer.id, "verification link for a changed email was not sent");
    }
}

fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

type Failure = (StatusCode, Json<ErrorResponse>);

fn failure(status: StatusCode, code: &str) -> Failure {
    (
        status,
        Json(ErrorResponse {
            error: code.to_owned(),
        }),
    )
}

#[utoipa::path(post, path = "/v1/account/email/verification", responses((status = 202, description = "`{\"status\": \"sent\"}`: a new link is on its way to the billing email; it works for 24 hours and once"), (status = 401), (status = 409, body = ErrorResponse, description = "email_verified: already proven; billing_email_required: no email to prove; mail_not_configured"), (status = 429, body = ErrorResponse, description = "verification_limit: three links an hour"), (status = 502, body = ErrorResponse, description = "mail_failed: the mail could not be sent; try again later")), security(("customer_key" = [])))]
pub async fn resend(
    State(state): State<AppState>,
    Extension(customer_id): Extension<Uuid>,
) -> Result<(StatusCode, Json<Value>), Failure> {
    let accounts = state.service.accounts();
    let customer = accounts
        .customers(Some(customer_id), Period::containing(Utc::now()))
        .await
        .map_err(api_error)?
        .pop()
        .ok_or_else(|| api_error(Error::NotFound))?;
    if !customer.email_unverified() {
        return Err(failure(StatusCode::CONFLICT, "email_verified"));
    }
    let Some(email) = customer.billing_email else {
        return Err(failure(StatusCode::CONFLICT, "billing_email_required"));
    };
    let since = Utc::now() - Duration::hours(1);
    if accounts
        .email_verifications_since(customer_id, since)
        .await
        .map_err(api_error)?
        >= LINKS_PER_HOUR
    {
        return Err(failure(StatusCode::TOO_MANY_REQUESTS, "verification_limit"));
    }
    match send(&state, customer_id, &email).await {
        Ok(()) => Ok((StatusCode::ACCEPTED, Json(json!({"status": "sent"})))),
        Err(Error::Conflict("mail_failed")) => Err(failure(StatusCode::BAD_GATEWAY, "mail_failed")),
        Err(error) => Err(api_error(error)),
    }
}

/// The page the mailed link opens. Whatever is wrong with the token (missing,
/// unknown, used, expired, or for an email the account no longer has), the
/// answer is the same 400 page.
async fn verify(State(state): State<AppState>, RawQuery(query): RawQuery) -> Response {
    let token = query.as_deref().and_then(|query| {
        url::form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == "token")
            .map(|(_, value)| zeroize::Zeroizing::new(value.into_owned()))
    });
    let verified = match token.filter(|token| !token.is_empty()) {
        Some(token) => match state
            .service
            .accounts()
            .verify_email(&token_hash(&token))
            .await
        {
            Ok(verified) => verified.is_some(),
            Err(error) => {
                tracing::error!(%error, "email verification failed");
                return no_store(StatusCode::INTERNAL_SERVER_ERROR, failed_page());
            }
        },
        None => false,
    };
    if verified {
        no_store(StatusCode::OK, confirmed_page())
    } else {
        no_store(
            StatusCode::BAD_REQUEST,
            expired_page(state.oauth.public_base()),
        )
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

fn confirmed_page() -> String {
    site::bare(
        "Email confirmed",
        r#"<span class="label">Macro Connect</span>
<h1>Email confirmed</h1>
<p>Your API key now reaches connect sessions and the MCP gateway. You can close this window.</p>"#,
    )
}

fn expired_page(base: &str) -> String {
    site::bare(
        "This link expired",
        &format!(
            r#"<span class="label">Macro Connect</span>
<h1>This link is used or expired</h1>
<p>Confirmation links work once, for 24 hours, and only for the account's current email.</p>
<p>For a new one, ask with your API key; it goes to the account's email:</p>
<pre>curl -X POST {base}/v1/account/email/verification \
  -H "Authorization: Bearer $KEY"</pre>"#,
            base = html_escape::encode_text(base),
        ),
    )
}

fn failed_page() -> String {
    site::bare(
        "Couldn't confirm",
        r#"<h1>Couldn't confirm</h1>
<p>Something went wrong on our side. Open the link again in a minute.</p>"#,
    )
}

/// The page the mailed link opens.
pub fn routes() -> Router<AppState> {
    Router::new().route("/verify", get(verify))
}
