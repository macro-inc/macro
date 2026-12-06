use crate::api::context::ApiContext;
use crate::service::user::signup_meta::SignupClickIds;
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header::USER_AGENT},
    response::{IntoResponse, Redirect, Response},
};
use macro_middleware::tracking::ClientIp;
use serde_utils::urlencode::UrlEncoded;
use shared_types::response::ErrorResponse;
use url::Url;
use utoipa::ToSchema;

#[cfg(test)]
mod tests;

#[derive(Clone, serde::Serialize, serde::Deserialize, ToSchema, Debug, Default)]
pub struct SsoState {
    #[schema(value_type = Option<String>)]
    pub original_url: Option<Url>,
    pub is_mobile: bool,
    pub referral_code: Option<String>,
    /// Whether this sign-in started on the agent signup page.
    #[serde(default)]
    pub is_agent: bool,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct LoginQueryParams {
    idp_name: Option<String>,
    idp_id: Option<String>,
    login_hint: Option<String>,
    /// Once the frontend is update to NOT 2x urlencode this then this should be changed to
    /// `Option<Url>`
    original_url: Option<UrlEncoded<Url>>,
    #[serde(default)]
    is_mobile: bool,
    /// Optional referral code
    referral_code: Option<String>,
    /// Whether this sign-in started on the agent signup page.
    #[serde(default)]
    is_agent: bool,
    /// Meta browser id (`_fbp`) from the page that started sign-in.
    #[serde(default)]
    fbp: Option<String>,
    /// Meta click id (`_fbc`) from the page that started sign-in.
    #[serde(default)]
    fbc: Option<String>,
}

pub(crate) fn is_allowed_original_url(url: &Url) -> bool {
    let local_origin = match macro_env::Environment::new_or_prod() {
        macro_env::Environment::Local => Some(crate::api::utils::default_redirect_url()),
        _ => None,
    };
    is_allowed_original_url_with_local_origin(url, local_origin.as_ref())
}

fn is_allowed_original_url_with_local_origin(url: &Url, local_origin: Option<&Url>) -> bool {
    // Local stacks can run behind a remote HTTPS proxy. Trust only the exact
    // configured frontend origin, including its scheme and port.
    if url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && local_origin.is_some_and(|origin| origin.origin() == url.origin())
    {
        return true;
    }

    match url.scheme() {
        // The app owns the custom scheme and handles all macro URI routes itself.
        "macro" => true,
        "tauri" => url.host_str() == Some("localhost"),
        "http" => matches!(url.host_str(), Some("localhost" | "tauri.localhost")),
        "https" => matches!(
            url.host_str(),
            Some("localhost" | "tauri.localhost" | "dev.macro.com" | "macro.com" | "www.macro.com")
        ),
        _ => false,
    }
}

/// Strips the userinfo, query, and fragment from an `original_url` so it is
/// safe to log — all are client-controlled and may carry credentials, tokens,
/// or PII. The path is kept because it distinguishes e.g. macro://login from
/// macro:///login.
pub(crate) fn redact_original_url_for_logging(url: &Url) -> Url {
    let mut redacted_url = url.clone();
    redacted_url.set_query(None);
    redacted_url.set_fragment(None);
    // These only fail for cannot-be-a-base URLs, which carry no userinfo.
    let _ = redacted_url.set_username("");
    let _ = redacted_url.set_password(None);
    redacted_url
}

/// FusionAuth's Sign in with Microsoft identity provider.
const MICROSOFT_IDP_NAME: &str = "microsoft";

/// The OpenID Connect `prompt` to pass to the identity provider named
/// `idp_name`. Microsoft otherwise signs in whichever account the browser
/// already has, so it is asked for its account picker; work and personal
/// accounts often share a browser. Its IdP discovers its endpoints from the
/// issuer, so the prompt can't live on its authorize URL in FusionAuth.
fn sign_in_prompt(idp_name: &str) -> Option<&'static str> {
    (idp_name == MICROSOFT_IDP_NAME).then_some("select_account")
}

/// Initiates an SSO login
#[utoipa::path(
        get,
        path = "/login/sso",
        operation_id = "sso_login",
        params(
            ("idp_name" = String, Query, description = "The name of the identity provider to use for login. e.g Google"),
            ("idp_id" = String, Query, description = "**OPTIONAL**. The idp id of the identity provider to use for login."),
            ("login_hint" = String, Query, description = "**OPTIONAL**. The user's email."),
            ("original_url" = String, Query, description = "**OPTIONAL**. The original url you came from."),
            ("is_mobile" = String, Query, description = "**OPTIONAL**. If the authentication request is from a mobile device."),
            ("referral_code" = String, Query, description = "**OPTIONAL**. If the user opened a link with a referral code."),
            ("is_agent" = bool, Query, description = "**OPTIONAL**. If the sign-in started on the agent signup page. A new account becomes an agent."),
        ),
        responses(
            (status = 200),
            (status = 400, body=ErrorResponse),
            (status = 500, body=ErrorResponse),
        )
    )]
