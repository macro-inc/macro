//! The testkit's service suites through [`ConnectorClient`] over a real
//! socket: each world serves `connector_inbound`'s private router on an
//! ephemeral localhost port, and `Connect`, `Connections` and `Proxy` go
//! through the client to it. The hosted page, housekeeping and the metadata
//! documents have no client (a browser and the scheduler reach them), so
//! they go through `connector_e2e`'s in-process `EdgeClient` on the same
//! service.
//!
//! The server and the client run on one shared multi-thread runtime of
//! their own, the way they run in production. A case on a paused clock
//! (`start_paused`) would otherwise auto-advance its clock while a request
//! waits on the socket and fire its timeouts. Each call runs there from a
//! blocking task, which holds the test's clock still until the head is in;
//! a streamed body is read on the test's runtime as usual.
//!
//! The vendor is the environment's `FakeVendor`, paced ([`Paced`]): it hands
//! a streamed body's frames over all at once, and on a socket frames ready
//! together leave in one write and arrive as one, as would a body broken
//! right after its first bytes lose its head with the connection. A real
//! provider's frames come with gaps, so the vendor's do too. A client that
//! buffered would still deliver one frame, so the suites' streaming checks
//! keep their meaning.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use async_trait::async_trait;
use axum::serve::ListenerExt;
use bytes::Bytes;
use connector_client::{BearerTokens, ConnectorClient};
use connector_core::catalog::DefinitionCatalog;
use connector_core::model::BoxError;
use connector_core::model::{
    Body, Caller, ConnectOptions, ConnectSession, ConnectTarget, Connection, ConnectionId,
    MacroUserId, Provider, Result, Secret, SessionId, SessionOutcome,
};
use connector_core::ports::inbound::{Connect, Connections, Proxy};
use connector_core::ports::outbound::Transport;
use connector_core::service::ConnectorService;
use connector_e2e::EdgeClient;
use connector_e2e::client::PROVIDERS_CALLER;
use connector_inbound::{EdgeState, private_router};
use connector_testkit::World;
use connector_testkit::adapters::TestMacroTokens;
use connector_testkit::world::{Env, Implementation, Inbound};
use http_body::Frame;
use http_body_util::BodyExt;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use url::Url;

connector_testkit::service_suites!(OverSocket);

/// The caller suite (not in `service_suites!`): the caller's agent, routine
/// and token ID ride the token the client mints for it to the audit.
mod caller {
    connector_testkit::caller_suite!(super::OverSocket);
}

/// Where the servers and clients run: not the test's runtime (see the
/// module docs).
static SOCKETS: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap_or_else(|e| panic!("the sockets runtime: {e}"))
});

/// `fut` on [`SOCKETS`], awaited from a blocking task so a paused test
/// clock doesn't advance meanwhile.
async fn on_sockets<F>(fut: F) -> F::Output
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let handle = SOCKETS.handle().clone();
    tokio::task::spawn_blocking(move || handle.block_on(fut))
        .await
        .unwrap_or_else(|e| panic!("a call on the sockets runtime: {e}"))
}

/// The testkit's Macro tokens, minted per call.
struct TestBearer(Arc<TestMacroTokens>);

#[async_trait]
impl BearerTokens for TestBearer {
    async fn token(&self, caller: &Caller) -> Result<Secret> {
        Ok(Secret(self.0.issue_caller(caller)))
    }
}

