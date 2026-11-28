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
