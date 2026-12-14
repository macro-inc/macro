use axum::{
    Json,
    extract::{self, State},
    http::{HeaderMap, StatusCode, header::USER_AGENT},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use macro_cache_client::MacroCache;
use macro_middleware::tracking::ClientIp;
use tracing::Instrument;

use std::borrow::Cow;

use crate::{
    api::{
        context::ApiContext, middleware::rate_limit::RATE_LIMIT_ENABLED,
        signup_policy::signup_forbidden_response,
        webhooks::user::create_user_webhook::revert_unconfirmed_agent,
    },
    generate_password::generate_random_password,
    service::user::email_code_signup::email_code_signup_data,
    service::user::email_code_signup_ceiling::admit_new_address,
    service::user::signup_meta::SignupClickIds,
};
use fusionauth::{FusionAuthClient, error::FusionAuthClientError};
use shared_types::authentication::login::{
    request::PasswordlessRequest,
    response::{PasswordlessStartedResponse, SsoRequiredResponse},
};

/// Initiates a passwordless login
#[utoipa::path(
        post,
        operation_id = "passwordless_login",
        path = "/login/passwordless",
        responses(
            (status = 200, body = PasswordlessStartedResponse),
            (status = 202, body = SsoRequiredResponse),
            (status = 400, body=String),
            (status = 403, body=String),
            (status = 429, body=String),
            (status = 500, body=String),
        )
    )]
