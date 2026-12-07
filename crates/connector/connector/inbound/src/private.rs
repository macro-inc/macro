//! The private API's JSON routes and the Macro user token check every private
//! route makes.

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, FromRequestParts, Path, Request, State};
use axum::response::{IntoResponse, Response};
use axum_extra::TypedHeader;
use axum_extra::headers::Authorization;
use axum_extra::headers::authorization::Bearer;
use connector_core::model::{
    Caller, ConnectOptions, ConnectTarget, ConnectionId, Error, MacroUserId, ProviderId, SessionId,
};
use http::request::Parts;
use http::{HeaderValue, StatusCode, header};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tracing::field::Empty;
use url::Url;

use crate::EdgeState;
use crate::error::{error_response, error_response_with_status, traced};

#[cfg(test)]
mod test;

/// What a request without a usable Macro user token is told.
const TOKEN_REQUIRED: &str = "a valid Macro user token is required as Authorization: Bearer";

/// The Macro user a request acts for, from its verified bearer token. The
/// only way a private route learns its user.
pub(crate) struct VerifiedUser(pub(crate) MacroUserId);

/// The caller a request acts for, from its verified bearer token: the user,
/// and the agent, routine and token ID the audit records. For the proxy.
pub(crate) struct VerifiedCaller(pub(crate) Caller);

impl FromRequestParts<EdgeState> for VerifiedCaller {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &EdgeState,
    ) -> Result<Self, Self::Rejection> {
        let Ok(TypedHeader(Authorization(bearer))) =
            TypedHeader::<Authorization<Bearer>>::from_request_parts(parts, state).await
        else {
            return Err(unauthorized());
        };

        // The port refuses a bad token with `Invalid`. Only an outage is
        // answered as itself; every other refusal is a 401.
        match state.tokens.verify_caller(bearer.token()) {
            Ok(caller) => Ok(VerifiedCaller(caller)),
            Err(Error::Unavailable) => Err(error_response(&Error::Unavailable)),
            Err(_) => Err(unauthorized()),
        }
    }
}

impl FromRequestParts<EdgeState> for VerifiedUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &EdgeState,
    ) -> Result<Self, Self::Rejection> {
        let VerifiedCaller(caller) = VerifiedCaller::from_request_parts(parts, state).await?;
        Ok(VerifiedUser(caller.user))
    }
}

/// A JSON request body whose rejection is the service's `Invalid`, not
/// axum's plain-text answer.
pub(crate) struct JsonBody<T>(pub(crate) T);

/// What a request whose body isn't JSON is told.
pub(crate) const NOT_JSON: &str = "send the body as JSON with Content-Type: application/json";
/// What a request whose JSON isn't this route's body is told. Fixed: serde's
/// own text can quote the request body.
pub(crate) const WRONG_JSON: &str = "the body is not the JSON this route takes";

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for JsonBody<T> {
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(JsonBody(value)),
            Err(rejection) => {
                let message = match rejection {
                    JsonRejection::MissingJsonContentType(_) => NOT_JSON,
                    _ => WRONG_JSON,
                };
                tracing::info!(
                    status = rejection.status().as_u16(),
                    "refused a request body"
                );
                Err(error_response(&Error::Invalid(message.into())))
            }
        }
    }
}

/// 401 with `Invalid` as the body and a bearer challenge.
fn unauthorized() -> Response {
    let mut response = error_response_with_status(
        StatusCode::UNAUTHORIZED,
        &Error::Invalid(TOKEN_REQUIRED.into()),
    );
    response
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    response
}

/// `Ok` as JSON with `status`, `Err` as the service's error.
fn json<T: serde::Serialize>(
    status: StatusCode,
    result: connector_core::model::Result<T>,
) -> Response {
    match result {
        Ok(value) => (status, Json(value)).into_response(),
        Err(error) => error_response(&error),
    }
}

/// `GET /providers`
pub(crate) async fn providers(State(state): State<EdgeState>, _user: VerifiedUser) -> Response {
    let span = tracing::info_span!("connector.providers", connector.outcome = Empty);
    json(
        StatusCode::OK,
        traced(span, state.connect.providers()).await,
    )
}

