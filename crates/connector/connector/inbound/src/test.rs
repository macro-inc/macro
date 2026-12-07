//! Stub ports shared by the edge's tests, and the error mapping every route
//! shares. Requests go through the routers in process with `oneshot`.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::Body;
use bytes::Bytes;
use connector_core::model::{
    self, Account, AccountId, Caller, ConnectOptions, ConnectSession, ConnectTarget, Connection,
    ConnectionId, ERROR_HEADER, Error, Input, MacroUserId, Provider, ProviderId, ProviderKind,
    Result, RevokeOutcome, Scope, Screen, SessionId, SessionOutcome, Status,
};
use connector_core::ports::inbound::{Connect, Connections, HostedFlow, Proxy};
use connector_core::ports::outbound::MacroTokens;
use http::{Request, Response, StatusCode, header};
use http_body_util::BodyExt;
use macro_user_id::user_id::MacroUserIdStr;
use tower::ServiceExt;

use crate::{ClientMetadata, EdgeState, private_router};

/// Alice's Macro token.
pub(crate) const ALICE_TOKEN: &str = "alice-token";
/// Bob's Macro token.
pub(crate) const BOB_TOKEN: &str = "bob-token";
/// A token whose check finds Macro's auth unreachable.
pub(crate) const OUTAGE_TOKEN: &str = "outage-token";
/// Alice's token as an agent in a routine minted it.
pub(crate) const AGENT_TOKEN: &str = "agent-token";

/// The caller `AGENT_TOKEN` names.
pub(crate) fn agent_caller() -> Caller {
    Caller {
        user: alice(),
        agent_id: Some(uuid::Uuid::from_u128(0xa6e7)),
        routine_id: Some(uuid::Uuid::from_u128(0x7017)),
        token_id: Some(uuid::Uuid::from_u128(0x70c3)),
    }
}

pub(crate) fn alice() -> MacroUserId {
    MacroUserIdStr::try_from("macro|alice@example.com".to_string()).unwrap()
}

pub(crate) fn bob() -> MacroUserId {
    MacroUserIdStr::try_from("macro|bob@example.com".to_string()).unwrap()
}

/// One call a stub port received.
#[derive(Debug)]
pub(crate) enum Seen {
    Providers,
    Begin {
        user: MacroUserId,
        target: ConnectTarget,
        options: ConnectOptions,
    },
    Session {
        user: MacroUserId,
        id: SessionId,
    },
    Confirm {
        user: MacroUserId,
        id: SessionId,
        code: String,
    },
    List {
        user: MacroUserId,
    },
    Get {
        user: MacroUserId,
        id: ConnectionId,
    },
    Disconnect {
        user: MacroUserId,
        id: ConnectionId,
    },
    Proxy {
        user: MacroUserId,
        id: ConnectionId,
        request: Request<Bytes>,
    },
    Page {
        session: SessionId,
        input: Input,
    },
    Callback {
        query: BTreeMap<String, String>,
    },
}

/// Every inbound port, `MacroTokens` and `ClientMetadata` in one stub. It
/// records each call, and answers with `fail` when set.
#[derive(Default)]
pub(crate) struct Stub {
    pub(crate) seen: Mutex<Vec<Seen>>,
    pub(crate) fail: Mutex<Option<Error>>,
    /// What the next `Proxy::call` returns; an empty 200 when unset.
    pub(crate) proxied: Mutex<Option<Response<model::Body>>>,
    /// What `HostedFlow` answers; `Done` to Macro when unset.
    pub(crate) screen: Mutex<Option<Screen>>,
    /// Every caller `Proxy::call_as` was given, in order.
    pub(crate) callers: Mutex<Vec<Caller>>,
}

impl Stub {
    pub(crate) fn failing(error: Error) -> Arc<Stub> {
        let stub = Stub::default();
        *stub.fail.lock().unwrap() = Some(error);
        Arc::new(stub)
    }

    pub(crate) fn showing(screen: Screen) -> Arc<Stub> {
        let stub = Stub::default();
        *stub.screen.lock().unwrap() = Some(screen);
        Arc::new(stub)
    }

