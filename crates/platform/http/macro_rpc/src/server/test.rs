use std::convert::Infallible;
use std::time::Duration;

use futures::StreamExt;
use hyper_util::rt::TokioIo;
use pretty_assertions::assert_eq;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::Endpoint;
use tonic_health::pb::HealthCheckRequest;
use tonic_health::pb::health_check_response::ServingStatus;
use tonic_health::pb::health_client::HealthClient;
use tonic_reflection::pb::v1::ServerReflectionRequest;
use tonic_reflection::pb::v1::server_reflection_client::ServerReflectionClient;
use tonic_reflection::pb::v1::server_reflection_request::MessageRequest;
use tower::ServiceExt;

use super::{AcceptBackoff, RpcServer, ServerBuilder, ServerSettings};
use crate::deadline::ServerDeadlineLayer;

/// A channel to `server` over an in-memory connection.
async fn connect(
    server: &RpcServer,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> tonic::transport::Channel {
    connect_with_endpoint(
        server,
        tasks,
        shutdown,
        Endpoint::from_static("http://in-process"),
    )
    .await
}

async fn connect_with_endpoint(
    server: &RpcServer,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
    endpoint: Endpoint,
) -> tonic::transport::Channel {
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    tasks.spawn({
        let server = server.clone();
        let tasks = tasks.clone();
        let shutdown = shutdown.clone();
        async move { server.serve_connection(server_io, tasks, shutdown).await }
    });
    let mut client_io = Some(client_io);
    endpoint
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap()
}

#[tokio::test]
async fn health_answers_for_the_server_as_a_whole() {
    let server = ServerBuilder::new(ServerSettings::default())
        .build()
        .await
        .unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let mut health = HealthClient::new(connect(&server, &tasks, &shutdown).await);

    let answer = health
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap()
        .into_inner();

    assert_eq!(answer.status(), ServingStatus::Serving);
}

#[tokio::test]
async fn a_connection_ends_once_shutdown_is_asked_and_nothing_is_in_flight() {
    let server = ServerBuilder::new(ServerSettings::default())
        .build()
        .await
        .unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let _channel = connect(&server, &tasks, &shutdown).await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    assert!(tasks.is_empty());
}

#[tokio::test]
async fn shutdown_ends_a_health_watch_instead_of_waiting_on_it() {
    let server = ServerBuilder::new(ServerSettings::default())
        .build()
        .await
        .unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let mut health = HealthClient::new(connect(&server, &tasks, &shutdown).await);
    let mut statuses = health
        .watch(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        statuses.message().await.unwrap().unwrap().status(),
        ServingStatus::Serving
    );

    shutdown.cancel();
    tasks.close();
    tokio::time::timeout(Duration::from_secs(10), tasks.wait())
        .await
        .unwrap();

    let ended = statuses.message().await.unwrap_err();
    assert_eq!(ended.code(), tonic::Code::Unavailable);
}

#[tokio::test]
async fn shutdown_ends_a_reflection_stream_instead_of_waiting_on_it() {
    let server = ServerBuilder::new(ServerSettings::default())
        .build()
        .await
        .unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let mut reflection = ServerReflectionClient::new(connect(&server, &tasks, &shutdown).await);
    let (requests, outgoing) = tokio::sync::mpsc::unbounded_channel();
    requests
        .send(ServerReflectionRequest {
            host: String::new(),
            message_request: Some(MessageRequest::ListServices(String::new())),
        })
        .unwrap();
    let outgoing = futures::stream::poll_fn({
        let mut outgoing = outgoing;
        move |context| outgoing.poll_recv(context)
    });
    let mut answers = reflection
        .server_reflection_info(outgoing)
        .await
        .unwrap()
        .into_inner();
    assert!(answers.message().await.unwrap().is_some());

    shutdown.cancel();
    tasks.close();
    tokio::time::timeout(Duration::from_secs(10), tasks.wait())
        .await
        .unwrap();

    let ended = answers.message().await.unwrap_err();
    assert_eq!(ended.code(), tonic::Code::Unavailable);
    drop(requests);
}

#[tokio::test(start_paused = true)]
async fn shutdown_drops_a_backpressured_reflection_connection_after_its_grace() {
    let grace = Duration::from_secs(5);
    let server = ServerBuilder::new(ServerSettings {
        max_connection_age_grace: grace,
        ..ServerSettings::default()
    })
    .build()
    .await
    .unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    // The client accepts headers but grants no capacity for response data.
    let endpoint = Endpoint::from_static("http://in-process").initial_stream_window_size(0);
    let channel = connect_with_endpoint(&server, &tasks, &shutdown, endpoint).await;
    let mut reflection = ServerReflectionClient::new(channel);
    let outgoing = futures::stream::iter((0..2).map(|_| ServerReflectionRequest {
        host: String::new(),
        message_request: Some(MessageRequest::ListServices(String::new())),
    }))
    .chain(futures::stream::pending());
    let answers = reflection.server_reflection_info(outgoing).await.unwrap();

    let started = tokio::time::Instant::now();
    shutdown.cancel();
    tasks.close();

    tokio::time::timeout(Duration::from_secs(10), tasks.wait())
        .await
        .expect("the server must finish while the reflection client stays backpressured");
    assert!(started.elapsed() >= grace);
    drop(answers);
}

#[tokio::test(start_paused = true)]
async fn a_health_watch_ends_at_its_callers_deadline() {
    let server = ServerBuilder::new(ServerSettings::default())
        .build()
        .await
        .unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let mut health = HealthClient::new(connect(&server, &tasks, &shutdown).await);
    let mut watch = tonic::Request::new(HealthCheckRequest {
        service: String::new(),
    });
    watch.set_timeout(Duration::from_secs(5));
    let mut statuses = health.watch(watch).await.unwrap().into_inner();
    assert_eq!(
        statuses.message().await.unwrap().unwrap().status(),
        ServingStatus::Serving
    );

    let ended = statuses.message().await.unwrap_err();

    assert_eq!(ended.code(), tonic::Code::DeadlineExceeded);
}

#[test]
fn a_persistent_accept_error_backs_off_and_one_connections_does_not() {
    let out_of_files = std::io::Error::from_raw_os_error(24);
    let aborted = std::io::Error::from(std::io::ErrorKind::ConnectionAborted);
    let mut backoff = AcceptBackoff::default();

    let pauses: Vec<_> = (0..10).map(|_| backoff.after(&out_of_files)).collect();
    let after_aborted = backoff.after(&aborted);
    backoff.reset();
    let after_reset = backoff.after(&out_of_files);

    assert_eq!(
        pauses,
        [5, 10, 20, 40, 80, 160, 320, 640, 1000, 1000]
            .map(|millis| Some(Duration::from_millis(millis)))
    );
    assert_eq!(after_aborted, None);
    assert_eq!(after_reset, Some(Duration::from_millis(5)));
}

/// Whether a connection to a server with `settings` has ended once a
/// minute has passed with nothing in flight.
async fn ended_within_a_minute(settings: ServerSettings) -> bool {
    let server = ServerBuilder::new(settings).build().await.unwrap();
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let served = tokio::spawn(async move {
        server
            .serve_connection(server_io, TaskTracker::new(), CancellationToken::new())
            .await;
    });
    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    HealthClient::new(channel.clone())
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap();

    tokio::time::timeout(Duration::from_secs(60), served)
        .await
        .is_ok()
}

#[tokio::test(start_paused = true)]
async fn a_connection_past_its_maximum_age_is_closed_and_none_is_by_default() {
    let aging = ServerSettings {
        max_connection_age: Some(Duration::from_secs(30)),
        max_connection_age_grace: Duration::from_secs(5),
        ..ServerSettings::default()
    };

    assert!(ended_within_a_minute(aging).await);
    assert!(!ended_within_a_minute(ServerSettings::default()).await);
}

#[tokio::test(start_paused = true)]
async fn a_call_past_the_server_cap_is_answered_deadline_exceeded() {
    let never = tower::service_fn(|_request: http::Request<()>| async {
        std::future::pending::<()>().await;
        Ok::<http::Response<tonic::body::Body>, Infallible>(http::Response::default())
    });
    let service = tower::Layer::layer(&ServerDeadlineLayer::new(Duration::from_secs(1)), never);
    let request = http::Request::builder()
        .header("grpc-timeout", "1H")
        .body(())
        .unwrap();

    let answer = service.oneshot(request).await.unwrap();

    assert_eq!(answer.headers().get("grpc-status").unwrap(), "4");
}

#[tokio::test(start_paused = true)]
async fn a_call_past_the_callers_deadline_is_answered_deadline_exceeded() {
    let started = tokio::time::Instant::now();
    let never = tower::service_fn(|_request: http::Request<()>| async {
        std::future::pending::<()>().await;
        Ok::<http::Response<tonic::body::Body>, Infallible>(http::Response::default())
    });
    let service = tower::Layer::layer(&ServerDeadlineLayer::new(Duration::from_secs(600)), never);
    let request = http::Request::builder()
        .header("grpc-timeout", "250m")
        .body(())
        .unwrap();

    let answer = service.oneshot(request).await.unwrap();

    assert_eq!(answer.headers().get("grpc-status").unwrap(), "4");
    assert_eq!(started.elapsed(), Duration::from_millis(250));
}

/// A self-signed certificate and its key, as PEM.
struct Identity {
    certificate: String,
    key: String,
}

fn identity() -> Identity {
    let generated = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).unwrap();
    Identity {
        certificate: generated.cert.pem(),
        key: generated.signing_key.serialize_pem(),
    }
}

