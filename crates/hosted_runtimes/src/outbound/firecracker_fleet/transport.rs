//! How a [`super::FirecrackerFleet`] reaches its host agent: gRPC when the
//! agent advertises it, REST otherwise.
//!
//! The choice is the agent's answer to `GET /v1/host` (`grpcPort`), read
//! over REST on every registration and memory pass: an upgraded agent
//! moves its fleet to gRPC on the next pass, a rolled-back one moves it
//! back.
//!
//! gRPC must also answer. Before moving, the fleet asks the agent for its
//! host over gRPC: an advertised port the network does not let through (a
//! firewall not yet opened), or one no client can be built for, keeps the
//! fleet on REST with a warning, and is asked again a minute later. While on
//! gRPC, every discovery asks again: after three passes in a row without an
//! answer the fleet drops gRPC, logs it, and treats the port as unanswered.
//! That is a re-check of the choice, not a fallback: a failing gRPC call
//! still fails, it is never retried over REST. A choice that changes is
//! logged, and every discovery records the transport on its span.
//!
//! REST goes away, with this module's REST half and the discovery call,
//! once every host advertises gRPC.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use firecracker_host_api::HostInfo;
use firecracker_host_api::client::{HostClient, HostEndpoint};
use firecracker_host_rpc::client::HostRpcClient;
use firecracker_host_rpc::rest::RestHost;
use firecracker_host_rpc::{Either, HostControl};

use super::FirecrackerFleetError;

/// The host API over whichever transport the agent serves.
pub(crate) type HostApi = Either<RestHost, HostRpcClient>;

/// How a gRPC client is built for an advertised port.
#[derive(Clone)]
enum GrpcConnector {
    /// Pinned mTLS with the REST endpoint's credentials.
    MutualTls(HostEndpoint),
    /// Plain HTTP/2, for tests against a local listener.
    #[cfg(test)]
    Plain(url::Url),
}

impl std::fmt::Debug for GrpcConnector {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("GrpcConnector")
    }
}

/// The transport names spans and logs use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum TransportKind {
    Rest,
    Grpc,
}

/// How long the gRPC question before a move to gRPC may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an advertised port that did not answer is left before it is
/// asked again.
const PROBE_INTERVAL: Duration = Duration::from_secs(60);

/// Discoveries in a row in which the gRPC port in use must not answer
/// before the fleet drops it.
const RECHECK_FAILURES: u8 = 3;

/// What the fleet uses, and what it last found unreachable.
#[derive(Debug, Default)]
struct Selection {
    /// The advertised port and its client; `None` while on REST.
    grpc: Option<(u16, HostRpcClient)>,
    /// An advertised port that did not answer, and when.
    unanswered: Option<(u16, Instant)>,
    /// Discoveries in a row in which the gRPC port in use did not answer.
    failed_rechecks: u8,
}

/// The REST client, and the gRPC one while the agent advertises gRPC.
#[derive(Debug, Clone)]
pub(crate) struct HostTransport {
    rest: RestHost,
    grpc: GrpcConnector,
    request_timeout: Duration,
    selected: Arc<Mutex<Selection>>,
}

impl HostTransport {
    /// REST to `endpoint` until its agent advertises gRPC.
    pub(crate) fn new(endpoint: &HostEndpoint) -> Result<Self, FirecrackerFleetError> {
        Ok(Self {
            rest: RestHost(HostClient::new(endpoint).map_err(FirecrackerFleetError::RestClient)?),
            grpc: GrpcConnector::MutualTls(endpoint.clone()),
            request_timeout: endpoint.request_timeout,
            selected: Arc::default(),
        })
    }

    /// Plain HTTP and plain HTTP/2 to `url`'s host, for tests.
    #[cfg(test)]
    pub(crate) fn over_plain_http(url: &str) -> Result<Self, FirecrackerFleetError> {
        Ok(Self {
            rest: RestHost(
                HostClient::over_plain_http(url).map_err(FirecrackerFleetError::RestClient)?,
            ),
            grpc: GrpcConnector::Plain(url.parse().map_err(|error: url::ParseError| {
                FirecrackerFleetError::Endpoint(error.to_string())
            })?),
            request_timeout: Duration::from_secs(5),
            selected: Arc::default(),
        })
    }

    /// The API over the transport chosen at the last discovery.
    pub(crate) fn api(&self) -> HostApi {
        match &self.lock().grpc {
            Some((_, grpc)) => Either::Right(grpc.clone()),
            None => Either::Left(self.rest.clone()),
        }
    }

