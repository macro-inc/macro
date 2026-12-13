use super::*;
use futures::StreamExt as _;
use harness_id::HarnessId;
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;

fn test_adopted() -> Arc<AdoptedSessionManager> {
    AdoptedSessionManager::new(
        crate::adopted::FsAdoptedStore(std::env::temp_dir().join("macrod-runtime-test")),
        None,
    )
}

fn start_runtime(listener: &TcpListener) -> Runtime {
    Runtime::start(
        &MacroApi {
            egress_url: None,
            api_url: format!("http://{}", listener.local_addr().unwrap()),
            storage_url: "http://unused".to_owned(),
            web_url: "http://unused".to_owned(),
        },
        &HarnessCredentials {
            harness_id: HarnessId::TEST_A,
            token: "mhns_test".to_owned(),
            pairing_id: None,
        },
        Some(Harness {
            command: "cat".to_owned(),
            args: Vec::new(),
            env: Default::default(),
        }),
        Path::new("/"),
        crate::guard::RuntimeGuard::new(Path::new("/")),
        None,
        ActiveTurns::default(),
        None,
        crate::harness::Handoffs::channel().0,
        None,
        test_adopted(),
    )
}

#[tokio::test]
#[expect(
    clippy::result_large_err,
    reason = "the handshake callback's error type is fixed by tungstenite's Callback trait"
)]
async fn retries_transient_failure_and_closed_connection_without_triggers() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let runtime = start_runtime(&listener);
    let (socket, _) = listener.accept().await.unwrap();
    let _ = tokio_tungstenite::accept_hdr_async(
        socket,
        |req: &tungstenite::handshake::server::Request, _| {
            assert_eq!(
                req.headers()
                    .get(crate::clients::link::RUNTIME_VERSION_HEADER)
                    .and_then(|v| v.to_str().ok()),
                Some(crate::update::VERSION),
                "WebSocket dial must send x-macro-runtime-version header"
            );
            Err(tungstenite::http::Response::builder()
                .status(429)
                .body(None)
                .unwrap())
        },
    )
    .await;

    let (socket, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .expect("retry startup without an agent trigger")
        .unwrap();
    let mut socket = accept_async(socket).await.unwrap();
    runtime.ensure_connected().await.unwrap();
    // Concurrent deliveries must share the existing connection.
    let (first, second) = tokio::join!(runtime.ensure_connected(), runtime.ensure_connected());
    first.unwrap();
    second.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );

    socket.close(None).await.unwrap();
    while socket.next().await.is_some() {}
    let (socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
        .await
        .expect("reconnect after the gateway closes while idle")
        .unwrap();
    let _socket = accept_async(socket).await.unwrap();
    runtime.ensure_connected().await.unwrap();
}

#[tokio::test]
#[expect(
    clippy::result_large_err,
    reason = "the handshake callback's error type is fixed by tungstenite's Callback trait"
)]
async fn refused_credentials_stop_reconnecting() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let runtime = start_runtime(&listener);
    let (socket, _) = listener.accept().await.unwrap();
    let _ = tokio_tungstenite::accept_hdr_async(
        socket,
        |_: &tungstenite::handshake::server::Request, _| {
            Err(tungstenite::http::Response::builder()
                .status(401)
                .body(None)
                .unwrap())
        },
    )
    .await;

    let error = tokio::time::timeout(Duration::from_secs(1), runtime.ensure_connected())
        .await
        .expect("permanent refusal should finish without waiting for a retry")
        .unwrap_err();
    assert!(matches!(error, tungstenite::Error::ConnectionClosed));
    assert!(runtime._task.is_finished());
}

#[tokio::test(start_paused = true)]
async fn dispatch_does_not_wait_forever_for_a_connection() {
    let (_sender, connected) = watch::channel(false);
    let runtime = Runtime {
        connected,
        agents_changed: Arc::default(),
        _task: AbortOnDropHandle::new(tokio::spawn(std::future::pending())),
    };
    let error = runtime.ensure_connected().await.unwrap_err();
    assert!(
        matches!(error, tungstenite::Error::Io(error) if error.kind() == std::io::ErrorKind::TimedOut)
    );
}

#[test]
fn retry_policy_distinguishes_temporary_refusals_from_invalid_credentials() {
    for (status, retry) in [
        (401, false),
        (403, false),
        (404, false),
        (408, true),
        (429, true),
        (503, true),
    ] {
        let error = tungstenite::Error::Http(Box::new(
            tungstenite::http::Response::builder()
                .status(status)
                .body(None)
                .unwrap(),
        ));
        assert_eq!(
            crate::clients::link::map_ws_error(error).retryable,
            retry,
            "HTTP {status}"
        );
    }
    assert!(crate::clients::link::map_ws_error(tungstenite::Error::ConnectionClosed).retryable);
    assert!(
        crate::clients::link::map_ws_error(tungstenite::Error::Io(
            std::io::ErrorKind::ConnectionRefused.into(),
        ))
        .retryable
    );
    for error in [
        tungstenite::error::UrlError::UnsupportedUrlScheme,
        tungstenite::error::UrlError::UnableToConnect("invalid credential header".to_owned()),
    ] {
        assert!(!crate::clients::link::map_ws_error(tungstenite::Error::Url(error)).retryable);
    }
}

