//! The private API as Macro calls it: every request goes through the private
//! router with `oneshot`, with the caller's Macro token; every answer is read
//! frame by frame and noted for canary scans.

use bytes::{Bytes, BytesMut};
use connector_core::model::{
    ConnectOptions, ConnectSession, ConnectTarget, Connection, ConnectionId, ERROR_HEADER, Error,
    MacroUserId, SessionId, SessionOutcome,
};
use connector_testkit::modes::Mode;
use connector_testkit::world::call::api_request;
use http::{HeaderMap, Method, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

use crate::stack::Stack;

/// An HTTP answer, read to its end.
#[derive(Clone, Debug)]
pub struct Reply {
    /// The status.
    pub status: StatusCode,
    /// The headers.
    pub headers: HeaderMap,
    /// The whole body.
    pub body: Bytes,
    /// How many data frames the body arrived in.
    pub frames: usize,
    /// The error the body ended with, if it broke mid-stream.
    pub broke: Option<String>,
}

impl Reply {
    /// The body as text (lossy).
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// A header's value as text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    /// The service's error, if the answer is one: the `connector-error`
    /// header is what marks it.
    pub fn error(&self) -> Option<ApiError> {
        let kind = self.header(ERROR_HEADER)?.to_owned();
        Some(ApiError {
            status: self.status,
            kind,
            error: serde_json::from_slice(&self.body).ok(),
        })
    }

    /// The JSON body as `T` on a 2xx; else the service's error.
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T, ApiError> {
        if let Some(e) = self.error() {
            return Err(e);
        }
        assert!(
            self.status.is_success(),
            "a {} without {ERROR_HEADER}: {}",
            self.status,
            self.text()
        );
        Ok(serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("not the expected JSON ({e}): {}", self.text())))
    }
}

/// The service's error as the edge answers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    /// The status.
    pub status: StatusCode,
    /// The `connector-error` header, e.g. `needs_reauth`.
    pub kind: String,
    /// The body, as `model::Error`.
    pub error: Option<Error>,
}

impl ApiError {
    /// Whether this is `status` with the `connector-error` kind `kind`.
    pub fn is(&self, status: u16, kind: &str) -> bool {
        self.status.as_u16() == status && self.kind == kind
    }
}

/// Reads a response to its end, counting frames.
pub async fn read(res: http::Response<axum::body::Body>) -> Reply {
    let (head, mut body) = res.into_parts();
    let mut buf = BytesMut::new();
    let mut frames = 0;
    let mut broke = None;
    while let Some(frame) = body.frame().await {
        match frame {
            Ok(frame) => {
                if let Ok(data) = frame.into_data() {
                    frames += 1;
                    buf.extend_from_slice(&data);
                }
            }
            Err(e) => {
                broke = Some(e.to_string());
                break;
            }
        }
    }
    Reply {
        status: head.status,
        headers: head.headers,
        body: buf.freeze(),
        frames,
        broke,
    }
}

/// A private-API request with `token` as the bearer (none when `None`).
pub fn request(
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> http::Request<axum::body::Body> {
    let mut builder = http::Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = match body {
        Some(json) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            axum::body::Body::from(json.to_string())
        }
        None => axum::body::Body::empty(),
    };
    builder.body(body).expect("a request the suite built")
}

impl Stack {
    /// Sends `req` to the private router and returns the response head with
    /// its body still streaming. The head is noted.
    pub async fn private_raw(
        &self,
        req: http::Request<axum::body::Body>,
    ) -> http::Response<axum::body::Body> {
        let res = self
            .private
            .clone()
            .oneshot(req)
            .await
            .expect("the router is infallible");
        self.note(
            "private response head",
            &format!("{} {:?}", res.status(), res.headers()),
        );
        res
    }

    /// Sends `req` to the private router and reads the answer; noted.
    pub async fn private(&self, req: http::Request<axum::body::Body>) -> Reply {
        let reply = read(self.private_raw(req).await).await;
        self.note_reply("private response", &reply);
        reply
    }

    /// Sends `req` to the public router and reads the answer; noted.
    pub async fn public(&self, req: http::Request<axum::body::Body>) -> Reply {
        let res = (*self.public)
            .clone()
            .oneshot(req)
            .await
            .expect("the router is infallible");
        let reply = read(res).await;
        self.note_reply("public response", &reply);
        reply
    }

    /// Notes a whole answer: status, headers and body.
    pub fn note_reply(&self, what: &str, reply: &Reply) {
        self.note(
            what,
            &format!(
                "{} {:?} {} {:?}",
                reply.status,
                reply.headers,
                reply.text(),
                reply.broke
            ),
        );
    }

