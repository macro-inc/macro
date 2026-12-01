use super::*;

mod prompt_at_ready;

#[test]
fn the_event_stream_reconnects_fast_then_backs_off() {
    let mut delays = reconnect_delays();
    let first = delays.next_delay();
    assert!(
        first >= Duration::from_millis(187) && first <= Duration::from_millis(313),
        "first reconnect after {first:?}"
    );
    for _ in 0..10 {
        delays.next_delay();
    }
    let capped = delays.next_delay();
    assert!(
        capped >= Duration::from_millis(22_500) && capped <= Duration::from_millis(37_500),
        "capped reconnect after {capped:?}"
    );
}

#[test]
fn a_stream_that_ends_as_soon_as_it_opens_keeps_backing_off() {
    let mut delays = reconnect_delays();
    let mut attempt = 0;
    let at_once = Some(Duration::from_millis(5));

    reconnect_delay(at_once, &mut delays, &mut attempt);
    reconnect_delay(at_once, &mut delays, &mut attempt);
    let third = reconnect_delay(at_once, &mut delays, &mut attempt);

    assert_eq!(attempt, 3);
    assert!(
        third >= Duration::from_millis(750),
        "third reopen of a stream closed at once after {third:?}"
    );
}

#[test]
fn a_stream_that_stalled_after_holding_reopens_at_the_first_delay() {
    let mut delays = reconnect_delays();
    let mut attempt = 0;
    for _ in 0..5 {
        reconnect_delay(None, &mut delays, &mut attempt);
    }

    let stalled = reconnect_delay(Some(Duration::from_secs(70)), &mut delays, &mut attempt);

    assert_eq!(attempt, 1);
    assert!(
        stalled <= Duration::from_millis(313),
        "reopen after a stall after {stalled:?}"
    );
}

#[test]
fn a_fresh_dial_is_not_a_held_connection_until_it_has_lasted() {
    let (connected, mut runtime) = watch::channel(false);
    assert!(!runtime_held_since_last_look(&mut runtime));

    connected.send_replace(true);
    assert!(!runtime_held_since_last_look(&mut runtime));
    assert!(runtime_held_since_last_look(&mut runtime));

    // A drop and redial between looks starts the wait over.
    connected.send_replace(false);
    connected.send_replace(true);
    assert!(!runtime_held_since_last_look(&mut runtime));
    assert!(runtime_held_since_last_look(&mut runtime));

    connected.send_replace(false);
    assert!(!runtime_held_since_last_look(&mut runtime));
}

#[tokio::test]
async fn stop_does_not_wait_for_in_flight_work() {
    let cancel = CancellationToken::new();
    let daemon = Daemon {
        cancel,
        task: tokio::spawn(std::future::pending()),
        turns: ActiveTurns::default(),
        handoff: crate::harness::Handoffs::channel().1,
        runtime_connected: watch::channel(false).1,
        trigger_stream: watch::channel(TriggerStreamHealth::Connecting).1,
        hosting_problem: watch::channel(None).1,
        _presence_watch: AbortOnDropHandle::new(tokio::spawn(async {})),
        logs: OperationalLogs::default(),
    };

    tokio::time::timeout(Duration::from_secs(1), daemon.stop())
        .await
        .expect("daemon shutdown should abort in-flight work");
}

