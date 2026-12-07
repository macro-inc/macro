//! [`Stack`]: the connector service wired as `services/connector_service`'s
//! `app.rs` wires it, minus the network and AWS.
//!
//! What is production's: the `connector_inbound` routers, `ConnectorService`,
//! `DefinitionCatalog`, every Postgres adapter (`PgConnectionRepo`,
//! `PgSessionRepo` and `PgClientRegistry` sealing with `AesSealer`,
//! `PgRefreshLock` on its own pool, `PgEvents`, `PgAudit`), `KmsVault` and
//! `ConnectorTokens` (over a key pair generated per stack, checking times on
//! the stack's clock). What stands in: `FakeKms` under the vault (as
//! `connector_outbound`'s vault tests use it), the testkit's `MemSecrets` for
//! provider secrets, a `ManualClock`, `SeededIds`, and the testkit's
//! `FakeVendor` as the `Transport` (wrapped in [`Wire`]).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use async_trait::async_trait;
use bytes::Bytes;
use connector_core::catalog::{CatalogEnv, DefinitionCatalog};
use connector_core::model::{Body, MacroUserId, ProviderId, Result};
use connector_core::ports::outbound::{Clock, Transport};
use connector_core::provider_def::ProviderDef;
use connector_core::service::{AliasOrigin, ConnectorService, Ports, ServiceConfig};
use connector_inbound::{EdgeState, private_router, public_router};
use connector_outbound::events::PgEvents;
use connector_outbound::postgres::{
    PgAudit, PgClientRegistry, PgConnectionRepo, PgRefreshLock, PgSessionRepo,
};
use connector_outbound::seal::{AesSealer, Sealer, SealerKeys};
use connector_outbound::tokens::ConnectorTokens;
use connector_outbound::vault::KmsVault;
use connector_testkit::adapters::MemSecrets;
use connector_testkit::modes::{self, Mode};
use connector_testkit::world::{CALLBACK_PATH, CLIENT_METADATA_PATH, WEB_CALLBACK, WEB_ORIGIN};
use connector_testkit::{Canaries, FakeVendor, ManualClock, SeededIds, T0};
use connector_token::{Claims, Issue, PemSigner, PublicKey, Verifier, generate_keypair};
use http::{HeaderName, HeaderValue};
use macro_auth::middleware::decode_jwt::{MacroAccessToken, encode_test_session};
use macro_kms::{FakeKms, KmsKeyId};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use url::Url;

/// The connector token issuer the stack trusts.
pub const TOKEN_ISSUER: &str = "connector-e2e-issuer";
/// The connector token audience the stack is.
pub const TOKEN_AUDIENCE: &str = "connector-service-e2e";
/// The `kid` of the stack's token key.
const TOKEN_KID: &str = "e2e";
/// A connector token's lifetime here: the longest allowed.
const TOKEN_TTL_SECS: u64 = connector_token::MAX_LIFETIME_SECS;
/// The KMS key the vault names.
const KMS_KEY: &str = "alias/connector-credentials";
/// The sealer's one key: 32 bytes, base64 (a test key, never deployed).
const SEALER_KEY: &str = "Y29ubmVjdG9yLWUyZS1zZWFsZXIta2V5LTMyLWJ5dGU=";
/// The repositories' pool size.
const POOL_CONNECTIONS: u32 = 10;
/// The refresh lock's pool size: a held or awaited lock holds a connection,
/// so it fits every call a concurrency test races.
const LOCK_POOL_CONNECTIONS: u32 = 40;

/// The `Transport` the service gets: the testkit's [`FakeVendor`], plus
/// response headers a test makes every vendor add to proxied answers (a
/// vendor's own `connector-error`).
pub struct Wire {
    vendor: FakeVendor,
    extra: Mutex<Vec<(HeaderName, HeaderValue)>>,
}

impl Wire {
    /// Every streamed (proxied) response gets `name: value` from now on.
    pub fn add_response_header(&self, name: &'static str, value: &'static str) {
        self.extra
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((
                HeaderName::from_static(name),
                HeaderValue::from_static(value),
            ));
    }
}

#[async_trait]
impl Transport for Wire {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        self.vendor.send(req).await
    }

    async fn stream(&self, req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        let mut res = self.vendor.stream(req).await?;
        let extra = self
            .extra
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for (name, value) in extra {
            res.headers_mut().append(name, value);
        }
        Ok(res)
    }
}