// `query` and `headers` are skipped: original_url and login_hint can carry
// tokens or an email, and the header map can carry a session cookie.
#[tracing::instrument(skip(ctx, query, headers), fields(idp_name = ?query.idp_name, idp_id = ?query.idp_id, is_mobile = query.is_mobile, is_agent = query.is_agent))]
pub async fn handler(
    State(ctx): State<ApiContext>,
    headers: HeaderMap,
    ip_context: ClientIp,
    query: Query<LoginQueryParams>,
) -> Result<Response, Response> {
    let Query(LoginQueryParams {
        idp_name,
        idp_id,
        login_hint,
        original_url,
        is_mobile,
        referral_code,
        is_agent,
        fbp,
        fbc,
    }) = query;

    let original_url = original_url.map(|url| url.0);
    if let Some(url) = original_url
        .as_ref()
        .filter(|url| !is_allowed_original_url(url))
    {
        let redacted_url = redact_original_url_for_logging(url);
        tracing::error!(
            auth_handoff_failure = "original_url_rejected",
            original_url = %redacted_url,
            "original_url is not allowed"
        );
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                message: "provided original_url is not allowed".into(),
            }),
        )
            .into_response());
    }

    if idp_name.is_none() && idp_id.is_none() {
        tracing::error!("idp_name and idp_id are both missing");
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                message: "idp_name or idp_id need to be provided".into(),
            }),
        )
            .into_response());
    }

    let (idp_id, prompt) = if let Some(idp_id) = idp_id {
        if idp_id.is_empty() {
            tracing::error!("idp_id is empty");
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: "provided idp_id is empty".into(),
                }),
            )
                .into_response());
        }

        (idp_id.clone(), None)
    } else {
        let idp_name = idp_name.unwrap_or_default();

        if idp_name.is_empty() {
            tracing::error!("idp_name is empty");
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ErrorResponse {
                    message: "provided idp_name is empty".into(),
                }),
            )
                .into_response());
        }

        let sso_idp_id = ctx
            .auth_client
            .get_identity_provider_id_by_name(&idp_name)
            .await
            .map_err(|e| {
                tracing::error!(error=?e, "unable to find idp id");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        message: "unable to find idp from idp_name".into(),
                    }),
                )
                    .into_response()
            })?;

        tracing::trace!(sso_idp_id, "idp found from name");

        (sso_idp_id, sign_in_prompt(&idp_name))
    };

    let state = SsoState {
        is_mobile,
        original_url,
        referral_code,
        is_agent,
    };

    // Only include state if it has a value
    let sso_state = (state.is_mobile
        || state.is_agent
        || state.original_url.is_some()
        || state.referral_code.is_some())
    .then_some(state);

    // The create-user webhook does not see this browser. Stash click ids for
    // this address and user agent. A different browser at the same address
    // cannot read or delete the slot.
    let click_ids = SignupClickIds::from_parts(
        fbp.as_deref(),
        fbc.as_deref(),
        headers
            .get(USER_AGENT)
            .and_then(|value| value.to_str().ok()),
    );
    if let Some(user_agent) = click_ids.client_user_agent.as_deref()
        && click_ids.has_click_id()
    {
        let ip = ip_context.origin_ip().to_string();
        if let Err(error) = ctx
            .macro_cache_client
            .stash_signup_meta(&ip, user_agent, &click_ids.to_json())
            .await
        {
            tracing::warn!(error = ?error, "failed to stash signup meta attribution");
        }
    }

    // Generate code
    let sso_url = match prompt {
        Some(prompt) => ctx.auth_client.construct_oauth2_authorize_url_with_prompt(
            &idp_id,
            login_hint.as_deref(),
            prompt,
            sso_state,
        ),
        None => ctx.auth_client.construct_oauth2_authorize_url(
            &idp_id,
            login_hint.as_deref(),
            sso_state,
        ),
    }
    .map_err(|e| {
        tracing::error!(error=?e, "unable to construct oauth2 authorize url");
        (
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                message: "unable to serialize state into string".into(),
            }),
        )
            .into_response()
    })?;

    tracing::info!(sso_url=%sso_url, "SSO URL");

    Ok(Redirect::temporary(&sso_url).into_response())
}