#[tokio::test]
#[expect(
    clippy::result_large_err,
    reason = "the handshake callback's error type is fixed by tungstenite's Callback trait"
)]
async fn startup_without_agents_serves_model_probes_and_stop_closes_the_runtime() {
    use agent_runtime_protocol::domain::schema::v0::{
        ModelProbeResult, SystemEvent, ToRuntimeMessage, ToServerMessage,
    };
    use futures::{SinkExt as _, StreamExt as _};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message;

    let gateway = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let storage = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config: Config = toml::from_str(include_str!("../../config.example.toml")).unwrap();
    config.macro_api.api_url = format!("http://{}", gateway.local_addr().unwrap());
    config.macro_api.storage_url = format!("http://{}", storage.local_addr().unwrap());
    config.workspace.path = std::env::current_dir().unwrap();
    config.harness.command = "python3".to_owned();
    config.harness.args = vec!["-c".to_owned(), include_str!("test_acp.py").to_owned()];
    let credentials = HarnessCredentials {
        harness_id: harness_id::HarnessId::TEST_A,
        token: "mhns_test".to_owned(),
        pairing_id: None,
    };
    let storage_task = tokio::spawn(async move {
        let (mut socket, _) = storage.accept().await.unwrap();
        let mut request = [0; 4096];
        let read = socket.read(&mut request).await.unwrap();
        assert!(String::from_utf8_lossy(&request[..read]).contains("/harnesses/me/agents"));
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]").await.unwrap();
    });
    let daemon = Daemon::start(config, credentials, Path::new("macrod.toml"), None)
        .await
        .unwrap();
    let (socket, _) = tokio::time::timeout(Duration::from_secs(2), gateway.accept())
        .await
        .expect("the runtime must connect before an agent exists")
        .unwrap();
    let mut socket = tokio_tungstenite::accept_hdr_async(
        socket,
        |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
            assert_eq!(request.uri().path(), "/runtime/ws");
            assert_eq!(request.headers()["x-macro-harness-token"], "mhns_test");
            assert_eq!(
                request.headers()["x-macro-runtime-accepts"],
                "agents-changed,apply-agent",
                "macrod must say it takes an agent teammate"
            );
            Ok(response)
        },
    )
    .await
    .unwrap();
    storage_task.await.unwrap();
    let mut health = daemon.trigger_stream_health();
    tokio::time::timeout(
        Duration::from_secs(2),
        health.wait_for(|health| *health == TriggerStreamHealth::NoAgentsBound),
    )
    .await
    .expect("the panel must hear that no agent is bound")
    .unwrap();
    socket
        .send(Message::Text(
            serde_json::to_string(&ToRuntimeMessage::ModelProbeRequest)
                .unwrap()
                .into(),
        ))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        let mut ready = false;
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                match serde_json::from_str::<ToServerMessage>(&text).unwrap() {
                    ToServerMessage::Event {
                        event: SystemEvent::AcpReady,
                    } => ready = true,
                    ToServerMessage::ModelProbeResponse { result } => {
                        assert!(
                            ready,
                            "the bridge must announce itself before answering probes"
                        );
                        let ModelProbeResult::Available { config_options } = result else {
                            panic!("model discovery failed: {result:?}");
                        };
                        let options = serde_json::to_value(config_options).unwrap();
                        assert_eq!(options[0]["currentValue"], "test-model");
                        break;
                    }
                    message => panic!("unexpected runtime message: {message:?}"),
                }
            }
        }
    })
    .await
    .expect("model discovery must work before any trigger");

    daemon.stop().await;
    tokio::time::timeout(Duration::from_secs(2), async {
        while let Some(Ok(_)) = socket.next().await {}
    })
    .await
    .expect("stopping must close the runtime socket");
    assert!(
        tokio::time::timeout(Duration::from_millis(1100), gateway.accept())
            .await
            .is_err(),
        "stopped daemon must not reconnect"
    );
}