/// The whole service in one process on one Postgres database, seeded.
pub struct Stack {
    /// The seed everything random came from.
    pub seed: u64,
    /// The repositories' pool, also for reading rows raw.
    pub pool: PgPool,
    /// The refresh lock's own pool.
    lock_pool: PgPool,
    /// The service's settings.
    pub config: ServiceConfig,
    /// Time, for the core and every vendor.
    pub clock: Arc<ManualClock>,
    /// Every fake secret.
    pub canaries: Canaries,
    /// Every vendor.
    pub vendor: FakeVendor,
    /// The transport around the vendor.
    pub wire: Arc<Wire>,
    /// Provider secrets.
    pub secrets: Arc<MemSecrets>,
    /// The KMS under the vault.
    pub kms: Arc<FakeKms>,
    /// The service the routers serve (for `Housekeeping`, which has no route).
    pub service: Arc<ConnectorService>,
    /// The private API (Macro's network).
    pub private: axum::Router,
    /// The public surface (the internet).
    pub public: Arc<axum::Router>,
    /// The installed modes, in the order given.
    pub modes: Vec<Mode>,
    /// `{public origin}/v1/oauth/callback`.
    pub callback: Url,
    /// The callback each installed mode's vendor holds, by mode name.
    pub callbacks: BTreeMap<String, Url>,
    /// Text of everything that left the service, for canary scans.
    exits: Mutex<Vec<String>>,
    /// Signs the connector tokens the stack accepts.
    signer: PemSigner,
}

impl Stack {
    /// A stack on `origin` at `T0` with `modes` installed, on the database
    /// `connect` names (migrated already, as `#[sqlx::test]` leaves it).
    pub async fn new(
        pool_opts: PgPoolOptions,
        connect: PgConnectOptions,
        seed: u64,
        origin: &str,
        modes: Vec<Mode>,
    ) -> Stack {
        Stack::with_aliases(pool_opts, connect, seed, origin, &[], modes).await
    }

