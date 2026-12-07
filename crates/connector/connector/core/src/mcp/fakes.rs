//! Hand-made fakes for the MCP tests: a `Transport` that plays an MCP
//! server at mcp.example.com and its authorization server at
//! auth.example.com, a client registry, a clock and seeded ids.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use serde_json::json;
use url::Url;

use super::Mcp;
use crate::catalog::CatalogEnv;
use crate::model::{
    Body, ClientId, ConnectionId, Error, FlowState, Input, OAuthClient, ProviderId,
    ProviderSecrets, Result, Scope, SessionId, Step,
};
use crate::ports::outbound::{ClientRegistry, Clock, Ids, Secrets, Transport};
use crate::provider::{Advance, ConnectContext, ProviderSpec};

pub(crate) const SERVER: &str = "https://mcp.example.com/mcp";
pub(crate) const ISS: &str = "https://auth.example.com";
pub(crate) const ORIGIN: &str = "https://connect.macro.example";
pub(crate) const CALLBACK: &str = "https://connect.macro.example/v1/oauth/callback";
pub(crate) const CIMD: &str = "https://connect.macro.example/v1/oauth/client-metadata.json";
pub(crate) const SESSION: &str = "sess_1";

pub(crate) fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}

/// One request the fake saw.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) body: String,
    pub(crate) auth: Option<String>,
}

impl Seen {
    pub(crate) fn form(&self) -> BTreeMap<String, String> {
        url::form_urlencoded::parse(self.body.as_bytes())
            .into_owned()
            .collect()
    }
}

/// The MCP server and its authorization server. `routes` overrides or adds
/// `METHOD url` answers.
pub(crate) struct World {
    pub(crate) challenge: Option<String>,
    pub(crate) prm: serde_json::Value,
    pub(crate) asm: serde_json::Value,
    pub(crate) routes: HashMap<String, (u16, String)>,
    pub(crate) registrations: AtomicU64,
    seen: Mutex<Vec<Seen>>,
}

impl World {
    pub(crate) fn new() -> Self {
        World {
            challenge: Some(
                r#"Bearer resource_metadata="https://mcp.example.com/.well-known/oauth-protected-resource/mcp", scope="files:read""#
                    .into(),
            ),
            prm: json!({
                "resource": SERVER,
                "authorization_servers": [ISS],
                "scopes_supported": ["files:read", "files:write"],
            }),
            asm: json!({
                "issuer": ISS,
                "authorization_endpoint": "https://auth.example.com/authorize",
                "token_endpoint": "https://auth.example.com/token",
                "registration_endpoint": "https://auth.example.com/register",
                "revocation_endpoint": "https://auth.example.com/revoke",
                "response_types_supported": ["code"],
                "code_challenge_methods_supported": ["S256"],
                "scopes_supported": ["files:read", "files:write", "offline_access"],
                "authorization_response_iss_parameter_supported": true,
            }),
            routes: HashMap::new(),
            registrations: AtomicU64::new(0),
            seen: Mutex::default(),
        }
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    pub(crate) fn calls(&self) -> Vec<String> {
        self.seen()
            .into_iter()
            .map(|s| format!("{} {}", s.method, s.url))
            .collect()
    }

    pub(crate) fn last(&self) -> Seen {
        self.seen().last().unwrap().clone()
    }
}

pub(crate) fn reply(status: u16, body: impl Into<String>) -> http::Response<Bytes> {
    http::Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Bytes::from(body.into()))
        .unwrap()
}

