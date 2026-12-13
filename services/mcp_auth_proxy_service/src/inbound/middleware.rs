//! Existing user API keys and JWT bearer authentication for protected MCP.

#[cfg(test)]
mod test;

use ai_toolset::ToolCaller;
use axum::{
    body::Body,
    http::{
        Request, Response, StatusCode, Uri,
        header::{HeaderValue, WWW_AUTHENTICATE},
    },
};
use bot_id::BotId;
use macro_auth::middleware::decode_jwt::{JwtToken, JwtValidationArgs, handler};

use crate::domain::access_token_clients::AccessTokenClients;
use macro_user_id::user_id::MacroUserIdStr;
use std::{future::Future, pin::Pin, sync::Arc};

/// Validated Macro JWT from the `Authorization: Bearer` header.
#[derive(Clone)]
pub struct JwtAccessToken(pub String);

/// Managed session provenance from a verified Macro API JWT.
#[derive(Clone, Copy)]
pub struct ManagedAgentSession(pub uuid::Uuid);

/// What the bearer middleware validates a request with.
#[derive(Clone)]
pub struct BearerAuth {
    /// Signature, audience, and issuer checks for both token kinds.
    pub jwt_args: JwtValidationArgs,
    /// Which client each OAuth access token was issued to.
    pub clients: AccessTokenClients,
    /// Optional standard revocable user-key authorizer.
    pub user_api_keys: Option<std::sync::Arc<dyn crate::domain::user_api_keys::McpUserApiKeys>>,
}

/// Asks again whether the credential a request authenticated with still
/// holds.
pub trait CredentialCheck: Send + Sync {
    /// False once the credential no longer authenticates its user: a revoked
    /// API key, or an expired token.
    fn still_valid(&self) -> Pin<Box<dyn Future<Output = bool> + Send + '_>>;
}

/// The credential a request authenticated with, to check again later. Work
/// that outlives its request, such as a held MCP Events stream, asks before
/// going on, so revoking the API key or the token expiring ends it.
#[derive(Clone)]
pub struct CredentialRecheck(pub Arc<dyn CredentialCheck>);

/// What [`validate_bearer`] authenticated a request with.
enum Credential {
    UserApiKey(String),
    Bearer(String),
}

/// [`CredentialCheck`] repeating [`validate_bearer`]'s own check.
struct BearerCheck {
    auth: BearerAuth,
    credential: Credential,
    user: MacroUserIdStr<'static>,
}

impl CredentialCheck for BearerCheck {
    fn still_valid(&self) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        Box::pin(async move {
            match &self.credential {
                Credential::UserApiKey(key) => match &self.auth.user_api_keys {
                    Some(keys) => keys.user(key).await.is_some_and(|user| user == self.user),
                    None => false,
                },
                // Signature, audience, issuer and expiry; the user is in the
                // signed claims, so it cannot have changed.
                Credential::Bearer(token) => handler(&self.auth.jwt_args, token).is_ok(),
            }
        })
    }
}

fn recheck(
    auth: &BearerAuth,
    credential: Credential,
    user: &MacroUserIdStr<'static>,
) -> CredentialRecheck {
    CredentialRecheck(Arc::new(BearerCheck {
        auth: auth.clone(),
        credential,
        user: user.clone(),
    }))
}

/// Opaque ids for the caller of an MCP request, for traces: enough to tie a
/// report to the calls behind it without recording a name or an email.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpCallerIds {
    /// The user's root FusionAuth id from the bearer token. `None` for a user
    /// API key, which resolves to the Macro user id (an email) only.
    pub fusionauth_user_id: Option<String>,
    /// The id the broker minted for the OAuth client the access token was
    /// issued to; `None` for every other credential, and for a token issued
    /// before the broker recorded its client.
    pub oauth_client_id: Option<String>,
}

/// Which kind of credential authenticated an MCP request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum McpAuthMethod {
    /// A FusionAuth access token, as issued by the OAuth broker to clients
    /// such as Claude.ai, ChatGPT, or Cursor.
    OAuth,
    /// A Macro API key the user created and pasted into the client.
    ApiKey,
}

impl McpAuthMethod {
    /// Stable lowercase label for logs and analytics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OAuth => "oauth",
            Self::ApiKey => "api_key",
        }
    }
}

fn resource_metadata_path() -> String {
    format!(
        "{}/.well-known/oauth-protected-resource",
        super::GATEWAY_PATH_PREFIX
    )
}

fn absolute_resource_metadata_url(request: &Request<Body>) -> String {
    let scheme = request
        .headers()
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("http");
    let authority = request
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
        .or_else(|| {
            request
                .uri()
                .authority()
                .map(|authority| authority.as_str())
        })
        .unwrap_or("localhost");

    let metadata_path = resource_metadata_path();
    let mut uri = Uri::builder()
        .scheme(scheme)
        .authority(authority)
        .path_and_query(metadata_path.as_str())
        .build()
        .expect("valid resource metadata uri")
        .to_string();

    if !uri.starts_with("http://") && !uri.starts_with("https://") {
        uri = format!("{scheme}://{authority}{metadata_path}");
    }

    uri
}