    /// [`Stack::new`] for a deployment that also answers on other public
    /// hosts: each alias is `(origin, mode names)`, whose vendors hold the
    /// alias's callback (as `World::with_aliases`).
    pub async fn with_aliases(
        pool_opts: PgPoolOptions,
        connect: PgConnectOptions,
        seed: u64,
        origin: &str,
        aliases: &[(&str, &[&str])],
        modes: Vec<Mode>,
    ) -> Stack {
        let pool = pool_opts
            .max_connections(POOL_CONNECTIONS)
            .connect_with(connect.clone())
            .await
            .expect("connect the repositories' pool");
        let lock_pool = PgPoolOptions::new()
            .max_connections(LOCK_POOL_CONNECTIONS)
            .connect_with(connect)
            .await
            .expect("connect the refresh lock's pool");

        let origin = origin.trim_end_matches('/');
        let public_origin = parse(origin);
        let callback = parse(&format!("{origin}{CALLBACK_PATH}"));

        let mut alias_origins = Vec::new();
        let mut alias_callback: BTreeMap<&str, Url> = BTreeMap::new();
        for (alias, names) in aliases {
            let alias = alias.trim_end_matches('/');
            let mut callback_for: Vec<ProviderId> = Vec::new();
            for name in *names {
                let mode = modes
                    .iter()
                    .find(|m| m.name == *name)
                    .unwrap_or_else(|| panic!("alias {alias}: no mode named {name} installed"));
                let def = mode
                    .def
                    .as_ref()
                    .unwrap_or_else(|| panic!("alias {alias}: mode {name} has no definition"));
                callback_for.push(def.id.clone());
                alias_callback.insert(mode.name, parse(&format!("{alias}{CALLBACK_PATH}")));
            }
            alias_origins.push(AliasOrigin {
                origin: parse(alias),
                callback_for,
            });
        }
        let callbacks: BTreeMap<String, Url> = modes
            .iter()
            .map(|m| {
                let url = alias_callback
                    .get(m.name)
                    .cloned()
                    .unwrap_or_else(|| callback.clone());
                (m.name.to_owned(), url)
            })
            .collect();

        let clock = Arc::new(ManualClock::new(T0));
        let canaries = Canaries::new(seed);
        let vendor = FakeVendor::new(clock.clone(), canaries.clone());
        let wire = Arc::new(Wire {
            vendor: vendor.clone(),
            extra: Mutex::new(Vec::new()),
        });
        let secrets = Arc::new(MemSecrets::new());
        let defs: Vec<ProviderDef> = modes.iter().filter_map(|m| m.def.clone()).collect();
        let mut installed = BTreeMap::new();
        for profile in modes::vendors(&modes) {
            let name = profile.name.clone();
            let redirect = modes
                .iter()
                .find(|m| m.profile.name == name)
                .map_or(&callback, |m| &callbacks[m.name])
                .clone();
            installed.insert(name, vendor.install(profile, &redirect));
        }
        for mode in &modes {
            if let (Some(def), Some(owner)) = (&mode.def, modes::app_owner(mode, &defs))
                && owner == def.id
            {
                secrets.put(owner, installed[&mode.profile.name].clone());
            }
        }

        let sealer: Arc<dyn Sealer> = Arc::new(
            AesSealer::new(&SealerKeys {
                current: 1,
                keys: BTreeMap::from([(1, connector_core::model::Secret(SEALER_KEY.into()))]),
            })
            .expect("the test sealer key"),
        );
        let kms = Arc::new(FakeKms::new());
        let vault = KmsVault::new(
            kms.clone(),
            KmsKeyId::new(KMS_KEY.to_owned()).expect("a KMS key ID"),
        );
        let clients = Arc::new(PgClientRegistry::new(pool.clone(), sealer.clone()));
        let ports = Ports {
            http: wire.clone(),
            connections: Arc::new(PgConnectionRepo::new(pool.clone())),
            sessions: Arc::new(PgSessionRepo::new(pool.clone(), sealer)),
            vault: Arc::new(vault),
            secrets: secrets.clone(),
            clients: clients.clone(),
            refresh_lock: Arc::new(PgRefreshLock::new(lock_pool.clone())),
            events: Arc::new(PgEvents::new(pool.clone(), clock.clone())),
            audit: Arc::new(PgAudit::new(pool.clone())),
            clock: clock.clone(),
            ids: Arc::new(SeededIds::new(seed)),
        };
        let mut config = ServiceConfig::new(public_origin.clone(), vec![parse(WEB_ORIGIN)]);
        config.alias_origins = alias_origins;
        let catalog = Arc::new(DefinitionCatalog::new(
            defs,
            CatalogEnv {
                secrets: secrets.clone(),
                clients,
                clock: clock.clone(),
                public_origin,
            },
        ));
        let service = Arc::new(ConnectorService::new(ports, catalog, config.clone()));
        let pair = generate_keypair().expect("a token key pair");
        let signer = PemSigner::from_pkcs8_pem(TOKEN_KID, &pair.private_pem).expect("a signer");
        let public = [PublicKey {
            kid: TOKEN_KID.into(),
            pem: pair.public_pem,
        }];
        let verifier =
            Verifier::new(TOKEN_ISSUER, TOKEN_AUDIENCE, &public).expect("a token verifier");
        let tokens = Arc::new(ConnectorTokens::new(verifier, clock.clone()));
        let state = EdgeState::new(service.clone(), tokens);
        let private = private_router(state.clone());
        let public = Arc::new(public_router(state));

        // Authorization servers fetch the service's document over the
        // internet: here, a GET on the public router with the URL's host.
        // Weak: the router holds the service, which holds the vendor.
        let weak = Arc::downgrade(&public);
        vendor.set_client_metadata(Arc::new(move |url: &Url| fetch_document(&weak, url)));

        Stack {
            seed,
            pool,
            lock_pool,
            config,
            clock,
            canaries,
            vendor,
            wire,
            secrets,
            kms,
            service,
            private,
            public,
            modes,
            callback,
            callbacks,
            exits: Mutex::new(Vec::new()),
            signer,
        }
    }