/// A server on a loopback port presenting `server`, accepting only
/// `client`.
async fn serve_tls(
    server: &Identity,
    client: &Identity,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> std::net::SocketAddr {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let tls = pinned_tls::server_config(
        &server.certificate,
        &server.key,
        std::slice::from_ref(&client.certificate),
    )
    .unwrap();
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

fn endpoint(
    address: std::net::SocketAddr,
    server: &Identity,
    client: &Identity,
) -> crate::client::Endpoint {
    crate::client::Endpoint {
        url: format!("https://{address}"),
        credentials: crate::client::Credentials::Pinned {
            certificate_pem: client.certificate.clone(),
            key_pem: client.key.clone().into(),
            server_certificate_pem: server.certificate.clone(),
        },
        connect_timeout: Duration::from_secs(5),
    }
}

#[tokio::test]
async fn a_pinned_client_reaches_the_server_over_mtls_and_a_stranger_does_not() {
    let (server, client, stranger) = (identity(), identity(), identity());
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let address = serve_tls(&server, &client, &tasks, &shutdown).await;
    let pinned = crate::client::channel(&endpoint(address, &server, &client)).unwrap();
    let unknown = crate::client::channel(&endpoint(address, &server, &stranger)).unwrap();
    let request = || HealthCheckRequest {
        service: String::new(),
    };

    let answer = HealthClient::new(pinned).check(request()).await.unwrap();
    let refused = HealthClient::new(unknown).check(request()).await;

    assert_eq!(answer.into_inner().status(), ServingStatus::Serving);
    // TLS 1.3 lets the client finish its handshake before the server
    // refuses the certificate: the call fails as the connection drops.
    assert!(refused.is_err(), "{refused:?}");
}

#[tokio::test]
async fn shutdown_ends_the_accept_loop_and_every_connection() {
    let (server, client) = (identity(), identity());
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let address = serve_tls(&server, &client, &tasks, &shutdown).await;
    let channel = crate::client::channel(&endpoint(address, &server, &client)).unwrap();
    HealthClient::new(channel)
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap();

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    assert!(tasks.is_empty());
}
