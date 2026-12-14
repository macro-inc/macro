use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use std::collections::HashMap;
use tower_cookies::Cookies;

use crate::{
    api::{
        context::ApiContext,
        login_code_email::LoginCodeEmail,
        utils::{
            append_signed_up_param_if_new_user, create_access_token_cookie,
            create_refresh_token_cookie,
        },
    },
    outbound::email_code_signup::EmailCodeSignupEffects,
    service::user::email_code_signup::{EmailCodeLogin, finish_email_code_signup},
};
use fusionauth::error::FusionAuthClientError;
use macro_cache_client::auth::PasswordlessCodeCheck;

use shared_types::response::{ErrorResponse, UserTokensResponse};

#[cfg(test)]
mod test;

/// Refuses a guess unless it matches. A missing code and a wrong one get the
/// same answer: a sign-in-only request emails a code only to an address with
/// an account, so "no code" would say the address has none.
fn refuse_unless_matched(check: PasswordlessCodeCheck) -> Result<(), (StatusCode, &'static str)> {
    match check {
        PasswordlessCodeCheck::Matches => Ok(()),
        PasswordlessCodeCheck::NoCode | PasswordlessCodeCheck::Wrong => {
            Err((StatusCode::UNAUTHORIZED, "invalid code"))
        }
    }
}

#[derive(serde::Deserialize)]
pub struct Params {
    pub code: String,
}

/// Handles oauth redirect
#[utoipa::path(
        get,
        path = "/oauth/passwordless/{code}",
        operation_id = "passwordless_callback",
        params(
            ("code" = String, Path, description = "Code"),
            ("email" = String, Query, description = "Email"),
        ),
        responses(
            (status = 200, body = UserTokensResponse),
            (status = 400, body=String),
            (status = 401, body=String),
            (status = 500, body=String),
        )
    )]
// The path holds the one-time login code and the query the email address;
// keep both out of the span.
#[tracing::instrument(skip_all)]
pub async fn handler(
    State(ctx): State<ApiContext>,
    cookies: Cookies,
    Path(Params { code }): Path<Params>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Response, Response> {
    let disable_redirect = if let Some(disable_redirect) = params.get("disable_redirect") {
        disable_redirect == "true"
    } else {
        false
    };

    // The same address the rate limiter counted: one decode (axum's), so
    // no second spelling of an address reaches its code.
    let email = params
        .get("email")
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "email required").into_response())?;
    let email = LoginCodeEmail::parse(email).map_err(|e| {
        tracing::warn!(error=%e, "refused login code email");
        (StatusCode::BAD_REQUEST, "invalid email").into_response()
    })?;

    let check = ctx
        .macro_cache_client
        .check_passwordless_login_code(email.address(), &code)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "unable to check passwordless login code");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        })?;
    refuse_unless_matched(check).map_err(IntoResponse::into_response)?;

    let passwordless_response = ctx
        .auth_client
        .complete_passwordless_login(&code)
        .await
        .map_err(|e| {
            tracing::error!(error=?e, "complete_passwordless_login: unable to complete passwordless login");
            match e {
                FusionAuthClientError::IncorrectCode => (
                    StatusCode::UNAUTHORIZED,
                    Json(ErrorResponse {
                        message: "invalid code".into(),
                    }),
                )
                    .into_response(),
                _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        })?;

    // The code proves the address. An account an email-code request created
    // joins its domain team and is referred now, before the session that
    // would show them starts.
    finish_email_code_signup(
        &EmailCodeSignupEffects {
            pool: &ctx.db,
            teams: &*ctx.teams_service,
            referrals: &*ctx.referral_service,
        },
        EmailCodeLogin {
            fusionauth_user_id: &passwordless_response.user.id,
            email: &passwordless_response.user.email.to_lowercase(),
            user_data: passwordless_response.user.data.as_ref(),
            referral_code: passwordless_response.state.referral_code.as_deref(),
        },
    )
    .await;

    cookies.add(create_access_token_cookie(&passwordless_response.token));
    cookies.add(create_refresh_token_cookie(
        &passwordless_response.refresh_token,
    ));

    // remove the users passwordless login rate limits
    tokio::spawn({
        let macro_cache_client = ctx.macro_cache_client.clone();
        let email = passwordless_response.user.email.clone();
        async move {
            let _ = macro_cache_client
                .delete_passwordless_rate_limit(&email)
                .await
                .inspect_err(|e| {
                    tracing::error!(error=?e, "unable to delete passwordless rate limit");
                });

            let _ = macro_cache_client
                .delete_passwordless_daily_rate_limit(&email)
                .await
                .inspect_err(|e| {
                    tracing::error!(error=?e, "unable to delete passwordless daily rate limit");
                });

            let _ = macro_cache_client
                .delete_code_rate_limit(&email)
                .await
                .inspect_err(|e| {
                    tracing::error!(error=?e, "unable to delete login code rate limit");
                });

            let _ = macro_cache_client
                .delete_daily_code_rate_limit(&email)
                .await
                .inspect_err(|e| {
                    tracing::error!(error=?e, "unable to delete login code daily rate limit");
                });
        }
    });

    if disable_redirect {
        return Ok((
            StatusCode::OK,
            Json(UserTokensResponse {
                access_token: passwordless_response.token,
                refresh_token: passwordless_response.refresh_token,
            }),
        )
            .into_response());
    }

    let mut redirect_uri = passwordless_response.state.redirect_uri.clone();
    match url::Url::parse(&redirect_uri) {
        Ok(mut url) => {
            append_signed_up_param_if_new_user(
                &ctx.macro_cache_client,
                &passwordless_response.user.email.to_lowercase(),
                &mut url,
            )
            .await;
            redirect_uri = url.to_string();
        }
        Err(e) => {
            tracing::error!(error=?e, "unable to parse redirect uri for signup attribution");
        }
    }

    Ok(Redirect::to(&redirect_uri).into_response())
}
