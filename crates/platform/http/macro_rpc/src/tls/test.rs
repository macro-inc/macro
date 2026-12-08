use std::time::Duration;

use pretty_assertions::assert_eq;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, SanType};
use rustls::pki_types::pem::PemObject;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic_health::pb::HealthCheckRequest;
use tonic_health::pb::health_check_response::ServingStatus;
use tonic_health::pb::health_client::HealthClient;

use crate::client::{Credentials, Endpoint};
use crate::server::{PeerIdentity, ServerBuilder, ServerSettings};

/// A service that answers every call `OK` with a `caller` header: the
/// [`PeerIdentity`] the server gave the request, or empty.
#[derive(Debug, Clone)]
struct Caller;

impl tonic::server::NamedService for Caller {
    const NAME: &'static str = "test.Caller";
}

impl tower::Service<http::Request<tonic::body::Body>> for Caller {
    type Response = http::Response<tonic::body::Body>;
    type Error = std::convert::Infallible;
    type Future = std::future::Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(
        &mut self,
        _context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: http::Request<tonic::body::Body>) -> Self::Future {
        let caller = request
            .extensions()
            .get::<PeerIdentity>()
            .map(|peer| peer.as_str().to_owned())
            .unwrap_or_default();
        std::future::ready(Ok(http::Response::builder()
            .header("content-type", "application/grpc")
            .header("grpc-status", "0")
            .header("caller", caller)
            .body(tonic::body::Body::empty())
            .unwrap()))
    }
}

/// A certificate authority: what signs leaves, and its PEM certificate.
struct Ca {
    issuer: Issuer<'static, KeyPair>,
    certificate: String,
}

fn ca() -> Ca {
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let key = KeyPair::generate().unwrap();
    let certificate = params.self_signed(&key).unwrap().pem();
    Ca {
        issuer: Issuer::new(params, key),
        certificate,
    }
}

/// A leaf `ca` issued, and its key.
struct Leaf {
    certificate: String,
    key: String,
}

fn leaf(ca: &Ca, params: CertificateParams) -> Leaf {
    let key = KeyPair::generate().unwrap();
    Leaf {
        certificate: params.signed_by(&key, &ca.issuer).unwrap().pem(),
        key: key.serialize_pem(),
    }
}

const SERVER: &str = "spiffe://macro.com/test/server";
const CLIENT: &str = "spiffe://macro.com/test/client";

/// A leaf naming `identity` as its URI SAN, and no host.
fn named(ca: &Ca, identity: &str) -> Leaf {
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params
        .subject_alt_names
        .push(SanType::URI(identity.try_into().unwrap()));
    leaf(ca, params)
}

fn server_leaf(ca: &Ca) -> Leaf {
    named(ca, SERVER)
}

fn client_leaf(ca: &Ca) -> Leaf {
    named(ca, CLIENT)
}

