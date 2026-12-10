//! A gRPC server for a service's generated tonic services.
//!
//! [`ServerBuilder`] collects the services and their descriptor sets, and
//! adds what every server has: health (`grpc.health.v1`, each service
//! serving while up, not serving once it drains) and reflection (so
//! `grpcurl` and `grpcui` need no `.proto`, and decode the error details).
//! [`RpcServer`] serves HTTP/2 connections through one stack per
//! connection: a span per call ([`crate::telemetry`]) and the server's
//! deadline cap ([`crate::deadline`]). There is no concurrency limit or
//! load shedding: one caller usually multiplexes all its calls on one
//! connection, so a per-connection limit would refuse its short calls
//! behind its long ones; HTTP/2's `max_concurrent_streams` bounds a
//! connection, and a service bounds its own expensive work.
//!
//! [`RpcServer::serve_tls`] is the mTLS accept loop: every handshake,
//! connection and stream runs on the caller's `TaskTracker`. The client
//! certificate's URI SAN, when it names one, is the caller's
//! [`PeerIdentity`] on every request of its connection, and `rpc.caller` on
//! each call's span. A stop
//! signal lets calls in flight finish within the connection drain grace.
//! A stream that lasts as long as its caller wants (an exec) can end as
//! soon as the stop signal arrives, through [`Draining`] and [`end_on_drain`].
//! Compression and message limits are
//! the generated service's to set (its builder methods), with
//! [`crate::COMPRESSION`].

use std::convert::Infallible;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::server::NamedService;
use tonic::service::{Routes, RoutesBuilder};
use tower::ServiceBuilder;

use crate::deadline::ServerDeadlineLayer;
#[cfg(any(test, feature = "test-support"))]
pub use crate::policy::AllowAll;
pub use crate::policy::{
    CallerPolicy, InvalidSpiffeIdentity, PinnedPeerPolicy, RpcMethod, SpiffeEnvironment,
    SpiffeIdentity, SpiffePolicy, UnknownCaller, authorize_spiffe, parse_caller,
};

#[cfg(test)]
mod test;

/// How a server runs.
#[derive(Debug, Clone)]
pub struct ServerSettings {
    /// The longest a call may take to start answering, whatever deadline
    /// its caller sent: all of a unary call, the start of a stream.
    pub request_timeout: Duration,
    /// HTTP/2 streams (calls) one connection may have open; a client
    /// beyond it waits for one to end.
    pub max_concurrent_streams: u32,
    /// How often an idle connection is pinged.
    pub http2_keepalive_interval: Duration,
    /// How long a ping may go unanswered before the connection is closed.
    pub http2_keepalive_timeout: Duration,
    /// How long a TLS handshake may take before the connection is dropped.
    pub handshake_timeout: Duration,
    /// How long a connection lives before the server asks its client to
    /// reconnect (an HTTP/2 GOAWAY): a long-lived connection through a
    /// layer-4 load balancer then re-spreads over new tasks, and a client
    /// presents a re-issued certificate. `None`: as long as the client
    /// keeps it.
    pub max_connection_age: Option<Duration>,
    /// How long calls in flight may run before a draining connection is
    /// dropped, after [`Self::max_connection_age`] or server shutdown.
    pub max_connection_age_grace: Duration,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            request_timeout: Duration::from_secs(600),
            max_concurrent_streams: 256,
            http2_keepalive_interval: Duration::from_secs(20),
            http2_keepalive_timeout: Duration::from_secs(10),
            handshake_timeout: Duration::from_secs(10),
            max_connection_age: None,
            max_connection_age_grace: Duration::from_secs(30),
        }
    }
}

/// The server could not be built.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    /// The reflection service could not read a descriptor set.
    #[error("reflection: {0}")]
    Reflection(#[from] tonic_reflection::server::Error),
}

/// Collects the services of an [`RpcServer`].
pub struct ServerBuilder {
    routes: RoutesBuilder,
    services: Vec<&'static str>,
    descriptor_sets: Vec<&'static [u8]>,
    settings: ServerSettings,
}

impl ServerBuilder {
    /// A server run with `settings`.
    pub fn new(settings: ServerSettings) -> Self {
        Self {
            routes: RoutesBuilder::default(),
            services: Vec::new(),
            descriptor_sets: Vec::new(),
            settings,
        }
    }