#[async_trait]
impl Transport for World {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let seen = Seen {
            method: req.method().to_string(),
            url: req.uri().to_string(),
            body: String::from_utf8(req.body().to_vec()).unwrap(),
            auth: req
                .headers()
                .get("authorization")
                .map(|v| v.to_str().unwrap().to_owned()),
        };
        self.seen.lock().unwrap().push(seen.clone());
        let key = format!("{} {}", seen.method, seen.url);
        if let Some((status, body)) = self.routes.get(&key) {
            return Ok(reply(*status, body.clone()));
        }
        let form = seen.form();
        Ok(match key.as_str() {
            "POST https://mcp.example.com/mcp" => match seen.auth.as_deref() {
                Some("Bearer at-1") => reply(200, "{}"),
                _ => {
                    let mut r = reply(401, "");
                    if let Some(c) = &self.challenge {
                        r.headers_mut()
                            .insert("www-authenticate", c.parse().unwrap());
                    }
                    r
                }
            },
            "GET https://mcp.example.com/.well-known/oauth-protected-resource/mcp" => {
                reply(200, self.prm.to_string())
            }
            "GET https://auth.example.com/.well-known/oauth-authorization-server" => {
                let mut r = reply(200, self.asm.to_string());
                r.headers_mut()
                    .insert("cache-control", "max-age=600".parse().unwrap());
                r
            }
            "POST https://auth.example.com/register" => {
                let n = self.registrations.fetch_add(1, Ordering::SeqCst) + 1;
                reply(
                    201,
                    json!({
                        "client_id": format!("dcr-{n}"),
                        "client_secret": "s3cret",
                        "client_secret_expires_at": 0,
                        "token_endpoint_auth_method": "client_secret_basic",
                    })
                    .to_string(),
                )
            }
            "POST https://auth.example.com/token" => match (
                form.get("code").map(String::as_str),
                form.get("refresh_token").map(String::as_str),
            ) {
                (Some("code-1"), _) => reply(
                    200,
                    r#"{"access_token":"at-1","token_type":"Bearer","expires_in":3600,"refresh_token":"rt-1"}"#,
                ),
                (_, Some("rt-1")) => reply(
                    200,
                    r#"{"access_token":"at-2","token_type":"bearer","expires_in":3600,"refresh_token":"rt-2"}"#,
                ),
                _ => reply(400, r#"{"error":"invalid_grant"}"#),
            },
            "POST https://auth.example.com/revoke" => reply(200, ""),
            _ => reply(404, ""),
        })
    }

    async fn stream(&self, _: http::Request<Bytes>) -> Result<http::Response<Body>> {
        Err(Error::Unavailable)
    }
}

/// Clients by issuer: the current one and every one ever made current.
#[derive(Default)]
pub(crate) struct Registry {
    current: Mutex<HashMap<String, OAuthClient>>,
    all: Mutex<Vec<(String, OAuthClient)>>,
    pub(crate) puts: AtomicU64,
}

impl Registry {
    pub(crate) fn add(&self, issuer: &str, client: OAuthClient, current: bool) {
        let issuer = u(issuer).to_string();
        if current {
            self.current
                .lock()
                .unwrap()
                .insert(issuer.clone(), client.clone());
        }
        self.all.lock().unwrap().push((issuer, client));
    }
}

#[async_trait]
impl ClientRegistry for Registry {
    async fn current(&self, issuer: &Url) -> Result<Option<OAuthClient>> {
        Ok(self.current.lock().unwrap().get(issuer.as_str()).cloned())
    }

    async fn get(&self, issuer: &Url, id: &ClientId) -> Result<Option<OAuthClient>> {
        Ok(self
            .all
            .lock()
            .unwrap()
            .iter()
            .find(|(i, c)| i == issuer.as_str() && &c.id == id)
            .map(|(_, c)| c.clone()))
    }

    async fn put_if_absent(&self, issuer: &Url, client: OAuthClient) -> Result<OAuthClient> {
        self.puts.fetch_add(1, Ordering::SeqCst);
        let mut current = self.current.lock().unwrap();
        if let Some(winner) = current.get(issuer.as_str()) {
            return Ok(winner.clone());
        }
        current.insert(issuer.to_string(), client.clone());
        self.all
            .lock()
            .unwrap()
            .push((issuer.to_string(), client.clone()));
        Ok(client)
    }
}

pub(crate) struct TestClock(pub(crate) AtomicU64);

impl Clock for TestClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Counting ids: every token is distinct and 43 characters.
#[derive(Default)]
pub(crate) struct SeqIds(AtomicU64);