    pub(crate) fn proxying(response: Response<model::Body>) -> Arc<Stub> {
        let stub = Stub::default();
        *stub.proxied.lock().unwrap() = Some(response);
        Arc::new(stub)
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }

    fn record(&self, seen: Seen) -> Result<()> {
        self.seen.lock().unwrap().push(seen);
        match self.fail.lock().unwrap().clone() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn screen(&self) -> Screen {
        self.screen.lock().unwrap().clone().unwrap_or(Screen::Done {
            redirect: "https://macro.example/connected".parse().unwrap(),
        })
    }
}

pub(crate) fn connection(user: MacroUserId, id: &str) -> Connection {
    Connection {
        id: ConnectionId(id.into()),
        user,
        provider: ProviderId("notion".into()),
        account: Account {
            id: AccountId("acct-1".into()),
            label: "Acme workspace".into(),
        },
        scopes: vec![Scope("read".into())],
        status: Status::Active,
    }
}

#[async_trait]
impl Connect for Stub {
    async fn providers(&self) -> Result<Vec<Provider>> {
        self.record(Seen::Providers)?;
        Ok(vec![Provider {
            id: ProviderId("notion".into()),
            name: "Notion".into(),
            kind: ProviderKind::Api,
            icon_url: None,
            scopes: vec![],
        }])
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        options: ConnectOptions,
    ) -> Result<ConnectSession> {
        self.record(Seen::Begin {
            user: user.clone(),
            target,
            options,
        })?;
        Ok(ConnectSession {
            id: SessionId("s-1".into()),
            url: "https://connect.example/connect/s-1".parse().unwrap(),
            expires_at: 1_700_000_600,
        })
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        self.record(Seen::Session {
            user: user.clone(),
            id: id.clone(),
        })?;
        Ok(SessionOutcome::Connected(connection(user.clone(), "c-1")))
    }

    async fn confirm(&self, user: &MacroUserId, id: &SessionId, code: &str) -> Result<Connection> {
        self.record(Seen::Confirm {
            user: user.clone(),
            id: id.clone(),
            code: code.to_owned(),
        })?;
        Ok(connection(user.clone(), "c-1"))
    }
}

#[async_trait]
impl Connections for Stub {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        self.record(Seen::List { user: user.clone() })?;
        Ok(vec![connection(user.clone(), "c-1")])
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection> {
        self.record(Seen::Get {
            user: user.clone(),
            id: id.clone(),
        })?;
        Ok(connection(user.clone(), &id.0))
    }

    async fn disconnect(&self, user: &MacroUserId, id: &ConnectionId) -> Result<RevokeOutcome> {
        self.record(Seen::Disconnect {
            user: user.clone(),
            id: id.clone(),
        })?;
        Ok(RevokeOutcome::NotRevocable)
    }
}

#[async_trait]
impl Proxy for Stub {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        request: Request<Bytes>,
    ) -> Result<Response<model::Body>> {
        self.record(Seen::Proxy {
            user: user.clone(),
            id: id.clone(),
            request,
        })?;
        let response = self.proxied.lock().unwrap().take();
        Ok(response.unwrap_or_else(|| Response::new(full_body(""))))
    }

    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        request: Request<Bytes>,
    ) -> Result<Response<model::Body>> {
        self.callers.lock().unwrap().push(caller.clone());
        self.call(&caller.user, id, request).await
    }
}

#[async_trait]
impl HostedFlow for Stub {
    async fn page(&self, session: &SessionId, input: Input) -> Result<Screen> {
        self.record(Seen::Page {
            session: session.clone(),
            input,
        })?;
        Ok(self.screen())
    }

    async fn callback(&self, query: BTreeMap<String, String>) -> Result<Screen> {
        self.record(Seen::Callback { query })?;
        Ok(self.screen())
    }
}

impl MacroTokens for Stub {
    fn verify(&self, bearer: &str) -> Result<MacroUserId> {
        match bearer {
            ALICE_TOKEN | AGENT_TOKEN => Ok(alice()),
            BOB_TOKEN => Ok(bob()),
            OUTAGE_TOKEN => Err(Error::Unavailable),
            _ => Err(Error::Invalid("refused".into())),
        }
    }