fn unauthorized_response(request: &Request<Body>, error: Option<&str>) -> Response<Body> {
    let resource_metadata = absolute_resource_metadata_url(request);
    let challenge = match error {
        Some(error) => {
            format!(r#"Bearer error="{error}", resource_metadata="{resource_metadata}""#)
        }
        None => format!(r#"Bearer resource_metadata="{resource_metadata}""#),
    };

    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::UNAUTHORIZED;
    response.headers_mut().insert(
        WWW_AUTHENTICATE,
        HeaderValue::from_str(&challenge).expect("valid WWW-Authenticate header"),
    );
    response
}

/// Validates an existing user API key or `Authorization: Bearer <token>` and stores the authenticated
/// [`MacroUserIdStr`], its [`McpAuthMethod`], its [`ToolCaller`] and its
/// [`McpCallerIds`] in the request extensions. Every authenticated request carries a caller:
/// - a Macro API token signed for an agent (only key holders such as the
///   agent harness's egress sign the claim, so a client cannot name a bot) is
///   [`ToolCaller::Agent`];
/// - an OAuth access token is [`ToolCaller::McpClient`], named after the
///   client the broker issued it to;
/// - an existing user API key or any other Macro API token is [`ToolCaller::ApiKey`].
#[tracing::instrument(skip_all, fields(caller = tracing::field::Empty))]
pub async fn validate_bearer(
    axum::extract::State(auth): axum::extract::State<BearerAuth>,
    mut request: Request<Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    // A caller naming an account manager grant means to act for the managed
    // person; MCP would act as the key's own account (the agent). Refuse it
    // rather than act for someone the caller didn't mean.
    if request
        .headers()
        .contains_key(macro_auth::credential::ACCOUNT_MANAGER_GRANT_HEADER)
    {
        tracing::warn!("refused an account manager grant header at the MCP endpoint");
        let mut response = Response::new(Body::from(
            macro_auth::credential::CredentialError::AccountManagerGrantWithoutUserApiKey.code(),
        ));
        *response.status_mut() = StatusCode::BAD_REQUEST;
        return response;
    }
    if let Some(keys) = &auth.user_api_keys
        && let Some(key) = request
            .headers()
            .get("x-macro-user-api-key")
            .and_then(|value| value.to_str().ok())
        && let Some(user_id) = keys.user(key).await
    {
        tracing::Span::current().record("caller", tracing::field::debug(&ToolCaller::ApiKey));
        let credential = recheck(&auth, Credential::UserApiKey(key.to_owned()), &user_id);
        request.extensions_mut().insert(credential);
        request.extensions_mut().insert(user_id);
        request.extensions_mut().insert(McpAuthMethod::ApiKey);
        request.extensions_mut().insert(ToolCaller::ApiKey);
        request.extensions_mut().insert(McpCallerIds::default());
        return next.run(request).await;
    }
    let token = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_owned);

    let Some(token) = token else {
        tracing::debug!("MCP request missing bearer token");
        return unauthorized_response(&request, None);
    };

    let jwt_token = match handler(&auth.jwt_args, &token) {
        Ok(token) => token,
        Err(error) => {
            tracing::warn!(error=?error, "MCP bearer token validation failed");
            return unauthorized_response(&request, Some("invalid_token"));
        }
    };

    // A code-mode credential signed with its session's scope is checked per
    // request path; MCP calls tools at one path and has no session to scope
    // their own credentials to, so it accepts none of them. An artifact
    // page's credential is scoped even if it signs no scope.
    if let JwtToken::MacroApiToken(api) = &jwt_token
        && (api.agent_scope.is_some() || api.artifact_id.is_some())
    {
        tracing::warn!(
            agent_correlation_id = ?api.agent_correlation_id,
            agent_session_id = ?api.agent_session_id,
            artifact_id = ?api.artifact_id,
            "refused a scoped code-mode credential at the MCP endpoint"
        );
        let mut response = Response::new(Body::empty());
        *response.status_mut() = StatusCode::FORBIDDEN;
        return response;
    }
    if let JwtToken::MacroApiToken(api) = &jwt_token
        && api.agent_id.is_some()
        && let Some(session) = api.agent_session_id
    {
        request
            .extensions_mut()
            .insert(ManagedAgentSession(session));
    }
    let (user_id, auth_method, caller, ids) = match jwt_token {
        JwtToken::MacroAccessToken(access) => {
            let client = match auth.clients.issued_client(&token).await {
                Ok(client) => client,
                Err(error) => {
                    tracing::error!(error=?error, "could not read the client an access token was issued to");
                    let mut response = Response::new(Body::empty());
                    *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
                    return response;
                }
            };
            let (oauth_client_id, name) = match client {
                Some(client) => (Some(client.id), client.name),
                None => (None, None),
            };
            (
                access.macro_user_id,
                McpAuthMethod::OAuth,
                ToolCaller::McpClient { name },
                McpCallerIds {
                    fusionauth_user_id: Some(access.root_macro_id.unwrap_or(access.fusion_user_id)),
                    oauth_client_id,
                },
            )
        }
        JwtToken::MacroApiToken(api) => (
            api.macro_user_id,
            McpAuthMethod::ApiKey,
            match api.agent_id {
                Some(agent) => ToolCaller::Agent(BotId::new_from_uuid(agent)),
                None => ToolCaller::ApiKey,
            },
            McpCallerIds {
                fusionauth_user_id: Some(api.fusion_user_id),
                oauth_client_id: None,
            },
        ),
    };
    tracing::Span::current().record("caller", tracing::field::debug(&caller));

    let user_id = match MacroUserIdStr::try_from(user_id) {
        Ok(user_id) => user_id,
        Err(error) => {
            tracing::warn!(error=?error, "MCP bearer token contained invalid macro user id");
            return unauthorized_response(&request, Some("invalid_token"));
        }
    };

    request
        .extensions_mut()
        .insert(recheck(&auth, Credential::Bearer(token.clone()), &user_id));
    request.extensions_mut().insert(user_id);
    request.extensions_mut().insert(auth_method);
    request.extensions_mut().insert(caller);
    request.extensions_mut().insert(ids);
    request.extensions_mut().insert(JwtAccessToken(token));

    next.run(request).await
}