/// A server on a loopback port presenting `server`, trusting `ca_bundle`.
async fn serve(
    ca_bundle: &str,
    server: &Leaf,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> std::net::SocketAddr {
    let tls = super::server_config(ca_bundle, &server.certificate, &server.key).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let rpc = ServerBuilder::new(ServerSettings::default())
        .add_service(Caller)
        .build()
        .await
        .unwrap();
    tasks.spawn(rpc.serve_tls(
        listener,
        std::sync::Arc::new(tls),
        tasks.clone(),
        shutdown.clone(),
    ));
    address
}

/// Whether a health check from `client`, trusting `ca_bundle` and
/// expecting the server to be `server_identity`, gets an answer from the
/// server at `address`.
async fn answered_as(
    address: std::net::SocketAddr,
    ca_bundle: &str,
    client: &Leaf,
    server_identity: &str,
) -> bool {
    let endpoint = Endpoint {
        url: format!("https://{address}"),
        credentials: Credentials::CaSigned {
            ca_bundle_pem: ca_bundle.to_owned(),
            certificate_pem: client.certificate.clone(),
            key_pem: client.key.clone().into(),
            server_identity: server_identity.to_owned(),
        },
        connect_timeout: Duration::from_secs(5),
    };
    let channel = crate::client::channel(&endpoint).unwrap();
    let answer = HealthClient::new(channel)
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await;
    match answer {
        Ok(answer) => {
            assert_eq!(answer.into_inner().status(), ServingStatus::Serving);
            true
        }
        Err(_) => false,
    }
}

async fn answered(address: std::net::SocketAddr, ca_bundle: &str, client: &Leaf) -> bool {
    answered_as(address, ca_bundle, client, SERVER).await
}

/// Who the server at `address` says `client` is.
async fn caller(address: std::net::SocketAddr, ca_bundle: &str, client: &Leaf) -> String {
    use tower::ServiceExt;

    let channel = crate::client::channel(&Endpoint {
        url: format!("https://{address}"),
        credentials: Credentials::CaSigned {
            ca_bundle_pem: ca_bundle.to_owned(),
            certificate_pem: client.certificate.clone(),
            key_pem: client.key.clone().into(),
            server_identity: SERVER.to_owned(),
        },
        connect_timeout: Duration::from_secs(5),
    })
    .unwrap();
    let request = http::Request::builder()
        .method(http::Method::POST)
        .uri("/test.Caller/Who")
        .header("content-type", "application/grpc")
        .header("te", "trailers")
        .body(tonic::body::Body::empty())
        .unwrap();
    let response = channel.oneshot(request).await.unwrap();
    response.headers()["caller"].to_str().unwrap().to_owned()
}

#[tokio::test]
async fn leaves_of_one_ca_connect_and_a_leaf_of_another_does_not() {
    let (ours, theirs) = (ca(), ca());
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let address = serve(&ours.certificate, &server_leaf(&ours), &tasks, &shutdown).await;

    assert!(answered(address, &ours.certificate, &client_leaf(&ours)).await);
    // TLS 1.3 lets the client finish its handshake before the server
    // refuses the certificate: the call fails as the connection drops.
    assert!(!answered(address, &ours.certificate, &client_leaf(&theirs)).await);
}

#[tokio::test]
async fn a_client_refuses_a_server_whose_leaf_another_ca_issued() {
    let (ours, theirs) = (ca(), ca());
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let both = format!("{}{}", ours.certificate, theirs.certificate);
    let address = serve(&both, &server_leaf(&theirs), &tasks, &shutdown).await;

    assert!(!answered(address, &ours.certificate, &client_leaf(&ours)).await);
}

#[tokio::test]
async fn a_bundle_of_two_cas_trusts_leaves_of_either_while_the_ca_rotates() {
    let (old, new) = (ca(), ca());
    let both = format!("{}{}", old.certificate, new.certificate);
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let address = serve(&both, &server_leaf(&new), &tasks, &shutdown).await;

    assert!(answered(address, &both, &client_leaf(&old)).await);
    assert!(answered(address, &both, &client_leaf(&new)).await);
}

#[tokio::test]
async fn a_client_refuses_a_server_that_names_another_service() {
    let ours = ca();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let address = serve(&ours.certificate, &server_leaf(&ours), &tasks, &shutdown).await;

    assert!(
        !answered_as(
            address,
            &ours.certificate,
            &client_leaf(&ours),
            "spiffe://macro.com/test/elsewhere"
        )
        .await
    );
    // The leaf names no host: the URL's (127.0.0.1) is never checked.
    assert!(answered(address, &ours.certificate, &client_leaf(&ours)).await);
}

#[tokio::test]
async fn the_server_hands_each_request_the_callers_identity() {
    let ours = ca();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let address = serve(&ours.certificate, &server_leaf(&ours), &tasks, &shutdown).await;
    let mut unnamed = CertificateParams::new(Vec::<String>::new()).unwrap();
    unnamed
        .subject_alt_names
        .push(SanType::URI(CLIENT.try_into().unwrap()));
    unnamed.subject_alt_names.push(SanType::URI(
        "spiffe://macro.com/test/other".try_into().unwrap(),
    ));

    assert_eq!(
        caller(address, &ours.certificate, &client_leaf(&ours)).await,
        CLIENT
    );
    // Two identities in one leaf name nobody.
    assert_eq!(
        caller(address, &ours.certificate, &leaf(&ours, unnamed)).await,
        ""
    );
}

#[test]
fn a_certificates_expiry_is_read_and_reported() {
    let ours = ca();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.not_after = rcgen::date_time_ymd(2031, 6, 1);
    let leaf = leaf(&ours, params);

    let expiry = super::report_certificate_expiry(&leaf.certificate).unwrap();

    assert_eq!(
        expiry.not_after(),
        "2031-06-01T00:00:00Z"
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap()
    );
    assert!(super::report_certificate_expiry("not a certificate").is_err());
}

/// The expiry gauge's points at one collection of `provider`.
fn expiry_points(
    provider: &opentelemetry_sdk::metrics::SdkMeterProvider,
    exporter: &opentelemetry_sdk::metrics::InMemoryMetricExporter,
) -> usize {
    use opentelemetry_sdk::metrics::data::{AggregatedMetrics, MetricData};
    exporter.reset();
    provider.force_flush().unwrap();
    exporter
        .get_finished_metrics()
        .unwrap()
        .iter()
        .flat_map(|resource| resource.scope_metrics())
        .flat_map(|scope| scope.metrics())
        .filter(|metric| metric.name() == super::CERTIFICATE_EXPIRY_METRIC)
        .map(|metric| match metric.data() {
            AggregatedMetrics::F64(MetricData::Gauge(gauge)) => gauge.data_points().count(),
            _ => 0,
        })
        .sum()
}

#[test]
fn the_expiry_gauge_reports_while_its_value_lives_and_stops_once_dropped() {
    let exporter = opentelemetry_sdk::metrics::InMemoryMetricExporter::default();
    let provider = opentelemetry_sdk::metrics::SdkMeterProvider::builder()
        .with_reader(opentelemetry_sdk::metrics::PeriodicReader::builder(exporter.clone()).build())
        .build();
    let meter = opentelemetry::metrics::MeterProvider::meter(&provider, "macro_rpc");
    let leaf = client_leaf(&ca());

    let expiry = super::report_certificate_expiry_to(&meter, &leaf.certificate).unwrap();
    let while_kept = expiry_points(&provider, &exporter);
    drop(expiry);
    let once_dropped = expiry_points(&provider, &exporter);

    assert_eq!((while_kept, once_dropped), (1, 0));
}

#[test]
fn uri_names_are_read_from_a_leaf() {
    let ours = ca();
    let der = rustls::pki_types::CertificateDer::from_pem_slice(
        client_leaf(&ours).certificate.as_bytes(),
    )
    .unwrap();

    assert_eq!(super::uri_names(der.as_ref()), vec![CLIENT.to_owned()]);
}

#[test]
fn an_empty_bundle_or_a_missing_certificate_is_refused() {
    let ours = ca();
    let server = server_leaf(&ours);

    assert!(matches!(
        super::server_config("", &server.certificate, &server.key),
        Err(super::InvalidCaCredentials::NoCa)
    ));
    assert!(matches!(
        super::client_config(&ours.certificate, "", &server.key, SERVER),
        Err(super::InvalidCaCredentials::NoCertificate)
    ));
}

#[test]
fn internal_rpc_config_uses_doppler_names_and_redacts_credentials() {
    let credentials: super::InternalRpcCredentials = serde_json::from_value(serde_json::json!({
        "INTERNAL_RPC_CERTIFICATE": "test certificate",
        "INTERNAL_RPC_PRIVATE_KEY": "test private key",
        "INTERNAL_RPC_CA_BUNDLE": "test CA bundle",
    }))
    .unwrap();

    assert_eq!(credentials.certificate_pem, "test certificate");
    assert_eq!(credentials.private_key_pem.as_str(), "test private key");
    assert_eq!(credentials.ca_bundle_pem, "test CA bundle");
    assert_eq!(format!("{credentials:?}"), "InternalRpcCredentials { .. }");
}

#[cfg(feature = "test-support")]
#[tokio::test]
async fn scenario_services_can_authenticate_each_other() {
    let authority = crate::test_support::InternalRpcAuthority::generate().unwrap();
    let server = authority.issue(SERVER).unwrap();
    let client = authority.issue(CLIENT).unwrap();
    assert_mutual_tls(&server, &client).await;
}

#[tokio::test]
#[ignore = "pipe the fake KMS provider credentials from infra/stacks/internal-pki/interop-fixture.ts"]
async fn kms_provider_leaf_round_trip() {
    let mut fixture: serde_json::Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let server = serde_json::from_value(fixture["server"].take()).unwrap();
    let client = serde_json::from_value(fixture["client"].take()).unwrap();
    assert_mutual_tls(&server, &client).await;
}

async fn assert_mutual_tls(
    server: &super::InternalRpcCredentials,
    client: &super::InternalRpcCredentials,
) {
    use std::sync::Arc;

    let server_config = super::server_config(
        &server.ca_bundle_pem,
        &server.certificate_pem,
        &server.private_key_pem,
    )
    .unwrap();
    let client_config = super::client_config(
        &client.ca_bundle_pem,
        &client.certificate_pem,
        &client.private_key_pem,
        SERVER,
    )
    .unwrap();

    let (server_io, client_io) = tokio::io::duplex(16_384);
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(server_config));
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client_config));
    let (accepted, connected) = tokio::join!(
        acceptor.accept(server_io),
        connector.connect("localhost".try_into().unwrap(), client_io),
    );

    let accepted = accepted.unwrap();
    assert!(connected.is_ok());
    let chain = accepted.get_ref().1.peer_certificates().unwrap();
    assert_eq!(super::uri_names(chain[0].as_ref()), [CLIENT]);
}