/// `POST /connect/{provider}`: `ConnectOptions` → `ConnectSession`.
pub(crate) async fn begin_provider(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
    Path(provider): Path<String>,
    JsonBody(options): JsonBody<ConnectOptions>,
) -> Response {
    let span = tracing::info_span!(
        "connector.begin",
        connector.provider = %provider,
        connector.outcome = Empty,
    );
    let target = ConnectTarget::Provider(ProviderId(provider));
    json(
        StatusCode::OK,
        traced(span, state.connect.begin(&user, target, options)).await,
    )
}

/// The body of `POST /connect`: an MCP server named by URL, and the usual options.
#[derive(Deserialize)]
pub(crate) struct BeginMcpServer {
    mcp_server: Url,
    #[serde(flatten)]
    options: ConnectOptions,
}

/// `POST /connect`: `{ "mcp_server": url, ...ConnectOptions }` → `ConnectSession`.
pub(crate) async fn begin_mcp_server(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
    JsonBody(body): JsonBody<BeginMcpServer>,
) -> Response {
    let span = tracing::info_span!(
        "connector.begin",
        connector.mcp_server_host = body.mcp_server.host_str().unwrap_or_default(),
        connector.outcome = Empty,
    );
    let target = ConnectTarget::McpServer(body.mcp_server);
    json(
        StatusCode::OK,
        traced(span, state.connect.begin(&user, target, body.options)).await,
    )
}

/// `GET /sessions/{session}` → `SessionOutcome`. The session ID is a
/// capability (its link works for whoever opens it), so it is never recorded.
pub(crate) async fn session(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
    Path(session): Path<String>,
) -> Response {
    let span = tracing::info_span!("connector.session", connector.outcome = Empty);
    let id = SessionId(session);
    json(
        StatusCode::OK,
        traced(span, state.connect.session(&user, &id)).await,
    )
}

/// The body of `POST /sessions/{session}/confirm`. The code is the flow's
/// last capability: never logged or recorded (no `Debug`).
#[derive(Deserialize)]
pub(crate) struct ConfirmBody {
    code: String,
}

/// `POST /sessions/{session}/confirm`: `{"code": "..."}` → `Connection`.
/// Macro's web app, signed in as the user in the browser that finished the
/// consent, confirms the flow with the one-time code from its callback.
/// Neither the session ID nor the code is recorded.
pub(crate) async fn confirm(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
    Path(session): Path<String>,
    JsonBody(body): JsonBody<ConfirmBody>,
) -> Response {
    let span = tracing::info_span!(
        "connector.confirm",
        connector.provider = Empty,
        connector.outcome = Empty,
    );
    let id = SessionId(session);
    let result = traced(span.clone(), state.connect.confirm(&user, &id, &body.code)).await;
    if let Ok(connection) = &result {
        span.record("connector.provider", connection.provider.0.as_str());
    }
    json(StatusCode::OK, result)
}

/// `GET /connections` → `Vec<Connection>`.
pub(crate) async fn list(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
) -> Response {
    let span = tracing::info_span!("connector.connections.list", connector.outcome = Empty);
    json(
        StatusCode::OK,
        traced(span, state.connections.list(&user)).await,
    )
}

/// `GET /connections/{id}` → `Connection`.
pub(crate) async fn get(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
    Path(id): Path<String>,
) -> Response {
    let span = tracing::info_span!(
        "connector.connections.get",
        connector.connection_id = %id,
        connector.outcome = Empty,
    );
    let id = ConnectionId(id);
    json(
        StatusCode::OK,
        traced(span, state.connections.get(&user, &id)).await,
    )
}

/// `DELETE /connections/{id}` → 200 `{"revoke": "revoked" | "not_revocable" | "failed"}`.
pub(crate) async fn disconnect(
    State(state): State<EdgeState>,
    VerifiedUser(user): VerifiedUser,
    Path(id): Path<String>,
) -> Response {
    let span = tracing::info_span!(
        "connector.connections.disconnect",
        connector.connection_id = %id,
        connector.outcome = Empty,
    );
    let id = ConnectionId(id);
    let result = traced(span, state.connections.disconnect(&user, &id)).await;
    json(
        StatusCode::OK,
        result.map(|revoke| serde_json::json!({ "revoke": revoke })),
    )
}
