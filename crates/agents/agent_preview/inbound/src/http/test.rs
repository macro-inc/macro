use super::*;
use agent_preview_core::testing::*;
use axum::http::Request;
use entity_access::domain::models::AccessLevel;
use futures_util::StreamExt;
use http_body_util::BodyExt;
use tower::ServiceExt;

/// A tunnel to a local listener.
struct TcpTunnel(std::net::SocketAddr);
#[async_trait::async_trait]
impl agent_preview_core::ports::Tunnel for TcpTunnel {
    async fn open(
        &self,
    ) -> Result<agent_preview_core::ports::Stream, agent_preview_core::PreviewError> {
        Ok(Box::new(
            tokio::net::TcpStream::connect(self.0)
                .await
                .map_err(|_| agent_preview_core::PreviewError::Unavailable)?,
        ))
    }
    async fn close(&self) {}
}

#[test]
fn proxy_preserves_app_cookies_but_never_forwards_gateway_credentials() {
    let mut headers = HeaderMap::new();
    headers.append(
        header::COOKIE,
        "app=one; __Host-macro-preview=secret".parse().unwrap(),
    );
    headers.append(header::COOKIE, "another=two".parse().unwrap());
    headers.insert("x-forwarded-host", "attacker.test".parse().unwrap());
    headers.insert("x-macro-internal-key", "secret".parse().unwrap());
    headers.insert(header::ORIGIN, "https://public.test".parse().unwrap());
    clean_request(
        &mut headers,
        "public.test",
        "https://public.test",
        "localhost:3000",
        true,
    )
    .unwrap();
    assert_eq!(headers[header::COOKIE], "app=one; another=two");
    assert_eq!(headers[header::HOST], "localhost:3000");
    assert_eq!(headers["x-forwarded-host"], "public.test");
    assert_eq!(headers[header::ORIGIN], "http://localhost:3000");
    assert!(!headers.contains_key("x-macro-internal-key"));
}
#[test]
fn response_cannot_replace_gateway_cookie_or_poison_sibling_hosts() {
    let mut headers = HeaderMap::new();
    headers.append(
        header::SET_COOKIE,
        "__Host-macro-preview=attacker; Path=/".parse().unwrap(),
    );
    headers.append(
        header::SET_COOKIE,
        "app=one; Domain=preview.test; Path=/; HttpOnly"
            .parse()
            .unwrap(),
    );
    headers.insert(
        header::LOCATION,
        "http://localhost:3000/login?next=%2F".parse().unwrap(),
    );
    clean_response(&mut headers, "https://public.test", "localhost:3000", false);
    assert_eq!(headers.get_all(header::SET_COOKIE).iter().count(), 1);
    assert_eq!(headers[header::SET_COOKIE], "app=one; Path=/; HttpOnly");
    assert_eq!(
        headers[header::LOCATION],
        "https://public.test/login?next=%2F"
    );
}
#[tokio::test]
async fn gateway_requires_ticket_and_preserves_request_target_and_streamed_response() {
    let (service, _, _) = fixture(2222);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().fallback(|request: axum::extract::Request| async move {
                format!(
                    "{}|{}|{}",
                    request.uri(),
                    request.headers()[header::HOST].to_str().unwrap(),
                    request
                        .headers()
                        .get(header::COOKIE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                )
            }),
        )
        .await
        .unwrap();
    });
    let share = service.share(identity(), address.port()).await.unwrap();
    let lease = service.authenticate_ssh(&share.token).await.unwrap();
    service
        .register(&lease, "127.0.0.1", 1, Arc::new(TcpTunnel(address)))
        .unwrap();
    probe(&lease).await.unwrap();
    service.ready(&lease).await;
    let launch = service.launch(receipt(AccessLevel::View)).await.unwrap();
    let host = format!("{}.preview.test", share.preview.id);
    let gateway = router(service.clone());
    let denied = gateway
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::HOST, &host)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let response = gateway
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(AUTH_PATH)
                .header(header::HOST, &host)
                .header(header::ORIGIN, "https://macro.test")
                .body(Body::from(format!("ticket={}", launch.ticket)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], "/");
    let cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    // Redirecting the cross-origin ticket POST preserves cross-site fetch metadata.
    let response = gateway
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::HOST, &host)
                .header(header::COOKIE, &cookie)
                .header("sec-fetch-mode", "navigate")
                .header("sec-fetch-dest", "document")
                .header("sec-fetch-site", "cross-site")
                .header(header::ORIGIN, "null")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
    // A sibling preview is same-site, but must not fetch this viewer's private content.
    let denied = gateway
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::HOST, &host)
                .header(header::COOKIE, &cookie)
                .header("sec-fetch-site", "same-site")
                .header(header::ORIGIN, "https://sibling.preview.test")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let response = gateway
        .oneshot(
            Request::builder()
                .uri("/nested?q=a%2Fb&x=2")
                .header(header::HOST, &host)
                .header(header::COOKIE, format!("{cookie}; app=test"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        body,
        format!("/nested?q=a%2Fb&x=2|localhost:{}|app=test", address.port())
    );
    upstream.abort();
}

#[tokio::test(start_paused = true)]
async fn non_upgraded_stream_holds_permit_and_rechecks_viewer_permission() {
    let (service, authority, _) = fixture(2222);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let upstream = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().fallback(|| async {
                Body::from_stream(
                    futures_util::stream::once(async {
                        Ok::<_, std::io::Error>(bytes::Bytes::from_static(b"first"))
                    })
                    .chain(futures_util::stream::pending()),
                )
            }),
        )
        .await
        .unwrap();
    });
    let share = service.share(identity(), address.port()).await.unwrap();
    let lease = service.authenticate_ssh(&share.token).await.unwrap();
    service
        .register(&lease, "127.0.0.1", 1, Arc::new(TcpTunnel(address)))
        .unwrap();
    service.ready(&lease).await;
    let ticket = service.launch(receipt(AccessLevel::View)).await.unwrap();
    let cookie = service
        .redeem(&share.preview.id, &ticket.ticket)
        .await
        .unwrap();
    let host = format!("{}.preview.test", share.preview.id);
    // A server may decline an Upgrade with a streaming 200 response.
    let response = router(service)
        .oneshot(
            Request::builder()
                .uri("/events")
                .header(header::HOST, &host)
                .header(header::COOKIE, format!("{COOKIE}={cookie}"))
                .header(header::ORIGIN, format!("https://{host}"))
                .header(header::CONNECTION, "upgrade")
                .header(header::UPGRADE, "websocket")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    // The point is that the slot is held across the body, not the pool's size.
    let idle = lease.requests.available_permits() + 1;
    body.frame().await.unwrap().unwrap();
    assert_eq!(lease.requests.available_permits(), idle - 1);
    authority
        .0
        .store(false, std::sync::atomic::Ordering::SeqCst);
    tokio::time::advance(Duration::from_secs(31)).await;
    tokio::task::yield_now().await;
    assert!(body.frame().await.is_none_or(|frame| frame.is_err()));
    assert_eq!(lease.requests.available_permits(), idle);
    upstream.abort();
}

