use std::time::Duration;

use pretty_assertions::assert_eq;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic_health::pb::HealthCheckRequest;
use tonic_health::pb::health_check_response::ServingStatus;
use tonic_health::pb::health_client::HealthClient;

use crate::client::{Credentials, Endpoint};
use crate::server::{ServerBuilder, ServerSettings};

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

/// A server leaf for the loopback address the tests dial.
fn server_leaf(ca: &Ca) -> Leaf {
    leaf(
        ca,
        CertificateParams::new(["127.0.0.1".to_owned()]).unwrap(),
    )
}

fn client_leaf(ca: &Ca) -> Leaf {
    leaf(ca, CertificateParams::new(Vec::<String>::new()).unwrap())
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

/// Whether a health check from `client`, trusting `ca_bundle`, gets an
/// answer from the server at `address`.
async fn answered(address: std::net::SocketAddr, ca_bundle: &str, client: &Leaf) -> bool {
    let endpoint = Endpoint {
        url: format!("https://{address}"),
        credentials: Credentials::CaSigned {
            ca_bundle_pem: ca_bundle.to_owned(),
            certificate_pem: client.certificate.clone(),
            key_pem: client.key.clone().into(),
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

#[test]
fn an_empty_bundle_or_a_missing_certificate_is_refused() {
    let ours = ca();
    let server = server_leaf(&ours);

    assert!(matches!(
        super::server_config("", &server.certificate, &server.key),
        Err(super::InvalidCaCredentials::NoCa)
    ));
    assert!(matches!(
        super::client_config(&ours.certificate, "", &server.key),
        Err(super::InvalidCaCredentials::NoCertificate)
    ));
}
