//! What a service's client is built from: [`channel`] (the mTLS
//! connection, pinned or CA-signed), [`traced`] (trace context on every
//! call), and the call helpers [`unary`] and [`bidirectional`], which put a
//! `rpc.client` span and a deadline on every call and turn its status into
//! an [`RpcError`].
//!
//! A unary call's deadline covers all of its attempts; only a call marked
//! [`Idempotency::Idempotent`] is sent again, and only when the service was
//! never reached (tonic has no retry policy of its own). A stream's
//! deadline, when it has one, covers the whole stream: the server is told
//! (`grpc-timeout`) and the client stops reading at it too.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use futures::stream::BoxStream;
use futures::{Stream, StreamExt};
use hyper_util::rt::TokioIo;
use sync_wrapper::SyncStream;
use tokio::time::Instant;
use tonic::transport::{Channel, Uri};
use tonic::{Request, Response, Status, Streaming};
use tracing::Instrument;
use zeroize::Zeroizing;

use crate::deadline::{MAX_GRPC_TIMEOUT, bounded, instant_after};
use crate::error::{ErrorCodes, RpcError, never_reached};
use crate::telemetry::{InjectTraceContext, client_span, record_client_status};

#[cfg(test)]
mod test;

/// Attempts of an idempotent unary call while the service cannot be
/// reached.
const ATTEMPTS: u32 = 3;
/// Wait before the second attempt; doubled for each later one.
const FIRST_BACKOFF: Duration = Duration::from_millis(200);
/// HTTP/2 pings, while idle too: a dead server is noticed before a call.
const HTTP2_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(20);
const HTTP2_KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(10);
/// What one stream may have received and not yet read.
pub(crate) const STREAM_WINDOW_BYTES: u32 = 1024 * 1024;
/// What one connection may: many streams' worth, so a few streams whose
/// readers stall (a busy exec) never stop the others sharing it.
pub(crate) const CONNECTION_WINDOW_BYTES: u32 = 64 * STREAM_WINDOW_BYTES;
/// The port of an `https` URL without one.
const HTTPS_PORT: u16 = 443;

/// Where a server is and how to authenticate to it.
#[derive(Debug, Clone)]
pub struct Endpoint {
    /// e.g. `https://10.150.0.17:8445`.
    pub url: String,
    /// Our certificate and what we trust of the server's.
    pub credentials: Credentials,
    /// Deadline of a TCP connect and TLS handshake.
    pub connect_timeout: Duration,
}

/// The two mTLS models.
#[derive(Clone)]
pub enum Credentials {
    /// Self-signed certificates on both sides, each pinning the other's
    /// (`pinned_tls`): the Firecracker host agents.
    Pinned {
        /// PEM certificate the server pins.
        certificate_pem: String,
        /// Its PEM private key.
        key_pem: Zeroizing<String>,
        /// The server's own PEM certificate, the only one accepted.
        server_certificate_pem: String,
    },
    /// Leaf certificates a private CA issued ([`crate::tls`]): services
    /// inside Macro's network.
    CaSigned {
        /// The PEM CA certificates trusted (one, or two while the CA
        /// rotates).
        ca_bundle_pem: String,
        /// Our PEM leaf certificate (and any intermediates).
        certificate_pem: String,
        /// Its PEM private key.
        key_pem: Zeroizing<String>,
        /// The service the server must be: a URI SAN of its leaf, e.g.
        /// `spiffe://macro.com/prd/authentication-service`. The URL's host
        /// is not checked.
        server_identity: String,
    },
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Pinned { .. } => "Pinned",
            Self::CaSigned { .. } => "CaSigned",
        })
    }
}

