use super::*;

fn trigger(outcome: EventOutcome) -> Record {
    Record::Trigger {
        event_id: macro_uuid::Uuid::from_u128(0xff),
        work: Some(TriggerKind::OpenAndPrompt),
        outcome,
        api_status: Some(409),
        elapsed_ms: 10,
        receipt_lag_ms: Some(2),
        trace_id: None,
        sample_rate: outcome.sample_rate(),
        details: TriggerDetails::default(),
    }
}

#[test]
fn sampling_keeps_every_failure_with_a_separate_capacity() {
    let (senders, mut receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));

    logs.record(trigger(EventOutcome::Ok));
    assert!(receiver.successes.try_recv().is_err());

    for outcome in [
        EventOutcome::Workspace,
        EventOutcome::ApiUnreachable,
        EventOutcome::ApiRefused,
        EventOutcome::ApiConflict,
        EventOutcome::Dial,
    ] {
        logs.record(trigger(outcome));
        assert!(matches!(
            receiver.failures.try_recv().unwrap().record,
            Record::Trigger { outcome: actual, .. } if actual == outcome
        ));
    }
}

#[test]
fn a_full_offline_queue_counts_drops_without_waiting() {
    let (senders, mut receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));

    for _ in 0..FAILURE_CAPACITY + 3 {
        logs.record(trigger(EventOutcome::ApiConflict));
    }

    assert_eq!(receiver.failures.len(), FAILURE_CAPACITY);
    assert_eq!(receiver.drops.load(Ordering::Relaxed), 3);
    let mut pending = Vec::new();
    receiver.fill(&mut pending);
    assert_eq!(pending.len(), BATCH_SIZE);
}

#[tokio::test]
async fn a_pending_batch_retries_unchanged_after_intake_recovery() {
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    let server = MockServer::start().await;
    let (requests, mut received) = mpsc::unbounded_channel();
    let attempts = std::sync::atomic::AtomicUsize::new(0);
    Mock::given(method("POST"))
        .and(path("/logs"))
        .and(header("authorization", "Bearer fixture-assertion"))
        .respond_with(move |request: &Request| {
            requests.send(request.clone()).unwrap();
            if attempts.fetch_add(1, Ordering::Relaxed) == 0 {
                ResponseTemplate::new(502)
            } else {
                ResponseTemplate::new(204)
            }
        })
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/assertion"))
        .and(header("x-macro-harness-token", "mhns_fixture"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "token": "fixture-assertion",
            "expires_in": 900,
        })))
        .expect(1)
        .mount(&server)
        .await;
    let (senders, receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));
    logs.record(trigger(EventOutcome::ApiConflict));

    let worker = tokio::spawn(receiver.run(
        Delivery {
            client: reqwest::Client::new(),
            endpoint: format!("{}/logs", server.uri()).parse().unwrap(),
            assertion_url: format!("{}/assertion", server.uri()),
            harness_token: zeroize::Zeroizing::new("mhns_fixture".to_owned()),
            assertion: None,
            auth_rejections: 0,
        },
        Platform::current().unwrap(),
    ));
    let (first, second) = tokio::time::timeout(Duration::from_secs(10), async {
        (
            received.recv().await.unwrap(),
            received.recv().await.unwrap(),
        )
    })
    .await
    .expect("the pending record reaches the recovered intake");

    assert_eq!(first.body, second.body);
    assert!(!second.headers.contains_key("x-macro-harness-token"));
    let payload = String::from_utf8(second.body).unwrap();
    assert!(payload.contains("api_conflict"));
    assert!(!payload.contains("fixture-assertion"));
    assert!(!payload.contains("mhns_fixture"));

    drop(logs);
    tokio::time::timeout(Duration::from_secs(3), worker)
        .await
        .expect("the accepted batch is cleared")
        .unwrap();
}

