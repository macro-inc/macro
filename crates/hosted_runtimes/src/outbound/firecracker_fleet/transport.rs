//! How a [`super::FirecrackerFleet`] reaches its host agent: gRPC when the
//! agent advertises it, REST otherwise.
//!
//! The choice is the agent's answer to `GET /v1/host` (`grpcPort`), read
//! over REST on every registration and memory pass: an upgraded agent
//! moves its fleet to gRPC on the next pass, a rolled-back one moves it
//! back. A choice that changes is logged, and every discovery records the
//! transport on its span. It is never a fallback: a failing gRPC call
//! fails, it is not retried over REST.
//!
//! REST goes away, with this module's REST half and the discovery call,
//! once every host advertises gRPC.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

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

/// The REST client, and the gRPC one while the agent advertises gRPC.
#[derive(Debug, Clone)]
pub(crate) struct HostTransport {
    rest: RestHost,
    grpc: GrpcConnector,
    request_timeout: Duration,
    /// The advertised port and its client; `None` while on REST.
    selected: Arc<Mutex<Option<(u16, HostRpcClient)>>>,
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
        let selected = self.selected.lock().unwrap_or_else(PoisonError::into_inner);
        match &*selected {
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
        let kind = self.select(host_name, host.grpc_port)?;
        tracing::Span::current().record("transport", <&'static str>::from(kind));
        Ok(host)
    }

    fn select(
        &self,
        host_name: &str,
        grpc_port: Option<u16>,
    ) -> Result<TransportKind, FirecrackerFleetError> {
        let mut selected = self.selected.lock().unwrap_or_else(PoisonError::into_inner);
        let current = selected.as_ref().map(|(port, _)| *port);
        if current == grpc_port {
            return Ok(match grpc_port {
                Some(_) => TransportKind::Grpc,
                None => TransportKind::Rest,
            });
        }
        let Some(port) = grpc_port else {
            tracing::info!(
                host = host_name,
                transport = "rest",
                "host agent no longer advertises gRPC; using REST"
            );
            *selected = None;
            return Ok(TransportKind::Rest);
        };
        let client = self.grpc_client(port)?;
        tracing::info!(
            host = host_name,
            transport = "grpc",
            grpc_port = port,
            "host agent advertises gRPC; using it"
        );
        *selected = Some((port, client));
        Ok(TransportKind::Grpc)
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