impl Ids for SeqIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId(format!("conn_{}", self.0.fetch_add(1, Ordering::SeqCst)))
    }

    fn session_id(&self) -> SessionId {
        SessionId(format!("sess_{}", self.0.fetch_add(1, Ordering::SeqCst)))
    }

    fn token(&self, bytes: usize) -> String {
        let n = self.0.fetch_add(1, Ordering::SeqCst);
        let mut raw = vec![0u8; bytes];
        raw[..8].copy_from_slice(&n.to_be_bytes());
        URL_SAFE_NO_PAD.encode(raw)
    }
}

struct NoSecrets;

#[async_trait]
impl Secrets for NoSecrets {
    async fn provider(&self, _: &ProviderId) -> Result<ProviderSecrets> {
        Err(Error::NotFound)
    }
}

pub(crate) struct Env {
    pub(crate) mcp: Mcp,
    pub(crate) registry: Arc<Registry>,
    pub(crate) clock: Arc<TestClock>,
    pub(crate) ids: SeqIds,
}

pub(crate) fn env() -> Env {
    let clock = Arc::new(TestClock(AtomicU64::new(1_000)));
    let registry = Arc::new(Registry::default());
    let catalog_env = CatalogEnv {
        secrets: Arc::new(NoSecrets),
        clients: registry.clone(),
        clock: clock.clone(),
        public_origin: u(ORIGIN),
    };
    Env {
        mcp: Mcp::new(&catalog_env).unwrap(),
        registry,
        clock,
        ids: SeqIds::default(),
    }
}

impl Env {
    pub(crate) fn server_spec(&self) -> Arc<ProviderSpec> {
        self.mcp.for_server(&u(SERVER)).unwrap().1
    }

    pub(crate) async fn advance(
        &self,
        spec: &ProviderSpec,
        world: &World,
        scopes: &[Scope],
        state: FlowState,
        input: Input,
    ) -> Result<Advance> {
        let session = SessionId(SESSION.into());
        let user =
            macro_user_id::user_id::MacroUserIdStr::try_from_email("ada@example.com").unwrap();
        let callback = u(CALLBACK);
        let ctx = ConnectContext {
            session: &session,
            user: &user,
            scopes,
            callback: &callback,
            http: world,
            ids: &self.ids,
        };
        spec.connect.advance(&ctx, state, input).await
    }

    /// Starts connecting `spec`; the authorize URL and the flow state.
    pub(crate) async fn start_with(
        &self,
        spec: &ProviderSpec,
        world: &World,
        scopes: &[Scope],
    ) -> Result<(Url, FlowState)> {
        match self
            .advance(spec, world, scopes, FlowState::default(), Input::Start)
            .await?
        {
            Advance::Show(Step::Redirect(to), state) => Ok((to, state)),
            Advance::Show(step, _) => panic!("expected a redirect, got {step:?}"),
            Advance::Done(_) => panic!("expected a redirect, got Done"),
        }
    }

    pub(crate) async fn start(&self, world: &World, scopes: &[Scope]) -> Result<(Url, FlowState)> {
        self.start_with(&self.server_spec(), world, scopes).await
    }

    pub(crate) async fn callback(
        &self,
        world: &World,
        state: FlowState,
        params: &[(&str, &str)],
    ) -> Result<crate::model::Grant> {
        let params = params
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        match self
            .advance(
                &self.server_spec(),
                world,
                &[],
                state,
                Input::Callback(params),
            )
            .await?
        {
            Advance::Done(grant) => Ok(grant),
            Advance::Show(step, _) => panic!("expected Done, got {step:?}"),
        }
    }
}

pub(crate) fn query(to: &Url) -> BTreeMap<String, String> {
    to.query_pairs().into_owned().collect()
}

pub(crate) fn invalid<T>(r: Result<T>) -> String {
    match r {
        Err(Error::Invalid(m)) => m,
        Err(e) => panic!("expected Invalid, got {e:?}"),
        Ok(_) => panic!("expected an error"),
    }
}