    /// Serve `service`, a generated tonic server; health reports it by its
    /// full name.
    pub fn add_service<Service>(mut self, service: Service) -> Self
    where
        Service: tower::Service<
                http::Request<tonic::body::Body>,
                Response = http::Response<tonic::body::Body>,
                Error = Infallible,
            > + NamedService
            + Clone
            + Send
            + Sync
            + 'static,
        Service::Future: Send + 'static,
    {
        self.routes.add_service(service);
        self.services.push(Service::NAME);
        self
    }

    /// Describe the services in reflection with `descriptor_set`, an
    /// encoded `FileDescriptorSet`.
    pub fn descriptor_set(mut self, descriptor_set: &'static [u8]) -> Self {
        self.descriptor_sets.push(descriptor_set);
        self
    }

    /// The server, every service reported serving.
    pub async fn build(mut self) -> Result<RpcServer, ServerError> {
        let mut reflection = tonic_reflection::server::Builder::configure()
            .register_encoded_file_descriptor_set(tonic_health::pb::FILE_DESCRIPTOR_SET)
            // `google.rpc.ErrorInfo`, so tools decode the error details.
            .register_encoded_file_descriptor_set(tonic_types::pb::FILE_DESCRIPTOR_SET);
        for descriptor_set in self.descriptor_sets {
            reflection = reflection.register_encoded_file_descriptor_set(descriptor_set);
        }
        let health = tonic_health::server::HealthReporter::new();
        let health_service = tonic_health::pb::health_server::HealthServer::new(DrainingHealth(
            tonic_health::server::HealthService::from_health_reporter(health.clone()),
        ));
        for service in &self.services {
            health
                .set_service_status(*service, tonic_health::ServingStatus::Serving)
                .await;
        }
        self.routes
            .add_service(health_service)
            .add_service(DrainingReflection(reflection.build_v1()?));
        Ok(RpcServer {
            routes: self.routes.routes().prepare(),
            health,
            services: Arc::from(self.services),
            settings: self.settings,
        })
    }
}

/// `grpc.health.v1`, its `Watch` streams ended at [`Draining`] (a watcher
/// lasts as long as it wants, and a stop must not wait on it) or at the
/// caller's deadline.
struct DrainingHealth(tonic_health::server::HealthService);

// `#[async_trait]`: tonic-health's generated trait is declared with it.
#[tonic::async_trait]
impl tonic_health::pb::health_server::Health for DrainingHealth {
    async fn check(
        &self,
        request: tonic::Request<tonic_health::pb::HealthCheckRequest>,
    ) -> Result<tonic::Response<tonic_health::pb::HealthCheckResponse>, tonic::Status> {
        self.0.check(request).await
    }

    type WatchStream = futures::stream::BoxStream<
        'static,
        Result<tonic_health::pb::HealthCheckResponse, tonic::Status>,
    >;

    async fn watch(
        &self,
        request: tonic::Request<tonic_health::pb::HealthCheckRequest>,
    ) -> Result<tonic::Response<Self::WatchStream>, tonic::Status> {
        let draining = Draining::of(&request);
        let deadline = crate::deadline::caller_deadline(&request);
        let statuses = self.0.watch(request).await?.into_inner();
        let statuses = Box::pin(end_on_drain(statuses, draining, || {
            tonic::Status::unavailable("the server is stopping")
        }));
        let statuses = crate::deadline::bounded(statuses, deadline, || {
            tonic::Status::deadline_exceeded("the caller's deadline passed")
        });
        Ok(tonic::Response::new(Box::pin(statuses)))
    }
}

/// Reflection, its streams ended at [`Draining`]: a client (`grpcurl`,
/// `grpcui`) keeps its stream open as long as it likes, and a stop must not
/// wait on it. End both bodies because the reflection service reads the
/// request in a separate task that can outlive the response stream.
#[derive(Clone)]
struct DrainingReflection<Inner>(Inner);

impl<Inner: NamedService> NamedService for DrainingReflection<Inner> {
    const NAME: &'static str = Inner::NAME;
}