/// Stops the server when the world drops it.
struct Server {
    stop: Option<oneshot::Sender<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

/// The client, run on [`SOCKETS`], holding its server up.
struct Socket {
    client: Arc<ConnectorClient>,
    _server: Server,
}

/// The testkit `Implementation`: see the module docs.
#[derive(Clone, Copy, Debug, Default)]
struct OverSocket;

#[async_trait]
impl Implementation for OverSocket {
    async fn build(&self, env: &Env) -> Inbound {
        let catalog = Arc::new(DefinitionCatalog::new(env.defs(), env.catalog_env()));
        let mut ports = env.ports();
        ports.http = Arc::new(Paced(ports.http));
        let service = Arc::new(ConnectorService::new(ports, catalog, env.config.clone()));
        let edge = Arc::new(EdgeClient::with_test_tokens(
            service.clone(),
            env.tokens.clone(),
            env.config.clone(),
        ));

        let listener = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap_or_else(|e| panic!("an ephemeral port: {e}"));
        listener
            .set_nonblocking(true)
            .unwrap_or_else(|e| panic!("a nonblocking listener: {e}"));
        let addr: SocketAddr = listener
            .local_addr()
            .unwrap_or_else(|e| panic!("the listener's address: {e}"));
        let (stop, stopped) = oneshot::channel::<()>();
        let state = EdgeState::new(service, env.tokens.clone());
        SOCKETS.spawn(async move {
            let listener = tokio::net::TcpListener::from_std(listener)
                .unwrap_or_else(|e| panic!("a tokio listener: {e}"))
                .tap_io(|tcp| {
                    let _ = tcp.set_nodelay(true);
                });
            // Built here: the router's tracing layer needs a runtime.
            let router = private_router(state);
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await;
        });

        let base = Url::parse(&format!("http://{addr}"))
            .unwrap_or_else(|e| panic!("the server's URL: {e}"));
        let tokens = Arc::new(TestBearer(env.tokens.clone()));
        let client = ConnectorClient::new(base, tokens)
            .unwrap_or_else(|e| panic!("the client: {e}"))
            .with_providers_caller(World::user(PROVIDERS_CALLER));
        let socket = Arc::new(Socket {
            client: Arc::new(client),
            _server: Server { stop: Some(stop) },
        });

        Inbound {
            connect: socket.clone(),
            connections: socket.clone(),
            proxy: socket,
            hosted: edge.clone(),
            housekeeping: edge.clone(),
            metadata: edge,
        }
    }
}

#[async_trait]
impl Connect for Socket {
    async fn providers(&self) -> Result<Vec<Provider>> {
        let client = self.client.clone();
        on_sockets(async move { client.providers().await }).await
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        let (client, user) = (self.client.clone(), user.clone());
        on_sockets(async move { client.begin(&user, target, opts).await }).await
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        let (client, user, id) = (self.client.clone(), user.clone(), id.clone());
        on_sockets(async move { client.session(&user, &id).await }).await
    }

    async fn confirm(&self, user: &MacroUserId, id: &SessionId, code: &str) -> Result<Connection> {
        let (client, user, id, code) = (
            self.client.clone(),
            user.clone(),
            id.clone(),
            code.to_owned(),
        );
        on_sockets(async move { client.confirm(&user, &id, &code).await }).await
    }
}

#[async_trait]
impl Connections for Socket {
    async fn list(&self, user: &MacroUserId) -> Result<Vec<Connection>> {
        let (client, user) = (self.client.clone(), user.clone());
        on_sockets(async move { client.list(&user).await }).await
    }

    async fn get(&self, user: &MacroUserId, id: &ConnectionId) -> Result<Connection> {
        let (client, user, id) = (self.client.clone(), user.clone(), id.clone());
        on_sockets(async move { client.get(&user, &id).await }).await
    }

    async fn disconnect(&self, user: &MacroUserId, id: &ConnectionId) -> Result<()> {
        let (client, user, id) = (self.client.clone(), user.clone(), id.clone());
        on_sockets(async move { client.disconnect(&user, &id).await }).await
    }
}

#[async_trait]
impl Proxy for Socket {
    async fn call(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let (client, user, id) = (self.client.clone(), user.clone(), id.clone());
        on_sockets(async move { client.call(&user, &id, req).await }).await
    }

    async fn call_as(
        &self,
        caller: &Caller,
        id: &ConnectionId,
        req: http::Request<Bytes>,
    ) -> Result<http::Response<Body>> {
        let (client, caller, id) = (self.client.clone(), caller.clone(), id.clone());
        on_sockets(async move { client.call_as(&caller, &id, req).await }).await
    }
}

/// The gap [`Paced`] leaves after each frame of a streamed body.
const FRAME_GAP: Duration = Duration::from_millis(5);

/// The vendor across a network: a streamed body's frames come apart (see
/// the module docs). Everything else passes straight through.
struct Paced(Arc<dyn Transport>);

#[async_trait]
impl Transport for Paced {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        self.0.send(req).await
    }

    async fn stream(&self, req: http::Request<Bytes>) -> Result<http::Response<Body>> {
        let response = self.0.stream(req).await?;
        Ok(response.map(|body| {
            PacedBody {
                inner: body,
                gap: None,
            }
            .boxed_unsync()
        }))
    }
}

/// A body that waits [`FRAME_GAP`] (on the runtime polling it: the
/// server's, never a paused test clock) after each frame.
struct PacedBody {
    inner: Body,
    gap: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl http_body::Body for PacedBody {
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, BoxError>>> {
        let this = self.get_mut();
        if let Some(gap) = &mut this.gap {
            ready!(gap.as_mut().poll(cx));
            this.gap = None;
        }
        let frame = ready!(Pin::new(&mut this.inner).poll_frame(cx));
        if frame.is_some() {
            this.gap = Some(Box::pin(tokio::time::sleep(FRAME_GAP)));
        }
        Poll::Ready(frame)
    }
}