#[test]
fn activation_requires_an_explicit_endpoint() {
    let credentials = HarnessCredentials {
        harness_id: harness_id::HarnessId::TEST_A,
        token: "fixture-token".to_owned(),
        pairing_id: None,
    };
    let api = MacroApi::default();
    for endpoint in [
        None,
        Some("http://example.invalid/logs"),
        Some("https://example.invalid/logs?secret=fixture"),
    ] {
        let logs = OperationalLogs::start_with_endpoint(endpoint, &api, &credentials);
        assert!(!logs.enabled());
        logs.record(trigger(EventOutcome::ApiConflict));
    }
}

#[test]
fn a_branch_tag_cannot_be_serialized_as_a_version() {
    let versions = [
        (Some("branch/synthetic-private"), "dev"),
        (Some("0.1.0"), "dev"),
        (Some("v2026.01.02.1"), "v2026.1.2.1"),
        (Some("v2026.99.2.1"), "dev"),
        (None, "0.1.0"),
    ];
    for (tag, expected) in versions {
        assert_eq!(
            serde_json::to_value(BuildVersion::parse(tag, "0.1.0")).unwrap(),
            expected
        );
    }
}

#[test]
fn sampled_successes_do_not_consume_failure_capacity_and_failures_are_selected_first() {
    let (senders, mut receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));
    for _ in 0..=SUCCESS_CAPACITY {
        let Record::Trigger {
            mut event_id,
            work,
            outcome,
            api_status,
            elapsed_ms,
            receipt_lag_ms,
            trace_id,
            sample_rate,
            details,
        } = trigger(EventOutcome::Ok)
        else {
            panic!("expected test trigger");
        };
        event_id = macro_uuid::Uuid::from_u128(event_id.as_u128() & !0xff | 1);
        logs.record(Record::Trigger {
            event_id,
            work,
            outcome,
            api_status,
            elapsed_ms,
            receipt_lag_ms,
            trace_id,
            sample_rate,
            details,
        });
    }
    logs.record(trigger(EventOutcome::ApiConflict));

    assert_eq!(receiver.drops.load(Ordering::Relaxed), 1);
    let mut batch = Vec::new();
    receiver.fill(&mut batch);
    assert!(matches!(
        batch[0].record,
        Record::Trigger {
            outcome: EventOutcome::ApiConflict,
            sample_rate: 1,
            ..
        }
    ));
    assert!(matches!(
        batch[1].record,
        Record::Trigger {
            outcome: EventOutcome::Ok,
            sample_rate: 16,
            ..
        }
    ));
}

#[test]
fn timestamps_recover_after_the_clock_moves_back() {
    let last = AtomicU64::new(0);
    assert_eq!(next_timestamp(&last, 1_000_000), 1_000_000);
    assert_eq!(next_timestamp(&last, 1_000_000), 1_000_001);
    assert_eq!(next_timestamp(&last, 500_000), 500_000);
}

fn mock_delivery(server: &wiremock::MockServer) -> Delivery {
    Delivery {
        client: reqwest::Client::new(),
        endpoint: format!("{}/logs", server.uri()).parse().unwrap(),
        assertion_url: format!("{}/assertion", server.uri()),
        harness_token: zeroize::Zeroizing::new("mhns_fixture".to_owned()),
        assertion: None,
        auth_rejections: 0,
    }
}

async fn send_with_assertion(delivery: &mut Delivery, batch: &Batch<'_>) -> DeliveryOutcome {
    match delivery.prepare_assertion().await {
        Ok(()) => delivery.send(batch).await,
        Err(outcome) => outcome,
    }
}

fn mock_assertion() -> wiremock::ResponseTemplate {
    wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "token": "fixture.assertion.jwt",
        "expires_in": 900,
    }))
}