/// A channel could not be built.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    /// The pinned certificates or key could not be used.
    #[error("TLS credentials: {0}")]
    Credentials(#[from] pinned_tls::InvalidCredentials),
    /// The CA bundle, certificate or key could not be used.
    #[error("TLS credentials: {0}")]
    CaCredentials(#[from] crate::tls::InvalidCaCredentials),
    /// The URL is not usable.
    #[error("endpoint: {0}")]
    Endpoint(#[from] tonic::transport::Error),
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// A channel to `endpoint` over mTLS with HTTP/2 keepalive. It connects on
/// the first call and reconnects as needed.
pub fn channel(endpoint: &Endpoint) -> Result<Channel, ConnectError> {
    let mut tls = match &endpoint.credentials {
        Credentials::Pinned {
            certificate_pem,
            key_pem,
            server_certificate_pem,
        } => pinned_tls::client_config(certificate_pem, key_pem, server_certificate_pem)?,
        Credentials::CaSigned {
            ca_bundle_pem,
            certificate_pem,
            key_pem,
            server_identity,
        } => crate::tls::client_config(ca_bundle_pem, certificate_pem, key_pem, server_identity)?,
    };
    tls.alpn_protocols = vec![b"h2".to_vec()];
    let tls = tokio_rustls::TlsConnector::from(Arc::new(tls));

    // TCP, then TLS. The pinned verifier ignores the server name, but
    // rustls needs one.
    let connector = tower::service_fn(move |uri: Uri| {
        let tls = tls.clone();
        async move {
            let host = uri
                .host()
                .ok_or("the endpoint URL has no host")?
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_owned();
            let port = uri.port_u16().unwrap_or(HTTPS_PORT);
            let tcp = tokio::net::TcpStream::connect((host.as_str(), port)).await?;
            tcp.set_nodelay(true)?;
            let server_name = rustls::pki_types::ServerName::try_from(host)?;
            let stream = tls.connect(server_name, tcp).await?;
            Ok::<_, BoxError>(TokioIo::new(stream))
        }
    });

    Ok(
        tonic::transport::Endpoint::from_shared(endpoint.url.clone())?
            .connect_timeout(endpoint.connect_timeout)
            .http2_keep_alive_interval(HTTP2_KEEPALIVE_INTERVAL)
            .keep_alive_timeout(HTTP2_KEEPALIVE_TIMEOUT)
            .keep_alive_while_idle(true)
            .initial_stream_window_size(STREAM_WINDOW_BYTES)
            .initial_connection_window_size(CONNECTION_WINDOW_BYTES)
            .connect_with_connector_lazy(connector),
    )
}

/// A channel that sends the caller's trace context with every call: what
/// a generated client is built over.
pub type TracedChannel = InjectTraceContext<Channel>;

/// `channel`, sending the caller's trace context with every call.
pub fn traced(channel: Channel) -> TracedChannel {
    InjectTraceContext::new(channel)
}

/// Whether a call may be sent twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idempotency {
    /// Repeating it does the work at most once: retried when the service
    /// was never reached.
    Idempotent,
    /// Sent once.
    Once,
}

/// The name of a call: its service's full name and the method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Method {
    /// `package.Service`.
    pub service: &'static str,
    /// The RPC's name.
    pub method: &'static str,
}

/// Send `message` with `call` under a `rpc.client` span, within `timeout`
/// (all attempts together), retrying an [`Idempotency::Idempotent`] call
/// while the service cannot be reached.
pub async fn unary<Codes, Message, Answer, Call, Answered>(
    method: Method,
    idempotency: Idempotency,
    timeout: Duration,
    message: Message,
    call: Call,
) -> Result<Answer, RpcError<Codes>>
where
    Codes: ErrorCodes,
    Message: Clone,
    Call: Fn(Request<Message>) -> Answered,
    Answered: Future<Output = Result<Response<Answer>, Status>>,
{
    let span = client_span(method.service, method.method);
    let deadline = instant_after(timeout);
    let attempts = async {
        let mut backoff = FIRST_BACKOFF;
        let mut attempt = 1;
        loop {
            // An attempt is never sent past the deadline (`timeout_at`
            // would still take an answer that is ready at once).
            if Instant::now() >= deadline {
                let status = Status::deadline_exceeded("the client's deadline passed");
                return (attempt, Err(status));
            }
            let mut request = Request::new(message.clone());
            let now = Instant::now();
            if now >= deadline {
                let status = Status::deadline_exceeded("the client's deadline passed");
                return (attempt, Err(status));
            }
            let remaining = deadline.duration_since(now);
            request.set_timeout(remaining);
            let status = match tokio::time::timeout_at(deadline, call(request)).await {
                Ok(Ok(response)) => return (attempt, Ok(response.into_inner())),
                Ok(Err(status)) => status,
                Err(_) => Status::deadline_exceeded("the client's deadline passed"),
            };
            let retry = idempotency == Idempotency::Idempotent
                && attempt < ATTEMPTS
                && never_reached::<Codes>(&status)
                && instant_after(backoff) < deadline;
            if !retry {
                return (attempt, Err(status));
            }
            tracing::debug!(attempt, error = %status, "service unreachable; retrying");
            tokio::time::sleep(backoff).await;
            backoff *= 2;
            attempt += 1;
        }
    };
    let (attempts, result) = attempts.instrument(span.clone()).await;
    span.record("rpc.attempts", attempts);
    match result {
        Ok(answer) => {
            record_client_status(&span, tonic::Code::Ok);
            Ok(answer)
        }
        Err(status) => {
            let error = RpcError::from_status(&status, Instant::now() >= deadline);
            record_client_status(&span, error.grpc_code());
            Err(error)
        }
    }
}

/// Open a bidirectional stream with `call`, sending `outgoing`. Starting it
/// (until the server answers its headers) takes at most `start_timeout`.
/// `deadline`, when given, bounds the whole stream: the server is told,
/// and the answer ends with [`RpcError::DeadlineExceeded`] once it passes
/// (dropping it cancels the call). The `rpc.client` span lasts as long as
/// the answer.
pub async fn bidirectional<Codes, Outgoing, Answer, Call, Answered>(
    method: Method,
    start_timeout: Duration,
    deadline: Option<Instant>,
    outgoing: Outgoing,
    call: Call,
) -> Result<BoxStream<'static, Result<Answer, RpcError<Codes>>>, RpcError<Codes>>
where
    Codes: ErrorCodes,
    Outgoing: Stream + Send + 'static,
    Answer: Send + 'static,
    Call: FnOnce(Request<SyncStream<Outgoing>>) -> Answered,
    Answered: Future<Output = Result<Response<Streaming<Answer>>, Status>>,
{
    let span = client_span(method.service, method.method);
    // `Sync` (tonic's call future is `Send` only with a `Sync` stream);
    // only ever polled through `&mut`, so the wrapper costs nothing.
    let mut request = Request::new(SyncStream::new(outgoing));
    if let Some(deadline) = deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        request.set_timeout(remaining.min(MAX_GRPC_TIMEOUT));
    }
    let start_deadline = instant_after(start_timeout);
    let start_deadline = deadline.map_or(start_deadline, |deadline| deadline.min(start_deadline));
    let deadline_passed = move || deadline.is_some_and(|deadline| Instant::now() >= deadline);
    // Never started past the deadline (`timeout_at` would still take an
    // answer that is ready at once).
    if deadline_passed() {
        record_client_status(&span, tonic::Code::DeadlineExceeded);
        return Err(RpcError::DeadlineExceeded);
    }

    let started = tokio::time::timeout_at(start_deadline, call(request))
        .instrument(span.clone())
        .await;
    let answer = match started {
        Ok(Ok(response)) => response.into_inner(),
        Ok(Err(status)) => {
            let error = RpcError::from_status(&status, deadline_passed());
            record_client_status(&span, error.grpc_code());
            return Err(error);
        }
        Err(_) => {
            record_client_status(&span, tonic::Code::DeadlineExceeded);
            return Err(RpcError::DeadlineExceeded);
        }
    };

    let answer = answer.map(move |message| {
        message.map_err(|status| RpcError::from_status(&status, deadline_passed()))
    });
    let answer = bounded(answer, deadline, || RpcError::DeadlineExceeded);
    // The span ends with the answer, recording how it ended: the first
    // error, or OK at its end.
    let answer = futures::stream::unfold(
        (Box::pin(answer), Some(span)),
        |(mut answer, mut span)| async move {
            let message = answer.next().await;
            match &message {
                Some(Ok(_)) => {}
                Some(Err(error)) => {
                    if let Some(span) = span.take() {
                        record_client_status(&span, error.grpc_code());
                    }
                }
                None => {
                    if let Some(span) = span.take() {
                        record_client_status(&span, tonic::Code::Ok);
                    }
                }
            }
            Some((message?, (answer, span)))
        },
    );
    Ok(answer.boxed())
}