    fn verify_caller(&self, bearer: &str) -> Result<Caller> {
        match bearer {
            AGENT_TOKEN => Ok(agent_caller()),
            _ => self.verify(bearer).map(Caller::user),
        }
    }
}

/// The one per-customer CIMD partition the stub serves.
pub(crate) const PARTITION: &str = "0123456789abcdef0123456789abcdef";

impl ClientMetadata for Stub {
    fn client_metadata_document(&self, host: &str, partition: Option<&str>) -> Result<Bytes> {
        match (host, partition) {
            ("connect.example" | "connect-legacy.example", None) => Ok(Bytes::from(format!(
                "{{\"client_id\":\"https://{host}/v1/oauth/client-metadata.json\",\n  \"redirect_uris\":[\"https://{host}/v1/oauth/callback\"]}}"
            ))),
            ("connect.example", Some(PARTITION)) => Ok(Bytes::from(format!(
                "{{\"client_id\":\"https://{host}/v1/oauth/clients/{PARTITION}/client-metadata.json\"}}"
            ))),
            _ => Err(Error::NotFound),
        }
    }
}

pub(crate) fn edge(stub: &Arc<Stub>) -> EdgeState {
    EdgeState::new(stub.clone(), stub.clone())
}

/// A whole provider body.
pub(crate) fn full_body(bytes: &'static str) -> model::Body {
    http_body_util::Full::new(Bytes::from_static(bytes.as_bytes()))
        .map_err(|never: Infallible| match never {})
        .boxed_unsync()
}

pub(crate) async fn send(router: Router, request: Request<Body>) -> axum::response::Response {
    router.oneshot(request).await.unwrap()
}

pub(crate) async fn body_bytes(response: axum::response::Response) -> Bytes {
    response.into_body().collect().await.unwrap().to_bytes()
}

/// Asserts `response` is the service's own `error`: its status, the header
/// naming its kind, and the error as JSON.
pub(crate) async fn assert_service_error(
    response: axum::response::Response,
    status: StatusCode,
    error: &Error,
) {
    assert_eq!(response.status(), status);
    assert!(response.headers().contains_key(ERROR_HEADER));
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let body: Error = serde_json::from_slice(&body_bytes(response).await).unwrap();
    assert_eq!(&body, error);
}

#[tokio::test]
async fn every_error_maps_to_its_status_with_json_and_the_header() {
    let cases = [
        (Error::NotFound, StatusCode::NOT_FOUND),
        (
            Error::NeedsReauth(ConnectionId("c-1".into())),
            StatusCode::CONFLICT,
        ),
        (
            Error::MissingScope {
                needed: vec![Scope("write".into())],
            },
            StatusCode::FORBIDDEN,
        ),
        (
            Error::RateLimited {
                retry_after_secs: 30,
            },
            StatusCode::TOO_MANY_REQUESTS,
        ),
        (Error::Invalid("bad".into()), StatusCode::BAD_REQUEST),
        (Error::Unavailable, StatusCode::SERVICE_UNAVAILABLE),
    ];

    for (error, status) in cases {
        let stub = Stub::failing(error.clone());
        let response = send(
            private_router(edge(&stub)),
            Request::get("/connections/c-1")
                .header(header::AUTHORIZATION, format!("Bearer {ALICE_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;

        let retry_after = response.headers().get(header::RETRY_AFTER).cloned();
        match &error {
            Error::RateLimited { .. } => assert_eq!(retry_after.unwrap(), "30"),
            _ => assert_eq!(retry_after, None),
        }
        assert_service_error(response, status, &error).await;
    }
}

#[tokio::test]
async fn the_error_header_names_the_kind() {
    let stub = Stub::failing(Error::NeedsReauth(ConnectionId("c-1".into())));
    let response = send(
        private_router(edge(&stub)),
        Request::get("/connections")
            .header(header::AUTHORIZATION, format!("Bearer {ALICE_TOKEN}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(response.headers()[ERROR_HEADER], "needs_reauth");
}