impl<Inner> tower::Service<http::Request<tonic::body::Body>> for DrainingReflection<Inner>
where
    Inner: tower::Service<
            http::Request<tonic::body::Body>,
            Response = http::Response<tonic::body::Body>,
            Error = Infallible,
        >,
    Inner::Future: Send + 'static,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = Infallible;
    type Future =
        std::pin::Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(
        &mut self,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.0.poll_ready(context)
    }

    fn call(&mut self, request: http::Request<tonic::body::Body>) -> Self::Future {
        let Some(Draining(token)) = request.extensions().get::<Draining>().cloned() else {
            return Box::pin(self.0.call(request));
        };
        let request = request.map(|body| DrainingBody::wrap(body, token.clone(), false));
        let answer = self.0.call(request);
        Box::pin(async move {
            let answer = answer.await?;
            Ok(answer.map(|body| DrainingBody::wrap(body, token, true)))
        })
    }
}

/// Close the request body and send `UNAVAILABLE` on the response at drain.
struct DrainingBody {
    body: Option<tonic::body::Body>,
    drained: std::pin::Pin<Box<tokio_util::sync::WaitForCancellationFutureOwned>>,
    send_status: bool,
}

impl DrainingBody {
    fn wrap(
        body: tonic::body::Body,
        token: CancellationToken,
        send_status: bool,
    ) -> tonic::body::Body {
        tonic::body::Body::new(Self {
            body: Some(body),
            drained: Box::pin(token.cancelled_owned()),
            send_status,
        })
    }
}

impl http_body::Body for DrainingBody {
    type Data = bytes::Bytes;
    type Error = tonic::Status;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        use std::task::Poll;
        if self.body.is_some() && self.drained.as_mut().poll(context).is_ready() {
            self.body = None;
            if self.send_status {
                let mut trailers = http::HeaderMap::new();
                let stopping = tonic::Status::unavailable("the server is stopping");
                return Poll::Ready(Some(match stopping.add_header(&mut trailers) {
                    Ok(()) => Ok(http_body::Frame::trailers(trailers)),
                    Err(status) => Err(status),
                }));
            }
        }
        let frame = self.body.as_mut().map_or(Poll::Ready(None), |body| {
            std::pin::Pin::new(body).poll_frame(context)
        });
        match &frame {
            Poll::Ready(None | Some(Err(_))) => self.body = None,
            Poll::Ready(Some(Ok(frame))) if frame.is_trailers() => self.body = None,
            _ => {}
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.body
            .as_ref()
            .is_none_or(http_body::Body::is_end_stream)
    }
}

/// A built server; see [`ServerBuilder`].
#[derive(Clone)]
pub struct RpcServer {
    routes: Routes,
    health: tonic_health::server::HealthReporter,
    services: Arc<[&'static str]>,
    settings: ServerSettings,
}

/// Runs hyper's tasks (one per HTTP/2 stream) on a `TaskTracker`.
#[derive(Clone)]
struct TrackedExecutor(TaskTracker);

impl<Task> hyper::rt::Executor<Task> for TrackedExecutor
where
    Task: Future + Send + 'static,
    Task::Output: Send + 'static,
{
    fn execute(&self, task: Task) {
        self.0.spawn(task);
    }
}

impl RpcServer {
    /// Report `service` (its full name) to `grpc.health.v1` as serving or
    /// not, e.g. while it cannot take work; it starts serving at
    /// [`ServerBuilder::build`] and stops at shutdown.
    pub async fn set_serving(&self, service: &str, serving: bool) {
        let status = if serving {
            tonic_health::ServingStatus::Serving
        } else {
            tonic_health::ServingStatus::NotServing
        };
        self.health.set_service_status(service, status).await;
    }