#[tokio::test]
async fn flush_interrupts_backoff_and_drains_through_restart_failure() {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    let server = MockServer::start().await;
    let (requests, mut received) = mpsc::unbounded_channel();
    let attempts = AtomicU64::new(0);
    Mock::given(path("/logs"))
        .respond_with(move |request: &Request| {
            requests.send(request.body.clone()).unwrap();
            ResponseTemplate::new(if attempts.fetch_add(1, Ordering::Relaxed) == 0 {
                502
            } else {
                204
            })
        })
        .expect(3)
        .mount(&server)
        .await;
    Mock::given(path("/assertion"))
        .respond_with(mock_assertion())
        .mount(&server)
        .await;
    let (senders, receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));
    for _ in 0..=BATCH_SIZE {
        logs.record(trigger(EventOutcome::ApiConflict));
    }
    #[cfg(unix)]
    logs.record(Record::UpdateApply {
        from: None,
        to: ReleaseTag::parse("v2026.1.1.1").unwrap(),
        method: OperationalApplyMethod::ExecveHandoff,
        active_prompts: 0,
        result: UpdateResult::RestartFailed,
    });

    let worker = tokio::spawn(receiver.run(mock_delivery(&server), Platform::current().unwrap()));
    let failed = received.recv().await.unwrap();
    tokio::time::timeout(Duration::from_millis(900), logs.flush())
        .await
        .expect("flush should skip the retry and inter-batch waits");
    assert_eq!(failed, received.try_recv().unwrap());
    let tail: serde_json::Value = serde_json::from_slice(&received.try_recv().unwrap()).unwrap();
    #[cfg(unix)]
    assert_eq!(tail["records"][1]["result"], "restart_failed");
    #[cfg(not(unix))]
    assert_eq!(tail["records"][0]["outcome"], "api_conflict");
    worker.abort();
}

#[tokio::test]
async fn assertion_refreshes_on_rejection_or_either_clock_and_caps_auth_retries() {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(path("/assertion"))
        .respond_with(mock_assertion())
        .expect(5)
        .mount(&server)
        .await;
    let attempts = AtomicU64::new(0);
    Mock::given(path("/logs"))
        .respond_with(move |_: &wiremock::Request| {
            ResponseTemplate::new(if attempts.fetch_add(1, Ordering::Relaxed) == 0 {
                401
            } else {
                403
            })
        })
        .expect(3)
        .mount(&server)
        .await;
    let mut delivery = mock_delivery(&server);
    delivery.prepare_assertion().await.unwrap();
    assert_eq!(
        delivery.assertion.as_ref().unwrap().token.as_str(),
        "fixture.assertion.jwt"
    );
    delivery.assertion.as_mut().unwrap().wall_refresh_at = SystemTime::now();
    assert!(delivery.prepare_assertion().await.is_ok());
    delivery.assertion.as_mut().unwrap().refresh_at = tokio::time::Instant::now();
    assert!(delivery.prepare_assertion().await.is_ok());

    let platform = Platform::current().unwrap();
    let batch = Batch {
        version: BuildVersion::running(),
        os: platform.os,
        arch: platform.arch,
        records: &[],
    };
    assert_eq!(
        send_with_assertion(&mut delivery, &batch).await,
        DeliveryOutcome::Retry
    );
    assert!(delivery.assertion.is_none());
    assert_eq!(
        send_with_assertion(&mut delivery, &batch).await,
        DeliveryOutcome::Retry
    );
    assert!(delivery.assertion.is_none());
    assert_eq!(
        send_with_assertion(&mut delivery, &batch).await,
        DeliveryOutcome::Rejected
    );
    assert!(delivery.assertion.is_none());
}