    /// The installed mode named `name`.
    pub fn mode(&self, name: &str) -> &Mode {
        self.modes
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("no mode named {name} on this stack"))
    }

    /// A connector token for `user`, as a Macro service mints it: issued
    /// now on the stack's clock, good for 300 s of it.
    pub fn token(&self, user: &MacroUserId) -> String {
        self.token_with(&self.signer, self.issue(user), self.clock.now())
    }

    /// A connector token for `user` as `agent` in `routine` would carry it,
    /// and its `jti`.
    pub fn agent_token(
        &self,
        user: &MacroUserId,
        agent: uuid::Uuid,
        routine: uuid::Uuid,
    ) -> (String, uuid::Uuid) {
        let issue = Issue {
            agent_id: Some(agent),
            routine_id: Some(routine),
            ..self.issue(user)
        };
        let claims = Claims::issue(issue, self.clock.now()).expect("claims");
        let token = futures::executor::block_on(connector_token::mint(&self.signer, &claims))
            .expect("a token");
        (token, claims.jti)
    }

    /// A connector token for `user` issued at `iat` (Unix seconds).
    pub fn token_issued_at(&self, user: &MacroUserId, iat: u64) -> String {
        self.token_with(&self.signer, self.issue(user), iat)
    }

    /// A connector token for `user` naming another audience.
    pub fn token_for_audience(&self, user: &MacroUserId, audience: &str) -> String {
        let issue = Issue {
            audience: audience.into(),
            ..self.issue(user)
        };
        self.token_with(&self.signer, issue, self.clock.now())
    }

    /// A connector token for `user` under the stack's `kid` but signed with
    /// another key.
    pub fn forged_token(&self, user: &MacroUserId) -> String {
        let pair = generate_keypair().expect("a key pair");
        let impostor = PemSigner::from_pkcs8_pem(TOKEN_KID, &pair.private_pem).expect("a signer");
        self.token_with(&impostor, self.issue(user), self.clock.now())
    }

    /// A Macro login (session) token for `user`, as Macro's auth signs it in
    /// an isolated stack (`macro_auth`'s testing secret): never accepted here.
    pub fn session_token(&self, user: &MacroUserId) -> String {
        let exp = self.clock.now().saturating_add(3600);
        encode_test_session(
            &MacroAccessToken {
                aud: String::new(),
                exp: usize::try_from(exp).expect("fits"),
                tid: "tenant".into(),
                iss: String::new(),
                email: user.email_str().to_owned(),
                fusion_user_id: "fusion-user".into(),
                macro_user_id: user.to_string(),
                macro_organization_id: None,
                root_macro_id: None,
            },
            "",
        )
        .expect("sign a test session")
    }

    fn issue(&self, user: &MacroUserId) -> Issue {
        Issue {
            issuer: TOKEN_ISSUER.into(),
            audience: TOKEN_AUDIENCE.into(),
            user: user.clone(),
            agent_id: None,
            agent_session_id: None,
            routine_id: None,
            ttl_secs: TOKEN_TTL_SECS,
        }
    }

    fn token_with(&self, signer: &PemSigner, issue: Issue, iat: u64) -> String {
        let claims = Claims::issue(issue, iat).expect("claims");
        // `PemSigner` signs in place: its future is ready at once.
        futures::executor::block_on(connector_token::mint(signer, &claims)).expect("a token")
    }

    /// Where the service's flows end: Macro's web app callback.
    pub fn web_callback(&self) -> Url {
        parse(WEB_CALLBACK)
    }

    /// The service's CIMD client ID on its public origin.
    pub fn client_metadata_url(&self) -> Url {
        let origin = self.config.public_origin.origin().ascii_serialization();
        parse(&format!("{origin}{CLIENT_METADATA_PATH}"))
    }

    /// Remembers `text` as something that left the service, with any
    /// `confirm` code in a URL hidden (see `leaks::hide_confirm`).
    pub fn note(&self, what: &str, text: &str) {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(crate::leaks::hide_confirm(&format!("{what}: {text}")));
    }

    /// Everything noted so far.
    pub fn exits(&self) -> Vec<String> {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Ends a test: scans for leaked canaries ([`Stack::assert_no_canary_leaked`])
    /// and closes both pools, so `#[sqlx::test]` can drop the database.
    pub async fn finish(self) {
        self.assert_no_canary_leaked().await;
        self.close().await;
    }

    /// Closes both pools without scanning.
    pub async fn close(self) {
        self.lock_pool.close().await;
        self.pool.close().await;
    }

    /// The clock's time.
    pub fn now(&self) -> u64 {
        self.clock.now()
    }
}

/// GETs a CIMD document from the public router, synchronously (the vendor's
/// fetch is a plain function): the handler does no I/O, so it is ready on
/// the first poll.
fn fetch_document(router: &Weak<axum::Router>, url: &Url) -> Option<Bytes> {
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    let router = router.upgrade()?;
    let host = url.host_str()?;
    let path = match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    };
    let req = http::Request::get(path)
        .header(http::header::HOST, host)
        .body(axum::body::Body::empty())
        .ok()?;
    futures::executor::block_on(async move {
        let res = (*router).clone().oneshot(req).await.ok()?;
        if res.status() != http::StatusCode::OK {
            return None;
        }
        res.into_body().collect().await.ok().map(|b| b.to_bytes())
    })
}

/// Parses a URL the suite wrote itself.
pub fn parse(url: &str) -> Url {
    Url::parse(url).unwrap_or_else(|e| panic!("{url} is not a URL: {e}"))
}