    /// Accept mTLS connections (`tls`, e.g. from `pinned_tls`; it must
    /// offer ALPN `h2`) on `listener` until `shutdown`, each handshake and
    /// connection a task on `tasks`. Then every service turns
    /// `NOT_SERVING` and connections stop taking calls. Calls in flight can
    /// finish during [`ServerSettings::max_connection_age_grace`].
    /// `tasks.wait()` waits for the connections and their stream tasks.
    pub async fn serve_tls(
        self,
        listener: TcpListener,
        tls: Arc<rustls::ServerConfig>,
        tasks: TaskTracker,
        shutdown: CancellationToken,
    ) {
        let acceptor = tokio_rustls::TlsAcceptor::from(tls);
        let mut backoff = AcceptBackoff::default();
        loop {
            let (stream, peer) = tokio::select! {
                () = shutdown.cancelled() => break,
                accepted = listener.accept() => match accepted {
                    Ok(accepted) => {
                        backoff.reset();
                        accepted
                    }
                    Err(error) => {
                        tracing::warn!(error = %error, "rpc accept failed");
                        if let Some(pause) = backoff.after(&error) {
                            tokio::select! {
                                () = shutdown.cancelled() => break,
                                () = tokio::time::sleep(pause) => {}
                            }
                        }
                        continue;
                    }
                },
            };
            if let Err(error) = stream.set_nodelay(true) {
                tracing::debug!(peer = %peer, error = %error, "rpc nodelay not set");
            }
            let acceptor = acceptor.clone();
            let server = self.clone();
            let connection_tasks = tasks.clone();
            let shutdown = shutdown.clone();
            let handshake_timeout = self.settings.handshake_timeout;
            tasks.spawn(async move {
                let handshake = tokio::time::timeout(handshake_timeout, acceptor.accept(stream));
                let stream = tokio::select! {
                    () = shutdown.cancelled() => return,
                    handshake = handshake => match handshake {
                        Ok(Ok(stream)) => stream,
                        Ok(Err(error)) => {
                            tracing::warn!(peer = %peer, error = %error, "rpc TLS handshake refused");
                            return;
                        }
                        Err(_) => {
                            tracing::warn!(peer = %peer, "rpc TLS handshake timed out");
                            return;
                        }
                    },
                };
                let peer = stream
                    .get_ref()
                    .1
                    .peer_certificates()
                    .and_then(<[_]>::first)
                    .and_then(|leaf| PeerIdentity::of_certificate(leaf.as_ref()));
                server
                    .serve_connection_from(stream, peer, connection_tasks, shutdown)
                    .await;
            });
        }
        // `""` is the server as a whole.
        for service in self.services.iter().copied().chain([""]) {
            self.health
                .set_service_status(service, tonic_health::ServingStatus::NotServing)
                .await;
        }
    }

    /// Serve one connection (already authenticated) until it closes; on
    /// `shutdown` it takes no new calls and lets the ones in flight finish
    /// within [`ServerSettings::max_connection_age_grace`].
    /// Its requests carry no [`PeerIdentity`].
    pub async fn serve_connection<Io>(
        &self,
        io: Io,
        tasks: TaskTracker,
        shutdown: CancellationToken,
    ) where
        Io: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        self.serve_connection_from(io, None, tasks, shutdown).await;
    }

    /// [`Self::serve_connection`], every request carrying `peer`: the
    /// identity the connection's authentication established.
    pub async fn serve_connection_from<Io>(
        &self,
        io: Io,
        peer: Option<PeerIdentity>,
        tasks: TaskTracker,
        shutdown: CancellationToken,
    ) where
        Io: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let draining = Draining(shutdown.clone());
        let service = ServiceBuilder::new()
            .map_request(move |mut request: http::Request<hyper::body::Incoming>| {
                if let Some(peer) = &peer {
                    request.extensions_mut().insert(peer.clone());
                }
                request
            })
            .layer(crate::telemetry::server_layer())
            .map_request(move |mut request: http::Request<hyper::body::Incoming>| {
                request.extensions_mut().insert(draining.clone());
                request
            })
            .layer(ServerDeadlineLayer::new(self.settings.request_timeout))
            .service(self.routes.clone());

        let mut http2 = hyper::server::conn::http2::Builder::new(TrackedExecutor(tasks));
        http2
            .timer(TokioTimer::new())
            .max_concurrent_streams(self.settings.max_concurrent_streams)
            .initial_stream_window_size(crate::client::STREAM_WINDOW_BYTES)
            .initial_connection_window_size(crate::client::CONNECTION_WINDOW_BYTES)
            .keep_alive_interval(self.settings.http2_keepalive_interval)
            .keep_alive_timeout(self.settings.http2_keepalive_timeout);
        let connection =
            http2.serve_connection(TokioIo::new(io), TowerToHyperService::new(service));
        let mut connection = std::pin::pin!(connection);
        let drain = async {
            let aged = async {
                match self.settings.max_connection_age {
                    Some(age) => tokio::time::sleep(age).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = shutdown.cancelled() => (),
                () = aged => (),
            }
        };
        let result = tokio::select! {
            result = connection.as_mut() => result,
            () = drain => {
                connection.as_mut().graceful_shutdown();
                // A peer that stops granting HTTP/2 send capacity can keep
                // Hyper from polling a body even after drain is signaled.
                let grace = self.settings.max_connection_age_grace;
                match tokio::time::timeout(grace, connection.as_mut()).await {
                    Ok(result) => result,
                    Err(_) => {
                        tracing::debug!("rpc connection dropped after its drain grace");
                        Ok(())
                    }
                }
            }
        };
        if let Err(error) = result {
            tracing::debug!(error = %error, "rpc connection ended");
        }
    }
}