#[tracing::instrument(
    skip(ctx, req, headers, ip_context),
    fields(
        client_ip = %ip_context,
        fusionauth_user_id = tracing::field::Empty,
        created_user = tracing::field::Empty,
    ),
    err(Debug)
)]
pub async fn handler(
    State(ctx): State<ApiContext>,
    headers: HeaderMap,
    ip_context: ClientIp,
    extract::Json(req): extract::Json<PasswordlessRequest>,
) -> Result<Response, Response> {
    tracing::info!("passwordless_login_request");

    if !email_validator::is_valid_email(&req.email) {
        tracing::error!("invalid email");
        return Err((StatusCode::BAD_REQUEST, "invalid email").into_response());
    }

    let lowercase_email = req.email.to_lowercase();

    match ctx
        .auth_client
        .lookup_identity_provider(&lowercase_email)
        .await
    {
        Ok(None) => (), // There is no identity provider for the email, proceed with passwordless login
        Ok(Some(idp_id)) => {
            return Ok((StatusCode::ACCEPTED, Json(SsoRequiredResponse { idp_id })).into_response());
        }
        Err(e) => {
            tracing::error!(error=?e, "unable to lookup identity providers");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to lookup identity providers",
            )
                .into_response());
        }
    };

    let blocked_email_without_alias = email_validator::remove_email_alias(&lowercase_email)
        .unwrap_or(Cow::Borrowed(lowercase_email.as_str()))
        .to_string();

    let blocked_email = macro_db_client::blocked_email::get_blocked_emails(
        &ctx.db,
        &[&lowercase_email, &blocked_email_without_alias],
    )
    .await
    .map_err(|e| {
        tracing::error!(error=?e, "unable to get blocked email");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "unable to get blocked email",
        )
            .into_response()
    })?;

    if !blocked_email.is_empty() {
        tracing::warn!("email is blocked");
        return Err((StatusCode::FORBIDDEN, "unable to login").into_response());
    }

    // Before the account lookup: a sign-in-only request is answered alike,
    // at once, whether or not the address has an account.
    if req.existing_account_only {
        spawn_code_for_existing_account(ctx, lowercase_email, req);
        let body = PasswordlessStartedResponse { code: None };
        return Ok((StatusCode::OK, Json(body)).into_response());
    }

    // Check if a user with this email exists through FusionAuth.
    // We may have a user that has linked an email but they don't have a FusionAuth user to handle
    // sending the passwordless login.
    match ctx.auth_client.get_user_id_by_email(&lowercase_email).await {
        Ok(fusionauth_user_id) => {
            let span = tracing::Span::current();
            span.record("fusionauth_user_id", fusionauth_user_id.as_str());
            span.record("created_user", false);
            if !req.is_agent {
                revert_unconfirmed_agent(
                    &ctx,
                    &format!("macro|{lowercase_email}"),
                    &lowercase_email,
                )
                .await;
            }
        }
        Err(e) => match e {
            FusionAuthClientError::UserDoesNotExist => {
                tracing::trace!("user does not exist, we need to create user");
                ctx.signup_policy
                        .authorize_public_email(&lowercase_email)
                        .map_err(|denial| {
                            tracing::warn!(error=?denial, "signup policy denied passwordless user creation");
                            signup_forbidden_response()
                        })?;

                // Every request that gets this far would make an account, and
                // per-address and per-IP limits see each one once: count them
                // across the service and refuse new addresses while they run
                // far above normal sign-up traffic.
                if RATE_LIMIT_ENABLED
                    && admit_new_address(ctx.macro_cache_client.as_ref(), Utc::now())
                        .await
                        .is_refused()
                {
                    return Err(email_code_signup_paused_response());
                }

                let mut signup_data = email_code_signup_data(req.is_agent);
                SignupClickIds::from_parts(
                    header_text(&headers, "x-macro-fbp").as_deref(),
                    header_text(&headers, "x-macro-fbc").as_deref(),
                    header_text(&headers, USER_AGENT.as_str()).as_deref(),
                )
                .merge_into(&mut signup_data);
                let fusionauth_user_id = ctx
                    .auth_client
                    .create_user(
                        fusionauth::user::create::User {
                            email: (&lowercase_email).into(),
                            password: generate_random_password().into(),
                            username: None,
                            data: Some(signup_data),
                        },
                        true,
                        ip_context.origin_ip(),
                    )
                    .await
                    .map_err(|e| {
                        tracing::error!(error=?e, "unable to create user");
                        (StatusCode::INTERNAL_SERVER_ERROR, "unable to create user").into_response()
                    })?;

                let span = tracing::Span::current();
                span.record("fusionauth_user_id", fusionauth_user_id.as_str());
                span.record("created_user", true);
                tracing::trace!("created new fusionauth user");
            }
            _ => {
                tracing::error!(error=?e, "unable to get user id");
                return Err((StatusCode::INTERNAL_SERVER_ERROR).into_response());
            }
        },
    }

    // The referral code rides in the code's state: an account this request
    // created is referred only once the code proves the address
    // (`GET /oauth/passwordless/{code}`).
    let code = send_code(
        &ctx.auth_client,
        &ctx.macro_cache_client,
        &lowercase_email,
        &req.redirect_uri,
        req.referral_code.as_deref(),
    )
    .await
    .map_err(|e| {
        tracing::error!(error=?e, "unable to send passwordless login code");
        let message = match e {
            SendCodeError::Store(_) => "unable to set passwordless login code",
            SendCodeError::Start(_) | SendCodeError::Send(_) => {
                "unable to perform passwordless login"
            }
        };
        (StatusCode::INTERNAL_SERVER_ERROR, message).into_response()
    })?;

    // Hand the code back only when explicitly compiled for local/dev tooling
    // that needs to complete passwordless login without reading the email.
    let body = PasswordlessStartedResponse {
        code: cfg!(feature = "return_passwordless_code").then_some(code),
    };

    Ok((StatusCode::OK, Json(body)).into_response())
}

/// What a new address is told while the email-code signup ceiling is
/// reached. Plain text: the web app shows the body as the error.
const EMAIL_CODE_SIGNUP_PAUSED: &str = "We can't create new accounts by email code right now. Please try again later, or continue with Google.";

fn email_code_signup_paused_response() -> Response {
    (StatusCode::TOO_MANY_REQUESTS, EMAIL_CODE_SIGNUP_PAUSED).into_response()
}