#[tokio::test]
async fn forwarding_admission_precedes_dial_and_holds_slots_through_body() {
    use crate::http;
    use agent_preview_core::ports::{PeerConnector, Stream};
    use agent_preview_core::{PreviewError, PreviewService};
    use axum::{Router, body::Body, routing::get};
    use http_body_util::BodyExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use tower::ServiceExt;
    struct CountedPeer(Arc<AtomicUsize>);
    #[async_trait::async_trait]
    impl PeerConnector for CountedPeer {
        async fn connect(&self, address: std::net::SocketAddr) -> Result<Stream, PreviewError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(
                tokio::net::TcpStream::connect(address).await.unwrap(),
            ))
        }
    }
    let (owner, authority, _) = fixture(2222);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    owner.heartbeat(address).await.unwrap();
    // The fixture's initial heartbeat pins its address; emulate a replica
    // starting with its real listener rather than changing the registered address.
    authority
        .1
        .0
        .lock()
        .unwrap()
        .replicas
        .get_mut(&owner.replica_for_test())
        .unwrap()
        .0 = address;
    let calls = Arc::new(AtomicUsize::new(0));
    let follower = PreviewService::new(
        owner.settings().clone(),
        authority.clone(),
        Arc::new(TestEvents),
        authority.1.clone(),
        uuid::Uuid::now_v7(),
        Arc::new(CountedPeer(calls.clone())),
    )
    .unwrap();
    let release = Arc::new(tokio::sync::Notify::new());
    let body_release = release.clone();
    let upstream = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = upstream.local_addr().unwrap();
    let upstream_task = tokio::spawn(
        axum::serve(
            upstream,
            Router::new()
                .route(
                    "/",
                    get(move || {
                        let release = body_release.clone();
                        async move {
                            Body::from_stream(futures_util::stream::once(async move {
                                release.notified().await;
                                Ok::<_, std::io::Error>(bytes::Bytes::from_static(b"streamed"))
                            }))
                        }
                    }),
                )
                .route(
                    "/socket",
                    get(|ws: axum::extract::ws::WebSocketUpgrade| async {
                        ws.on_upgrade(|mut socket| async move {
                            while let Some(Ok(message)) = socket.recv().await {
                                if socket.send(message).await.is_err() {
                                    break;
                                }
                            }
                        })
                    }),
                ),
        )
        .into_future(),
    );
    let share = follower.share(identity(), 3000).await.unwrap();
    let lease = owner.authenticate_ssh(&share.token).await.unwrap();
    owner
        .register(&lease, "127.0.0.1", 1, Arc::new(TcpTunnel(upstream_addr)))
        .unwrap();
    owner.ready(&lease).await;
    let launch = follower.launch(receipt(AccessLevel::View)).await.unwrap();
    let cookie = owner
        .redeem(&share.preview.id, &launch.ticket)
        .await
        .unwrap();
    let server = tokio::spawn(axum::serve(listener, http::router(owner.clone())).into_future());
    let app = http::router(follower.clone());
    let request = || {
        axum::http::Request::builder()
            .uri("/")
            .header("host", format!("{}.preview.test", share.preview.id))
            .header("cookie", format!("__Host-macro-preview={cookie}"))
            .body(Body::empty())
            .unwrap()
    };
    let held = follower
        .peer_slots_for_test()
        .acquire_many_owned(1024)
        .await
        .unwrap();
    assert_eq!(
        app.clone().oneshot(request()).await.unwrap().status(),
        axum::http::StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    drop(held);
    let mut oversized = request();
    oversized
        .headers_mut()
        .insert("content-length", "16777217".parse().unwrap());
    assert_eq!(
        app.clone().oneshot(oversized).await.unwrap().status(),
        axum::http::StatusCode::BAD_REQUEST
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let response = app.oneshot(request()).await.unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::OK);
    assert_eq!(follower.peer_slots_for_test().available_permits(), 1023);
    release.notify_one();
    assert_eq!(
        response.into_body().collect().await.unwrap().to_bytes(),
        "streamed"
    );
    let all = tokio::time::timeout(
        Duration::from_secs(3),
        follower.peer_slots_for_test().acquire_many_owned(1024),
    )
    .await
    .unwrap()
    .unwrap();
    drop(all);
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let edge = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let edge_address = edge.local_addr().unwrap();
    let edge_task = tokio::spawn(axum::serve(edge, http::router(follower.clone())).into_future());
    let host = format!("{}.preview.test", share.preview.id);
    let mut upgrade = format!("ws://{host}/socket").into_client_request().unwrap();
    upgrade
        .headers_mut()
        .insert("origin", format!("https://{host}").parse().unwrap());
    upgrade.headers_mut().insert(
        "cookie",
        format!("__Host-macro-preview={cookie}").parse().unwrap(),
    );
    let (mut ws, _) = tokio_tungstenite::client_async(
        upgrade,
        tokio::net::TcpStream::connect(edge_address).await.unwrap(),
    )
    .await
    .unwrap();
    ws.send(tokio_tungstenite::tungstenite::Message::Text(
        "held upgrade".into(),
    ))
    .await
    .unwrap();
    assert_eq!(
        ws.next().await.unwrap().unwrap().into_text().unwrap(),
        "held upgrade"
    );
    assert_eq!(follower.peer_slots_for_test().available_permits(), 1023);
    assert_eq!(follower.peer_upgrades_for_test().available_permits(), 127);
    ws.close(None).await.unwrap();
    drop(ws);
    let requests = tokio::time::timeout(
        Duration::from_secs(3),
        follower.peer_slots_for_test().acquire_many_owned(1024),
    )
    .await
    .unwrap()
    .unwrap();
    let upgrades = tokio::time::timeout(
        Duration::from_secs(3),
        follower.peer_upgrades_for_test().acquire_many_owned(128),
    )
    .await
    .unwrap()
    .unwrap();
    drop(requests);
    drop(upgrades);
    edge_task.abort();
    server.abort();
    upstream_task.abort();
}