/// A runtime gateway and storage stand-in for one daemon: storage answers
/// every request with no bound agents.
#[cfg(unix)]
async fn serve_storage(storage: tokio::net::TcpListener) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    loop {
        let Ok((mut socket, _)) = storage.accept().await else {
            return;
        };
        tokio::spawn(async move {
            let mut request = [0; 4096];
            let _ = socket.read(&mut request).await;
            let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]").await;
        });
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_handed_off_agent_keeps_running_and_streaming_under_the_next_daemon() {
    use agent_runtime_protocol::domain::schema::v0::{
        AcpMessage, SystemEvent, ToRuntimeMessage, ToServerMessage,
    };
    use futures::{SinkExt as _, StreamExt as _};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message;

    let gateway = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let storage = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config: Config = toml::from_str(include_str!("../../config.example.toml")).unwrap();
    config.macro_api.api_url = format!("http://{}", gateway.local_addr().unwrap());
    config.macro_api.storage_url = format!("http://{}", storage.local_addr().unwrap());
    config.workspace.path = std::env::current_dir().unwrap();
    config.harness.command = "python3".to_owned();
    config.harness.args = vec!["-c".to_owned(), include_str!("test_ticker.py").to_owned()];
    let credentials = HarnessCredentials {
        harness_id: harness_id::HarnessId::TEST_A,
        token: "mhns_test".to_owned(),
        pairing_id: None,
    };
    tokio::spawn(serve_storage(storage));

    /// Read frames into `ticks` (`(n, pid)`) until `limit` new ticks arrived
    /// or `until` accepts a frame.
    async fn read_ticks(
        socket: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
        ticks: &mut Vec<(u64, u64)>,
        limit: usize,
        mut until: impl FnMut(&ToServerMessage) -> bool,
    ) {
        let start = ticks.len();
        tokio::time::timeout(Duration::from_secs(10), async {
            while let Some(Ok(frame)) = socket.next().await {
                let Message::Text(text) = frame else { continue };
                let message: ToServerMessage = serde_json::from_str(&text).unwrap();
                if let ToServerMessage::Acp(AcpMessage(raw)) = &message {
                    let value = serde_json::to_value(raw).unwrap();
                    if value["method"] == "tick" {
                        ticks.push((
                            value["params"]["n"].as_u64().unwrap(),
                            value["params"]["pid"].as_u64().unwrap(),
                        ));
                    }
                }
                if until(&message) || ticks.len() - start >= limit {
                    return;
                }
            }
        })
        .await
        .expect("the gateway kept receiving frames");
    }

    let first = Daemon::start(
        config.clone(),
        credentials.clone(),
        Path::new("macrod.toml"),
        None,
    )
    .await
    .unwrap();
    let (socket, _) = gateway.accept().await.unwrap();
    let mut socket = tokio_tungstenite::accept_async(socket).await.unwrap();
    let mut ticks = Vec::new();
    read_ticks(&mut socket, &mut ticks, 50, |_| false).await;

    // Hand off while the agent streams. The first socket carries every line
    // read before the stop, then the disconnect, then closes.
    let handing_off = tokio::spawn(first.hand_off());
    let mut disconnected = false;
    read_ticks(&mut socket, &mut ticks, usize::MAX, |message| {
        disconnected = matches!(
            message,
            ToServerMessage::Event {
                event: SystemEvent::Disconnected
            }
        );
        disconnected
    })
    .await;
    assert!(disconnected, "the handoff announces the disconnect");
    let agent = handing_off
        .await
        .unwrap()
        .expect("the running agent is handed off");
    let handed_pid = u64::try_from(agent.pid().as_raw_nonzero().get()).unwrap();

    let second = Daemon::start(config, credentials, Path::new("macrod.toml"), Some(agent))
        .await
        .unwrap();
    let (socket, _) = gateway.accept().await.unwrap();
    let mut socket = tokio_tungstenite::accept_async(socket).await.unwrap();
    read_ticks(&mut socket, &mut ticks, 50, |_| false).await;

    // No tick lost or repeated across the two relays, and one agent process
    // produced them all.
    for (index, (n, _)) in ticks.iter().enumerate() {
        assert_eq!(
            *n, index as u64,
            "tick {index} arrived out of order or was lost"
        );
    }
    assert!(ticks.iter().all(|(_, pid)| *pid == handed_pid));

    // The adopted agent still takes requests.
    socket
        .send(Message::Text(
            serde_json::to_string(&ToRuntimeMessage::Acp(AcpMessage(
                serde_json::from_value(
                    serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "echo"}),
                )
                .unwrap(),
            )))
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let mut echoed = false;
    read_ticks(&mut socket, &mut ticks, usize::MAX, |message| {
        let ToServerMessage::Acp(AcpMessage(raw)) = message else {
            return false;
        };
        let value = serde_json::to_value(raw).unwrap();
        echoed = value["id"] == 1 && value["result"]["echo"] == "echo";
        echoed
    })
    .await;
    assert!(echoed);

    second.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_stalled_bound_agent_refresh_keeps_the_event_stream() {
    let storage = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut api: Config = toml::from_str(include_str!("../../config.example.toml")).unwrap();
    api.macro_api.storage_url = format!("http://{}", storage.local_addr().unwrap());
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(serve_storage_with_second_refresh(storage, seen, None));
    let client = EventStreamClient::new(
        &api.macro_api,
        &HarnessCredentials {
            harness_id: harness_id::HarnessId::TEST_A,
            token: "mhns_test".to_owned(),
            pairing_id: None,
        },
    );
    let cancel = CancellationToken::new();
    let agents_changed = Notify::new();
    let mut position = StreamPosition::new(std::time::SystemTime::now());
    let (health, _) = watch::channel(TriggerStreamHealth::Connecting);
    let logs = OperationalLogs::default();
    let hosting = crate::harness::Hosting::default();
    let serving = serve_once(
        &client,
        &NoWork,
        &cancel,
        &agents_changed,
        &mut position,
        &health,
        &logs,
        &hosting,
    );
    tokio::pin!(serving);

    let mut paths = Vec::new();
    while paths.len() < 6 {
        tokio::select! {
            _ = &mut serving => panic!("serving ended after {paths:?}"),
            path = requests.recv() => paths.push(path.unwrap()),
        }
    }

    // The second refresh stalls and times out; the same stream stays open and
    // the refreshes carry on.
    assert_eq!(
        paths,
        [
            "/harnesses/me/agents",
            "/harnesses/me",
            "/webhook/events/stream",
            "/harnesses/me/agents",
            "/harnesses/me/agents",
            "/harnesses/me/agents",
        ]
    );
    cancel.cancel();
    assert!(matches!(serving.await, ServeOutcome::Stopped));
}

#[tokio::test(start_paused = true)]
async fn a_refused_credential_on_refresh_ends_the_event_stream() {
    let storage = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut api: Config = toml::from_str(include_str!("../../config.example.toml")).unwrap();
    api.macro_api.storage_url = format!("http://{}", storage.local_addr().unwrap());
    let (seen, _requests) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(serve_storage_with_second_refresh(
        storage,
        seen,
        Some("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    ));
    let client = EventStreamClient::new(
        &api.macro_api,
        &HarnessCredentials {
            harness_id: harness_id::HarnessId::TEST_A,
            token: "mhns_test".to_owned(),
            pairing_id: None,
        },
    );
    let cancel = CancellationToken::new();
    let agents_changed = Notify::new();
    let mut position = StreamPosition::new(std::time::SystemTime::now());

    // The service checks credentials only when a stream opens, so a removed
    // harness must not keep reading the one it has.
    let (health, _) = watch::channel(TriggerStreamHealth::Connecting);
    let outcome = serve_once(
        &client,
        &NoWork,
        &cancel,
        &agents_changed,
        &mut position,
        &health,
        &OperationalLogs::default(),
        &crate::harness::Hosting::default(),
    )
    .await;
    let ServeOutcome::Ended { error, lasted } = outcome else {
        panic!("the stream outlived a refused credential");
    };
    assert!(format!("{error}").contains("401"), "{error}");
    assert!(lasted.is_some(), "the stream had opened");
}

#[tokio::test]
async fn an_accepted_bound_agent_read_runs_agents_stopped_for_refused_credentials() {
    // Stopped from the stream path while the runtime connection stayed up:
    // the next accepted harness call, here the bound-agent read, brings
    // them back without a runtime redial.
    let (teammates, engine, _directory) =
        crate::teammate::test::fake_hosting_stopped_for_refused_credentials().await;
    let mut statuses = teammates.subscribe();
    let storage = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut api: Config = toml::from_str(include_str!("../../config.example.toml")).unwrap();
    api.macro_api.storage_url = format!("http://{}", storage.local_addr().unwrap());
    let (seen, _requests) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(serve_storage_with_second_refresh(storage, seen, None));
    let client = EventStreamClient::new(
        &api.macro_api,
        &HarnessCredentials {
            harness_id: harness_id::HarnessId::TEST_A,
            token: "mhns_test".to_owned(),
            pairing_id: None,
        },
    );
    let cancel = CancellationToken::new();
    let agents_changed = Notify::new();
    let mut position = StreamPosition::new(std::time::SystemTime::now());
    let (health, _) = watch::channel(TriggerStreamHealth::Connecting);
    let hosting = crate::harness::Hosting::with(teammates.clone());
    let logs = OperationalLogs::default();
    let serving = serve_once(
        &client,
        &NoWork,
        &cancel,
        &agents_changed,
        &mut position,
        &health,
        &logs,
        &hosting,
    );
    tokio::pin!(serving);

    let running = async {
        while statuses.recv().await.unwrap().state
            != agent_runtime_protocol::domain::schema::v0::TeammateRunState::Running
        {}
    };
    tokio::select! {
        _ = &mut serving => panic!("serving ended"),
        outcome = tokio::time::timeout(Duration::from_secs(5), running) => {
            outcome.expect("the agent stopped for refused credentials runs again");
        }
    }
    assert_eq!(engine.runs(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_busy_stream_still_refreshes_the_bound_agents_every_ten_seconds() {
    // A heartbeat every second must not keep pushing the refresh back: it
    // is how a removed machine learns its credentials are refused.
    let storage = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut api: Config = toml::from_str(include_str!("../../config.example.toml")).unwrap();
    api.macro_api.storage_url = format!("http://{}", storage.local_addr().unwrap());
    let (seen, mut requests) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(serve_storage_with_busy_stream(storage, seen));
    let client = EventStreamClient::new(
        &api.macro_api,
        &HarnessCredentials {
            harness_id: harness_id::HarnessId::TEST_A,
            token: "mhns_test".to_owned(),
            pairing_id: None,
        },
    );
    let cancel = CancellationToken::new();
    let agents_changed = Notify::new();
    let mut position = StreamPosition::new(std::time::SystemTime::now());
    let (health, _) = watch::channel(TriggerStreamHealth::Connecting);
    let hosting = crate::harness::Hosting::default();
    let logs = OperationalLogs::default();
    let serving = serve_once(
        &client,
        &NoWork,
        &cancel,
        &agents_changed,
        &mut position,
        &health,
        &logs,
        &hosting,
    );
    tokio::pin!(serving);

    let started = tokio::time::Instant::now();
    let mut refreshes = 0;
    while refreshes < 4 {
        tokio::select! {
            _ = &mut serving => panic!("serving ended"),
            () = tokio::time::sleep(Duration::from_secs(60)) => panic!("only {refreshes} bound-agent reads in a minute"),
            path = requests.recv() => {
                if path.unwrap() == "/harnesses/me/agents" {
                    refreshes += 1;
                }
            }
        }
    }
    // The first read, then three refreshes ten seconds apart.
    assert!(
        started.elapsed() <= Duration::from_secs(31),
        "{:?}",
        started.elapsed()
    );
    cancel.cancel();
}

/// Storage for one bound agent whose event stream sends a heartbeat every
/// second; each request's path goes to `seen`.
async fn serve_storage_with_busy_stream(
    storage: tokio::net::TcpListener,
    seen: tokio::sync::mpsc::UnboundedSender<String>,
) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    const AGENTS: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n\
         [{\"bot_id\":\"00000000-0000-0000-0000-000000000001\",\"name\":\"a\",\"handle\":\"a\"}]";
    const HARNESS: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n\
         {\"allow_permission_bypass\":false,\"id\":\"00000000-0000-0000-0000-00000000000a\",\
          \"kind\":\"macrod\",\"name\":\"desk\",\
          \"owner\":{\"type\":\"user\",\"user_id\":\"macro|owner@example.com\"},\
          \"shared_team_ids\":[],\"created_by\":\"macro|owner@example.com\",\"created_at\":\"2026-11-01T00:00:00Z\",\
          \"updated_at\":\"2026-11-01T00:00:00Z\",\"connected\":true,\"last_connected_at\":null}";
    const STREAM: &str =
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

    loop {
        let Ok((mut socket, _)) = storage.accept().await else {
            return;
        };
        let mut request = [0; 4096];
        let read = socket.read(&mut request).await.unwrap_or(0);
        let path = String::from_utf8_lossy(&request[..read])
            .split_whitespace()
            .nth(1)
            .and_then(|target| target.split('?').next())
            .unwrap_or_default()
            .to_owned();
        let _ = seen.send(path.clone());
        match path.as_str() {
            "/harnesses/me/agents" | "/harnesses/me" => {
                let answer = if path == "/harnesses/me" {
                    HARNESS
                } else {
                    AGENTS
                };
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
            _ => {
                tokio::spawn(async move {
                    let _ = socket.write_all(STREAM.as_bytes()).await;
                    loop {
                        if socket
                            .write_all(b"event: heartbeat\ndata: \n\n")
                            .await
                            .is_err()
                        {
                            return;
                        }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                });
            }
        }
    }
}

/// Never runs: no event reaches it.
struct NoWork;

impl crate::trigger::WorkExecutor for NoWork {
    async fn execute(
        &self,
        _work: crate::trigger::TriggerWork,
        _details: &mut crate::telemetry::operational::TriggerDetails,
    ) -> Result<(), crate::dispatch::DispatchError> {
        Ok(())
    }
}

/// Storage for one bound agent: an event stream that stays open and quiet, and
/// a bound-agent list that answers every time but the second, which gets
/// `second_refresh` or, when that is `None`, never an answer. Each request's
/// path goes to `seen`.
async fn serve_storage_with_second_refresh(
    storage: tokio::net::TcpListener,
    seen: tokio::sync::mpsc::UnboundedSender<String>,
    second_refresh: Option<&'static str>,
) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    const AGENTS: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n\
         [{\"bot_id\":\"00000000-0000-0000-0000-000000000001\",\"name\":\"a\",\"handle\":\"a\"}]";
    const HARNESS: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n\
         {\"allow_permission_bypass\":false,\"id\":\"00000000-0000-0000-0000-00000000000a\",\
          \"kind\":\"macrod\",\"name\":\"desk\",\
          \"owner\":{\"type\":\"user\",\"user_id\":\"macro|owner@example.com\"},\
          \"shared_team_ids\":[],\"created_by\":\"macro|owner@example.com\",\"created_at\":\"2026-11-01T00:00:00Z\",\
          \"updated_at\":\"2026-11-01T00:00:00Z\",\"connected\":true,\"last_connected_at\":null}";
    const STREAM: &str =
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";

    let mut agent_lists = 0u8;
    let mut held = Vec::new();
    loop {
        let Ok((mut socket, _)) = storage.accept().await else {
            return;
        };
        let mut request = [0; 4096];
        let read = socket.read(&mut request).await.unwrap_or(0);
        let path = String::from_utf8_lossy(&request[..read])
            .split_whitespace()
            .nth(1)
            .and_then(|target| target.split('?').next())
            .unwrap_or_default()
            .to_owned();
        let answer = match path.as_str() {
            "/harnesses/me/agents" => {
                agent_lists += 1;
                if agent_lists == 2 {
                    second_refresh
                } else {
                    Some(AGENTS)
                }
            }
            "/harnesses/me" => Some(HARNESS),
            _ => Some(STREAM),
        };
        let _ = seen.send(path);
        match answer {
            Some(STREAM) => {
                let _ = socket.write_all(STREAM.as_bytes()).await;
                held.push(socket);
            }
            Some(answer) => {
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
            None => held.push(socket),
        }
    }
}

#[tokio::test]
async fn stream_reconnect_exports_classes_and_backoff_without_error_details() {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(path("/harnesses/me"))
        .respond_with(ResponseTemplate::new(401).set_body_string("synthetic-stream-body"))
        .mount(&server)
        .await;
    let credentials = HarnessCredentials {
        harness_id: harness_id::HarnessId::TEST_A,
        token: "mhns_synthetic-stream-token".to_owned(),
        pairing_id: None,
    };
    let api = crate::config::MacroApi {
        storage_url: server.uri(),
        ..Default::default()
    };
    let refused = EventStreamClient::new(&api, &credentials)
        .service_reports_connected()
        .await
        .unwrap_err();
    let errors = [
        (
            rootcause::report!(StreamStartTimeout)
                .attach("synthetic-stream")
                .into(),
            "start_timeout",
        ),
        (
            rootcause::report!(StreamStalled)
                .attach("synthetic-stream")
                .into(),
            "stalled",
        ),
        (refused, "credentials_refused"),
        (
            rootcause::report!("synthetic-stream-disconnect"),
            "disconnected",
        ),
    ];
    let (logs, mut next) = OperationalLogs::capture();
    for (index, (error, expected)) in errors.into_iter().enumerate() {
        let attempt = u32::try_from(index + 1).unwrap();
        logs.record(stream_reconnect(
            &error,
            attempt,
            Duration::from_millis(123),
        ));
        let record = next().unwrap();
        assert_eq!(record["reason"], expected);
        assert_eq!(record["attempt"], attempt);
        assert_eq!(record["backoff_ms"], 123);
        assert!(!record.to_string().contains("synthetic-stream"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_hosting_setup_is_tried_again_until_it_succeeds() {
    // Setting up hosting failed at start (another macrod writing the same
    // file, say): it is tried again with backoff, and the machine hosts once
    // it succeeds, with no restart.
    let ((teammates, _report), _engine, _exit, _directory) =
        crate::teammate::test::fake_hosting().await;
    let mut teammates = Some(
        std::sync::Arc::try_unwrap(teammates)
            .unwrap_or_else(|_| panic!("the only reference to the teammates")),
    );
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = std::sync::Arc::clone(&attempts);
    let hosting = crate::harness::Hosting::default();

    let (problem, shown) = watch::channel(None);

    let retry = set_up_hosting(&hosting, &problem, move || {
        if counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 {
            Err(crate::harness::HostingSetupError::Failed(
                rootcause::report!("could not write the seccomp profile"),
            ))
        } else {
            Ok(teammates.take())
        }
    });
    assert!(retry.is_some());
    assert!(hosting.current().is_none());
    assert!(shown.borrow().is_some());

    tokio::time::timeout(Duration::from_secs(60), hosting.ready())
        .await
        .expect("hosting is set up by a retry");
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 3);
    assert_eq!(*shown.borrow(), None);
}

#[tokio::test(start_paused = true)]
async fn invalid_teammate_settings_are_shown_and_retried_rarely() {
    // A typo in `[[teammates.allow]]` can't pass by retrying: the error is
    // shown, and the setup is tried again only every ten minutes.
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = std::sync::Arc::clone(&attempts);
    let hosting = crate::harness::Hosting::default();
    let (problem, shown) = watch::channel(None);

    let _retry = set_up_hosting(&hosting, &problem, move || {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(crate::harness::HostingSetupError::Settings(
            rootcause::report!("[[teammates.allow]]: 10.0.0 is not a network"),
        ))
    });
    let shown_now = shown.borrow().clone().expect("the error is shown");
    assert!(shown_now.contains("10.0.0 is not a network"), "{shown_now}");

    tokio::time::sleep(Duration::from_secs(9 * 60)).await;
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 1);
    tokio::time::sleep(Duration::from_secs(2 * 60)).await;
    assert_eq!(attempts.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert!(hosting.current().is_none());
}