    /// The host as its agent describes itself over REST, choosing the
    /// transport of every later call from it; records the choice as the
    /// current span's `transport`.
    pub(crate) async fn discover(
        &self,
        host_name: &str,
    ) -> Result<HostInfo, FirecrackerFleetError> {
        let host = self.rest.host().await.map_err(|error| {
            FirecrackerFleetError::Client(firecracker_host_rpc::EitherError::Left(error))
        })?;
        let kind = self.select(host_name, host.grpc_port).await?;
        tracing::Span::current().record("transport", <&'static str>::from(kind));
        Ok(host)
    }

    async fn select(
        &self,
        host_name: &str,
        grpc_port: Option<u16>,
    ) -> Result<TransportKind, FirecrackerFleetError> {
        let (current, unanswered_recently) = {
            let selected = self.lock();
            let unanswered_recently = selected
                .unanswered
                .is_some_and(|(port, at)| Some(port) == grpc_port && at.elapsed() < PROBE_INTERVAL);
            (selected.grpc.clone(), unanswered_recently)
        };
        let Some(port) = grpc_port else {
            if current.is_some() {
                tracing::info!(
                    host = host_name,
                    transport = "rest",
                    "host agent no longer advertises gRPC; using REST"
                );
                self.lock().grpc = None;
            }
            return Ok(TransportKind::Rest);
        };

        // On gRPC already: check it still answers.
        if let Some((current_port, client)) = current
            && current_port == port
        {
            return Ok(self.recheck(host_name, port, &client).await);
        }
        if unanswered_recently {
            return Ok(TransportKind::Rest);
        }

        // Advertised and not in use: move once it answers.
        let answered = match self.grpc_client(port) {
            Ok(client) => match client.with_timeout(PROBE_TIMEOUT).host().await {
                Ok(_) => Ok(client),
                Err(error) => Err(error.to_string()),
            },
            Err(error) => Err(error.to_string()),
        };
        match answered {
            Ok(client) => {
                tracing::info!(
                    host = host_name,
                    transport = "grpc",
                    grpc_port = port,
                    "host agent advertises gRPC and answers it; using it"
                );
                let mut selected = self.lock();
                selected.grpc = Some((port, client));
                selected.unanswered = None;
                selected.failed_rechecks = 0;
                Ok(TransportKind::Grpc)
            }
            Err(error) => {
                tracing::warn!(
                    host = host_name,
                    transport = "rest",
                    grpc_port = port,
                    error = %error,
                    "host agent advertises gRPC but does not answer it; staying on REST"
                );
                let mut selected = self.lock();
                selected.grpc = None;
                selected.unanswered = Some((port, Instant::now()));
                Ok(TransportKind::Rest)
            }
        }
    }

    /// Ask the gRPC port in use for the host; drop it after
    /// [`RECHECK_FAILURES`] discoveries in a row without an answer.
    async fn recheck(&self, host_name: &str, port: u16, client: &HostRpcClient) -> TransportKind {
        let error = match client.with_timeout(PROBE_TIMEOUT).host().await {
            Ok(_) => {
                self.lock().failed_rechecks = 0;
                return TransportKind::Grpc;
            }
            Err(error) => error,
        };
        let mut selected = self.lock();
        selected.failed_rechecks = selected.failed_rechecks.saturating_add(1);
        if selected.failed_rechecks < RECHECK_FAILURES {
            tracing::warn!(
                host = host_name,
                transport = "grpc",
                grpc_port = port,
                failures = selected.failed_rechecks,
                error = %error,
                "host agent's gRPC port did not answer a re-check"
            );
            return TransportKind::Grpc;
        }
        tracing::warn!(
            host = host_name,
            transport = "rest",
            grpc_port = port,
            error = %error,
            "host agent's gRPC port stopped answering; dropping it until it answers again"
        );
        selected.grpc = None;
        selected.failed_rechecks = 0;
        selected.unanswered = Some((port, Instant::now()));
        TransportKind::Rest
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Selection> {
        self.selected.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn grpc_client(&self, port: u16) -> Result<HostRpcClient, FirecrackerFleetError> {
        match &self.grpc {
            GrpcConnector::MutualTls(endpoint) => {
                let url = with_port(&endpoint.url, port)?;
                let endpoint = macro_rpc::client::Endpoint {
                    url,
                    client_certificate_pem: endpoint.client_certificate_pem.clone(),
                    client_key_pem: endpoint.client_key_pem.clone(),
                    server_certificate_pem: endpoint.server_certificate_pem.clone(),
                    connect_timeout: endpoint.connect_timeout,
                };
                HostRpcClient::new(&endpoint, self.request_timeout)
                    .map_err(FirecrackerFleetError::GrpcClient)
            }
            #[cfg(test)]
            GrpcConnector::Plain(url) => {
                let url = with_port(url.as_str(), port)?;
                let channel = tonic::transport::Channel::from_shared(url)
                    .map_err(|error| FirecrackerFleetError::Endpoint(error.to_string()))?
                    .connect_lazy();
                Ok(HostRpcClient::over_channel(channel, self.request_timeout))
            }
        }
    }
}

/// `url` (the REST endpoint) with `port`: the agent serves gRPC at the
/// address the control plane reaches it at.
fn with_port(url: &str, port: u16) -> Result<String, FirecrackerFleetError> {
    let mut url: url::Url = url
        .parse()
        .map_err(|error: url::ParseError| FirecrackerFleetError::Endpoint(error.to_string()))?;
    url.set_port(Some(port))
        .map_err(|()| FirecrackerFleetError::Endpoint(format!("{url} takes no port")))?;
    Ok(url.as_str().trim_end_matches('/').to_owned())
}