#[tokio::test]
async fn disabled_exporter_makes_no_http_requests() {
    let server = wiremock::MockServer::start().await;
    let api = MacroApi {
        api_url: server.uri(),
        ..MacroApi::default()
    };
    let credentials = HarnessCredentials {
        harness_id: harness_id::HarnessId::TEST_A,
        token: "mhns_fixture".to_owned(),
        pairing_id: None,
    };
    let logs = OperationalLogs::start_with_endpoint(None, &api, &credentials);
    logs.record(trigger(EventOutcome::ApiConflict));
    logs.flush().await;
    tokio::time::sleep(SEND_INTERVAL + Duration::from_millis(100)).await;
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn retries_and_invalid_endpoint_never_trace_credentials_or_bodies() {
    use tracing::instrument::WithSubscriber as _;
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let captured = crate::telemetry::CapturedLogs::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    async {
        let server = MockServer::start().await;
        let credentials = HarnessCredentials {
            harness_id: harness_id::HarnessId::TEST_A,
            token: "mhns_fixture".to_owned(),
            pairing_id: None,
        };
        let api = MacroApi {
            api_url: server.uri(),
            ..MacroApi::default()
        };
        let disabled = OperationalLogs::start_with_endpoint(
            Some("https://fixture-user:fixture-password@example.invalid/logs"),
            &api,
            &credentials,
        );
        assert!(!disabled.enabled());
        let assertion_calls = AtomicU64::new(0);
        Mock::given(path("/assertion"))
            .respond_with(move |_: &wiremock::Request| {
                if assertion_calls.fetch_add(1, Ordering::Relaxed) == 0 {
                    ResponseTemplate::new(500).set_body_string("fixture-response-body")
                } else {
                    mock_assertion()
                }
            })
            .expect(3)
            .mount(&server)
            .await;
        let logs_calls = AtomicU64::new(0);
        Mock::given(path("/logs"))
            .respond_with(move |_: &wiremock::Request| {
                ResponseTemplate::new(match logs_calls.fetch_add(1, Ordering::Relaxed) {
                    0 => 401,
                    1 => 500,
                    _ => 204,
                })
                .set_body_string("fixture-response-body")
            })
            .expect(3)
            .mount(&server)
            .await;
        let platform = Platform::current().unwrap();
        let batch = Batch {
            version: BuildVersion::running(),
            os: platform.os,
            arch: platform.arch,
            records: &[],
        };
        let mut delivery = mock_delivery(&server);
        for expected in [
            DeliveryOutcome::Retry,
            DeliveryOutcome::Retry,
            DeliveryOutcome::Retry,
            DeliveryOutcome::Accepted,
        ] {
            assert_eq!(send_with_assertion(&mut delivery, &batch).await, expected);
        }
    }
    .with_subscriber(subscriber)
    .await;

    let output = captured.text();
    assert!(output.contains("invalid macrod operational logs intake"));
    for sentinel in [
        "mhns_fixture",
        "fixture.assertion.jwt",
        "fixture-user",
        "fixture-password",
        "fixture-response-body",
    ] {
        assert!(!output.contains(sentinel));
    }
}

#[tokio::test(start_paused = true)]
async fn drop_warnings_report_only_counts_and_wait_sixty_seconds() {
    use tracing::instrument::WithSubscriber as _;

    let captured = crate::telemetry::CapturedLogs::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let (senders, receiver) = OperationalLogs::channel();
    let drops = senders.drops.clone();
    drops.store(1, Ordering::Relaxed);
    let delivery = Delivery {
        client: reqwest::Client::new(),
        endpoint: "http://127.0.0.1:0/fixture-private-endpoint"
            .parse()
            .unwrap(),
        assertion_url: "http://127.0.0.1:0/fixture-private-assertion".to_owned(),
        harness_token: zeroize::Zeroizing::new("mhns_fixture".to_owned()),
        assertion: None,
        auth_rejections: 0,
    };
    let worker = tokio::spawn(
        receiver
            .run(delivery, Platform::current().unwrap())
            .with_subscriber(subscriber),
    );
    tokio::time::sleep(Duration::from_millis(1)).await;
    let warnings = || captured.text().matches("operational logs dropped").count();
    assert_eq!(warnings(), 1);
    drops.store(2, Ordering::Relaxed);
    tokio::time::sleep(Duration::from_secs(59)).await;
    assert_eq!(warnings(), 1);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(warnings(), 2);
    worker.abort();
    let output = captured.text();
    assert!(output.contains("dropped_total=2"));
    assert!(!output.contains("fixture-private"));
    assert!(!output.contains("mhns_fixture"));
    drop(senders);
}

#[tokio::test]
async fn failures_lead_the_first_batch_when_the_issuer_recovers() {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    let server = MockServer::start().await;
    let (attempts, mut attempted) = mpsc::unbounded_channel();
    let count = AtomicU64::new(0);
    Mock::given(path("/assertion"))
        .respond_with(move |_: &Request| {
            attempts.send(()).unwrap();
            if count.fetch_add(1, Ordering::Relaxed) == 0 {
                ResponseTemplate::new(503)
            } else {
                mock_assertion()
            }
        })
        .expect(2)
        .mount(&server)
        .await;
    let (requests, mut received) = mpsc::unbounded_channel();
    Mock::given(path("/logs"))
        .respond_with(move |request: &Request| {
            requests.send(request.body.clone()).unwrap();
            ResponseTemplate::new(204)
        })
        .expect(2)
        .mount(&server)
        .await;
    let (senders, receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));
    for index in 0..BATCH_SIZE {
        let mut success = trigger(EventOutcome::Ok);
        if let Record::Trigger { event_id, .. } = &mut success {
            *event_id = macro_uuid::Uuid::from_u128(((index as u128) << 8) | 1);
        }
        logs.record(success);
    }

    let worker = tokio::spawn(receiver.run(mock_delivery(&server), Platform::current().unwrap()));
    tokio::time::timeout(Duration::from_secs(5), attempted.recv())
        .await
        .unwrap()
        .unwrap();
    logs.record(trigger(EventOutcome::ApiConflict));
    logs.flush().await;
    let first: serde_json::Value = serde_json::from_slice(&received.try_recv().unwrap()).unwrap();
    let second: serde_json::Value = serde_json::from_slice(&received.try_recv().unwrap()).unwrap();
    assert_eq!(first["records"].as_array().unwrap().len(), BATCH_SIZE);
    assert_eq!(first["records"][0]["outcome"], "api_conflict");
    assert_eq!(second["records"].as_array().unwrap().len(), 1);
    assert_eq!(second["records"][0]["outcome"], "ok");
    worker.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn a_second_flush_interrupts_backoff_after_the_first_flush_times_out() {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate};

    let server = MockServer::start().await;
    let (requests, mut received) = mpsc::unbounded_channel();
    let attempts = AtomicU64::new(0);
    Mock::given(path("/logs"))
        .respond_with(move |request: &Request| {
            requests.send(request.body.clone()).unwrap();
            ResponseTemplate::new(if attempts.fetch_add(1, Ordering::Relaxed) < 2 {
                502
            } else {
                204
            })
        })
        .expect(4)
        .mount(&server)
        .await;
    Mock::given(path("/assertion"))
        .respond_with(mock_assertion())
        .mount(&server)
        .await;
    let (senders, receiver) = OperationalLogs::channel();
    let logs = OperationalLogs(Some(senders));
    logs.record(trigger(EventOutcome::ApiConflict));

    let worker = tokio::spawn(receiver.run(mock_delivery(&server), Platform::current().unwrap()));
    let start = tokio::time::Instant::now();
    logs.flush().await;
    assert!(start.elapsed() >= Duration::from_secs(2));
    let pending = received.try_recv().unwrap();
    assert_eq!(pending, received.try_recv().unwrap());
    assert!(received.try_recv().is_err());

    logs.record(Record::UpdateApply {
        from: None,
        to: ReleaseTag::parse("v2026.1.1.1").unwrap(),
        method: OperationalApplyMethod::ExecveHandoff,
        active_prompts: 0,
        result: UpdateResult::RestartFailed,
    });
    tokio::time::timeout(Duration::from_millis(400), logs.flush())
        .await
        .expect("the second flush should interrupt the remaining backoff");
    assert_eq!(pending, received.try_recv().unwrap());
    let tail: serde_json::Value = serde_json::from_slice(&received.try_recv().unwrap()).unwrap();
    assert_eq!(tail["records"][0]["result"], "restart_failed");
    worker.abort();
}