/// Why a sign-in code could not be started, stored or sent.
#[derive(Debug, thiserror::Error)]
enum SendCodeError {
    #[error("unable to start passwordless login")]
    Start(#[source] FusionAuthClientError),
    #[error("unable to set passwordless login code")]
    Store(#[source] anyhow::Error),
    #[error("unable to send passwordless login")]
    Send(#[source] FusionAuthClientError),
}

/// Starts a code for an address that has an account, ties it to the address,
/// and emails it.
async fn send_code(
    auth_client: &FusionAuthClient,
    codes: &MacroCache,
    email: &str,
    redirect_uri: &str,
    referral_code: Option<&str>,
) -> Result<String, SendCodeError> {
    let code = auth_client
        .start_passwordless_login(email, redirect_uri, referral_code)
        .await
        .map_err(SendCodeError::Start)?;
    codes
        .set_passwordless_login_code(email, &code)
        .await
        .map_err(SendCodeError::Store)?;
    auth_client
        .send_passwordless_login(&code)
        .await
        .map_err(SendCodeError::Send)?;
    Ok(code)
}

/// What a sign-in-only code request did.
#[derive(Clone, Copy, Debug, Eq, PartialEq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum ExistingAccountCode {
    /// The address has an account, and its code was emailed.
    Sent,
    /// The address has no account: nothing was created or emailed.
    NoAccount,
}

/// Why a sign-in-only code request failed.
#[derive(Debug, thiserror::Error)]
enum ExistingAccountCodeError {
    #[error("unable to look up the account")]
    Lookup(#[source] FusionAuthClientError),
    #[error(transparent)]
    Send(#[from] SendCodeError),
}

impl ExistingAccountCodeError {
    /// The span outcome: which step failed.
    fn outcome(&self) -> &'static str {
        match self {
            Self::Lookup(_) => "lookup_failed",
            Self::Send(SendCodeError::Start(_)) => "start_failed",
            Self::Send(SendCodeError::Store(_)) => "store_failed",
            Self::Send(SendCodeError::Send(_)) => "send_failed",
        }
    }
}

/// Emails a code to `email` only if it already has an account.
async fn send_code_if_account_exists(
    auth_client: &FusionAuthClient,
    codes: &MacroCache,
    email: &str,
    redirect_uri: &str,
    referral_code: Option<&str>,
) -> Result<ExistingAccountCode, ExistingAccountCodeError> {
    match auth_client.get_user_id_by_email(email).await {
        Ok(_) => {}
        Err(FusionAuthClientError::UserDoesNotExist) => return Ok(ExistingAccountCode::NoAccount),
        Err(e) => return Err(ExistingAccountCodeError::Lookup(e)),
    }
    send_code(auth_client, codes, email, redirect_uri, referral_code).await?;
    Ok(ExistingAccountCode::Sent)
}

/// Runs a sign-in-only request after it is answered, so neither the answer
/// nor how long it takes tells whether the address has an account. Shutdown
/// waits for it (`ApiContext::sign_in_code_tasks`).
fn spawn_code_for_existing_account(ctx: ApiContext, email: String, req: PasswordlessRequest) {
    let span = tracing::info_span!(
        "auth.passwordless.existing_account_code",
        outcome = tracing::field::Empty,
    );
    ctx.sign_in_code_tasks.clone().spawn(
        async move {
            match send_code_if_account_exists(
                &ctx.auth_client,
                &ctx.macro_cache_client,
                &email,
                &req.redirect_uri,
                req.referral_code.as_deref(),
            )
            .await
            {
                Ok(outcome) => {
                    tracing::Span::current().record("outcome", <&'static str>::from(outcome));
                    if outcome == ExistingAccountCode::Sent && !req.is_agent {
                        revert_unconfirmed_agent(&ctx, &format!("macro|{email}"), &email).await;
                    }
                }
                Err(e) => {
                    tracing::Span::current().record("outcome", e.outcome());
                    tracing::error!(error=?e, "unable to send an existing account's sign-in code");
                }
            }
        }
        .instrument(span),
    );
}

fn header_text(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod test;