/// The first pause after an accept error that is not one connection's.
const FIRST_ACCEPT_BACKOFF: Duration = Duration::from_millis(5);
/// The longest pause between accepts.
const MAX_ACCEPT_BACKOFF: Duration = Duration::from_secs(1);

/// How long the accept loop pauses after an error. A connection that
/// failed before it was accepted is retried at once; any other error
/// (out of file descriptors or memory) repeats until something frees up,
/// so the loop pauses, doubling up to [`MAX_ACCEPT_BACKOFF`], instead of
/// spinning.
#[derive(Debug, Default)]
struct AcceptBackoff {
    next: Option<Duration>,
}

impl AcceptBackoff {
    /// The pause after `error`, if any.
    fn after(&mut self, error: &std::io::Error) -> Option<Duration> {
        use std::io::ErrorKind;
        if matches!(
            error.kind(),
            ErrorKind::ConnectionAborted
                | ErrorKind::ConnectionReset
                | ErrorKind::ConnectionRefused
        ) {
            return None;
        }
        let pause = self.next.unwrap_or(FIRST_ACCEPT_BACKOFF);
        self.next = Some((pause * 2).min(MAX_ACCEPT_BACKOFF));
        Some(pause)
    }

    /// A connection was accepted: the next error starts over.
    fn reset(&mut self) {
        self.next = None;
    }
}

/// Who called: the URI SAN of the caller's verified client certificate, e.g.
/// `spiffe://macro.com/prd/email-service`. On every request of a connection
/// whose certificate names exactly one; a service decides what each
/// identity may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerIdentity(String);

impl PeerIdentity {
    /// An identity as a certificate would carry it, for a test that serves
    /// a connection as a given caller ([`RpcServer::serve_connection_from`]).
    pub fn new(identity: impl Into<String>) -> Self {
        Self(identity.into())
    }

    /// The single URI SAN of a DER certificate; none when it has none or
    /// several.
    pub(crate) fn of_certificate(certificate: &[u8]) -> Option<Self> {
        match crate::tls::uri_names(certificate).as_slice() {
            [identity] => Some(Self(identity.clone())),
            _ => None,
        }
    }

    /// The caller of `request`; `None` when its connection established none.
    pub fn of<Message>(request: &tonic::Request<Message>) -> Option<&Self> {
        request.extensions().get::<Self>()
    }

    /// The identity, e.g. `spiffe://macro.com/prd/email-service`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// On every request: cancelled once the server drains (its stop signal).
#[derive(Debug, Clone)]
pub struct Draining(CancellationToken);

impl Draining {
    /// The token of `request`'s server; `None` outside one (a test calling
    /// an adapter directly).
    pub fn of<Message>(request: &tonic::Request<Message>) -> Option<Self> {
        request.extensions().get::<Self>().cloned()
    }
}

/// `stream` until it ends or `draining` fires; then one `drained()` error,
/// and the stream is dropped. For a stream that runs as long as its caller
/// wants: a stop signal must not wait on it.
pub fn end_on_drain<Item, Error, Inner>(
    stream: Inner,
    draining: Option<Draining>,
    drained: fn() -> Error,
) -> impl futures::Stream<Item = Result<Item, Error>> + Send
where
    Item: Send,
    Error: Send,
    Inner: futures::Stream<Item = Result<Item, Error>> + Send + Unpin,
{
    use futures::StreamExt;
    futures::stream::unfold(Some(stream), move |stream| {
        let draining = draining.clone();
        async move {
            let mut stream = stream?;
            let Some(Draining(token)) = draining else {
                let item = stream.next().await?;
                return Some((item, Some(stream)));
            };
            tokio::select! {
                item = stream.next() => Some((item?, Some(stream))),
                () = token.cancelled() => Some((Err(drained()), None)),
            }
        }
    })
}
