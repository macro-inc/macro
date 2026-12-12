use super::*;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn server_events_turn_off_geoip_and_keep_their_properties() {
    assert_eq!(
        capture_payload(
            "phc_test",
            "macro|user@example.com",
            "integration_connected",
            json!({ "provider": "linear" }),
        ),
        json!({
            "api_key": "phc_test",
            "event": "integration_connected",
            "distinct_id": "macro|user@example.com",
            "properties": { "provider": "linear", "$geoip_disable": true },
        })
    );
}

#[test]
fn events_without_properties_still_turn_off_geoip() {
    assert_eq!(
        capture_payload("phc_test", "macro|user@example.com", "team_create", ())["properties"],
        json!({ "$geoip_disable": true })
    );
}

/// A PostHog stand-in that answers each connection in turn from `responses`:
/// `None` closes the connection without answering, the way a GOAWAY ends a
/// request in flight; `Some(status)` answers with that status. Returns its
/// host and the number of requests it read.
async fn fake_posthog(responses: Vec<Option<u16>>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    tokio::spawn(async move {
        for response in responses {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0; 64 * 1024];
            let _ = socket.read(&mut buf).await.unwrap();
            seen.fetch_add(1, Ordering::SeqCst);
            if let Some(status) = response {
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
            }
            drop(socket);
        }
    });
    (host, requests)
}

#[tokio::test]
async fn a_capture_cut_off_by_a_closed_connection_is_sent_again() {
    let (host, requests) = fake_posthog(vec![None, Some(200)]).await;
    let provider = PostHogProvider::new("phc_test".to_owned(), host);

    provider
        .capture("macro|user@example.com", "team_create", ())
        .await
        .expect("the resent capture succeeds");

    assert_eq!(requests.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_capture_gives_up_after_three_closed_connections() {
    let (host, requests) = fake_posthog(vec![None, None, None]).await;
    let provider = PostHogProvider::new("phc_test".to_owned(), host);

    let error = provider
        .capture("macro|user@example.com", "team_create", ())
        .await
        .expect_err("every attempt fails");

    assert!(error.is_request());
    assert_eq!(requests.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_capture_posthog_refuses_is_not_sent_again() {
    let (host, requests) = fake_posthog(vec![Some(400), Some(200)]).await;
    let provider = PostHogProvider::new("phc_test".to_owned(), host);

    let error = provider
        .capture("macro|user@example.com", "team_create", ())
        .await
        .expect_err("a 400 is final");

    assert_eq!(error.status().map(|status| status.as_u16()), Some(400));
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}