    /// `method path` on the private API as `user`, with a fresh Macro token.
    pub async fn as_user(
        &self,
        user: &MacroUserId,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Reply {
        let token = self.token(user);
        self.private(request(method, path, Some(&token), body))
            .await
    }

    /// `POST /connect/{provider}` (or `POST /connect` for an MCP server by
    /// URL) with Macro's web callback and default scopes.
    pub async fn begin(&self, user: &MacroUserId, mode: &Mode) -> Result<ConnectSession, ApiError> {
        self.begin_target(user, &mode.target).await
    }

    /// `begin` for any target.
    pub async fn begin_target(
        &self,
        user: &MacroUserId,
        target: &ConnectTarget,
    ) -> Result<ConnectSession, ApiError> {
        let options = ConnectOptions {
            scopes: Vec::new(),
            callback_url: self.web_callback(),
        };
        let mut body = json!(options);
        let path = match target {
            ConnectTarget::Provider(id) => format!("/connect/{}", id.0),
            ConnectTarget::McpServer(url) => {
                body["mcp_server"] = json!(url);
                "/connect".to_owned()
            }
        };
        self.as_user(user, Method::POST, &path, Some(body))
            .await
            .json()
    }

    /// `GET /sessions/{id}`.
    pub async fn outcome(
        &self,
        user: &MacroUserId,
        id: &SessionId,
    ) -> Result<SessionOutcome, ApiError> {
        self.as_user(user, Method::GET, &format!("/sessions/{}", id.0), None)
            .await
            .json()
    }

    /// `POST /sessions/{id}/confirm` with the landing's one-time code.
    pub async fn confirm(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        code: &str,
    ) -> Result<Connection, ApiError> {
        self.as_user(
            user,
            Method::POST,
            &format!("/sessions/{}/confirm", id.0),
            Some(json!({ "code": code })),
        )
        .await
        .json()
    }

    /// `GET /connections`.
    pub async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>, ApiError> {
        self.as_user(user, Method::GET, "/connections", None)
            .await
            .json()
    }

    /// `GET /connections/{id}`.
    pub async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection, ApiError> {
        self.as_user(user, Method::GET, &format!("/connections/{}", id.0), None)
            .await
            .json()
    }

    /// `DELETE /connections/{id}`: `Ok` on 204.
    pub async fn disconnect(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
    ) -> Result<connector_core::model::RevokeOutcome, ApiError> {
        let reply = self
            .as_user(
                user,
                Method::DELETE,
                &format!("/connections/{}", id.0),
                None,
            )
            .await;
        match reply.error() {
            Some(e) => Err(e),
            None => {
                assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
                #[derive(serde::Deserialize)]
                struct Disconnected {
                    revoke: connector_core::model::RevokeOutcome,
                }
                reply.json::<Disconnected>().map(|d| d.revoke)
            }
        }
    }

    /// The proxy route for `req` (a provider path and query, or an absolute
    /// URL, which becomes a `Base-Url-Override`) as `user` with `token`.
    pub fn proxy_request(
        id: &ConnectionId,
        req: http::Request<Bytes>,
        token: &str,
    ) -> http::Request<axum::body::Body> {
        let (parts, body) = req.into_parts();
        let mut builder = http::Request::builder().method(parts.method);
        let path_and_query = parts
            .uri
            .path_and_query()
            .map_or("/", |p| p.as_str())
            .to_owned();
        let path_and_query = if path_and_query.is_empty() {
            "/".to_owned()
        } else {
            path_and_query
        };
        builder = builder.uri(format!("/connections/{}/proxy{path_and_query}", id.0));
        if let (Some(scheme), Some(authority)) = (parts.uri.scheme(), parts.uri.authority()) {
            builder = builder.header("base-url-override", format!("{scheme}://{authority}"));
        }
        for (name, value) in &parts.headers {
            builder = builder.header(name, value);
        }
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        builder
            .body(axum::body::Body::from(body))
            .expect("a proxy request the suite built")
    }

    /// A proxied call as `user`, read whole: the answer, or the service's error.
    pub async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<Reply, ApiError> {
        let token = self.token(user);
        let reply = self.private(Self::proxy_request(id, req, &token)).await;
        match reply.error() {
            Some(e) => Err(e),
            None => Ok(reply),
        }
    }

    /// [`Stack::call`] with the testkit's request `mode`'s vendor answers.
    pub async fn call_api(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        mode: &Mode,
    ) -> Result<Reply, ApiError> {
        self.call(user, id, api_request(mode)).await
    }
}