/// Whether `delay` is within a quarter of `expected`, the jitter bound.
fn near(delay: Duration, expected: Duration) -> bool {
    delay >= expected.mul_f64(0.75) && delay <= expected.mul_f64(1.25)
}

#[test]
fn a_healthy_connection_is_redialed_at_once_and_failures_back_off() {
    let mut backoff = reconnect_strategy();
    let mut history = RedialHistory::default();
    let mut now = Instant::now();
    let mut redial = |lasted: Option<Duration>| {
        now += lasted.unwrap_or_default() + FLAP_WINDOW;
        redial_delay(lasted, now, &mut history, &mut backoff)
    };
    let ms = Duration::from_millis;
    let first = redial(None);
    assert!(near(first, ms(250)), "first redial after {first:?}");
    let second = redial(None);
    assert!(near(second, ms(500)), "second redial after {second:?}");
    // A connection that dropped quickly is still a failure.
    let third = redial(Some(Duration::from_secs(1)));
    assert!(near(third, ms(1_000)), "third redial after {third:?}");
    // So is one the gateway dropped for silence 20 s in, as a laptop waking
    // briefly from sleep makes: redialing those at once loops.
    let fourth = redial(Some(Duration::from_secs(20)));
    assert!(near(fourth, ms(2_000)), "fourth redial after {fourth:?}");
    for _ in 0..10 {
        redial(None);
    }
    let capped = redial(None);
    assert!(
        near(capped, MAX_RECONNECT_DELAY),
        "capped redial after {capped:?}"
    );
    assert_eq!(redial(Some(HEALTHY_CONNECTION)), Duration::ZERO);
    let after_reset = redial(None);
    assert!(
        near(after_reset, ms(250)),
        "redial after a healthy connection: {after_reset:?}"
    );
}

#[test]
fn healthy_connections_that_keep_ending_back_off_until_one_outlives_the_window() {
    let mut backoff = reconnect_strategy();
    let mut history = RedialHistory::default();
    let mut now = Instant::now();
    let mut connect_for = |lasted: Duration| {
        now += lasted;
        redial_delay(Some(lasted), now, &mut history, &mut backoff)
    };
    let ms = Duration::from_millis;
    // Each lasts past HEALTHY_CONNECTION, as the sockets a service restore
    // burst silenced did: the first two are redialed at once.
    let eighty_seconds = Duration::from_secs(80);
    assert_eq!(connect_for(eighty_seconds), Duration::ZERO);
    assert_eq!(connect_for(eighty_seconds), Duration::ZERO);
    // The third ending inside the window is a flap, and backs off, growing.
    let third = connect_for(eighty_seconds);
    assert!(
        near(third, FIRST_RECONNECT_DELAY),
        "third redial after {third:?}"
    );
    let fourth = connect_for(eighty_seconds);
    assert!(near(fourth, ms(500)), "fourth redial after {fourth:?}");
    let fifth = connect_for(eighty_seconds);
    assert!(near(fifth, ms(1_000)), "fifth redial after {fifth:?}");
    // A connection that outlives the window ends the flap.
    assert_eq!(connect_for(Duration::from_secs(15 * 60)), Duration::ZERO);
    assert_eq!(connect_for(eighty_seconds), Duration::ZERO);
}

#[tokio::test]
async fn the_agent_starts_while_the_runtime_dials() {
    // Accepts the TCP connection but never answers the handshake, so the
    // dial is still pending when the agent reports in.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let directory = tempfile::tempdir().unwrap();
    let started = directory.path().join("started");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&started)
            .status()
            .unwrap()
            .success()
    );
    let _runtime = Runtime::start(
        &MacroApi {
            egress_url: None,
            api_url: format!("http://{}", listener.local_addr().unwrap()),
            storage_url: "http://unused".to_owned(),
            web_url: "http://unused".to_owned(),
        },
        &HarnessCredentials {
            harness_id: HarnessId::TEST_A,
            token: "mhns_test".to_owned(),
            pairing_id: None,
        },
        Some(Harness {
            command: "sh".to_owned(),
            args: vec![
                "-c".to_owned(),
                format!("echo up > {}; exec cat", started.display()),
            ],
            env: Default::default(),
        }),
        Path::new("/"),
        crate::guard::RuntimeGuard::new(Path::new("/")),
        None,
        ActiveTurns::default(),
        None,
        crate::harness::Handoffs::channel().0,
        None,
        test_adopted(),
    );
    let read = tokio::task::spawn_blocking(move || std::fs::read_to_string(started));
    let line = tokio::time::timeout(Duration::from_secs(3), read)
        .await
        .expect("the agent starts before the runtime connects")
        .unwrap()
        .unwrap();
    assert_eq!(line, "up\n");
    let (_socket, _) = listener.accept().await.unwrap();
}
