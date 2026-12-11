use axum::{
    Json,
    extract::{self, State},
    http::{HeaderMap, StatusCode, header::USER_AGENT},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use macro_middleware::tracking::ClientIp;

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
use fusionauth::error::FusionAuthClientError;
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

    // Generate code. The referral code rides in the code's state: an account
    // this request created is referred only once the code proves the address
    // (`GET /oauth/passwordless/{code}`).
    let code = ctx
        .auth_client
        .start_passwordless_login(
            &lowercase_email,
            &req.redirect_uri,
            req.referral_code.as_deref(),
        )
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "unable to start passwordless login");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to perform passwordless login",
            )
                .into_response()
        })?;

    // Save the passwordless login code to the users email to tie the code to an account
    ctx.macro_cache_client
        .set_passwordless_login_code(&lowercase_email, &code)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "unable to set passwordless login code");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to set passwordless login code",
            )
                .into_response()
        })?;

    // Send passwordless login
    ctx.auth_client
        .send_passwordless_login(&code)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "unable to send passwordless login");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to perform passwordless login",
            )
                .into_response()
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

fn header_text(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}
