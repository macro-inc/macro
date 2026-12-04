use super::*;
use std::io::Write;
use std::sync::{Arc, Mutex};
use tracing::instrument::WithSubscriber;

#[derive(Clone, Default)]
struct Output(Arc<Mutex<Vec<u8>>>);

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn subscriber(output: &Output) -> impl tracing::Subscriber + Send + Sync + 'static {
    let output = output.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .without_time()
        .with_ansi(false)
        .with_target(false)
        .with_writer(move || output.clone())
        .finish()
}

#[tokio::test]
async fn retryable_outcome_emits_one_debug_event_with_error_and_payload_in_its_handler_span() {
    let (service, fake) = make_service(true);
    fake.0.lock().unwrap().fault = Some("link");
    let GmailOpsDisposition::LeaveForRedelivery { data, error, .. } =
        service.process(Ok(message(1, true)), 1).await
    else {
        panic!("database failure must retain the retry delivery");
    };
    let output = Output::default();
    tracing::subscriber::with_default(subscriber(&output), || {
        tracing::debug_span!("handle_retryable_error")
            .in_scope(|| record_retryable_error(&data, &error));
    });
    assert_eq!(
        String::from_utf8(output.0.lock().unwrap().clone()).unwrap(),
        format!(
            "DEBUG handle_retryable_error: Retryable error processing gmail ops message. error={error:?} payload={:?}\n",
            data.operation
        )
    );
}

#[tokio::test]
async fn deferred_outcome_emits_one_debug_event_with_error_and_payload_in_its_handler_span() {
    let (service, fake) = make_service(false);
    fake.0
        .lock()
        .unwrap()
        .replies
        .push_back(Err(EmailApiError::Transient {
            message: "provider unavailable".into(),
        }));
    let GmailOpsDisposition::FailureDelete { data, error, log } =
        service.process(Ok(message(1, true)), 1).await
    else {
        panic!("primary transient failure must move to the retry queue");
    };
    assert!(matches!(log, GmailOpsFailureLog::Deferred));
    let output = Output::default();
    tracing::subscriber::with_default(subscriber(&output), || {
        tracing::debug_span!("handle_non_retryable_error").in_scope(|| log.record(&data, &error));
    });
    assert_eq!(
        String::from_utf8(output.0.lock().unwrap().clone()).unwrap(),
        format!(
            "DEBUG handle_non_retryable_error: Deferred gmail ops message moved to the retry queue. The message will be deleted. error={error:?} payload={:?}\n",
            data.operation
        )
    );
}

#[tokio::test]
async fn successful_outcome_emits_one_debug_event_with_the_operation_in_its_processing_span() {
    let (service, _) = make_service(false);
    let output = Output::default();
    assert!(matches!(
        service
            .process(Ok(message(1, true)), 1)
            .with_subscriber(subscriber(&output))
            .await,
        GmailOpsDisposition::DoneDelete
    ));
    assert_eq!(
        String::from_utf8(output.0.lock().unwrap().clone()).unwrap(),
        format!(
            "DEBUG inner_process_message{{link_id={LINK} queue=\"primary\"}}: Successfully processed Gmail operation operation_name=\"modify_message_labels\"\n"
        )
    );
}

fn folder_message(label: &str, add: bool) -> GmailOpsPubsubMessage {
    let mut input = message(1, true);
    let labels = vec![label.to_string()];
    if add {
        payload(&mut input).labels_to_add = labels;
    } else {
        payload(&mut input).labels_to_add.clear();
        payload(&mut input).labels_to_remove = labels;
    }
    input
}

async fn processed_output(
    service: &GmailOpsService<Fake, Fake, Fake>,
    input: GmailOpsPubsubMessage,
) -> String {
    let output = Output::default();
    service
        .process(Ok(input), 1)
        .with_subscriber(subscriber(&output))
        .await;
    String::from_utf8(output.0.lock().unwrap().clone()).unwrap()
}

fn event_line<'a>(output: &'a str, message: &str) -> &'a str {
    let lines: Vec<&str> = output
        .lines()
        .filter(|line| line.contains(message))
        .collect();
    assert_eq!(lines.len(), 1, "one {message:?} event in {output}");
    lines[0]
}

#[tokio::test]
async fn a_folder_write_counts_its_send_with_the_newer_writes_on_the_other_folder_labels() {
    let (service, fake) = make_service(false);
    fake.0.lock().unwrap().newer = vec![NewerLabelWrites {
        provider_label_id: "INBOX".into(),
        messages: 1,
    }];
    let output = processed_output(&service, folder_message("TRASH", true)).await;
    assert_eq!(
        fake.calls()[..3],
        [
            Call::Link,
            Call::Turns(ids(&[1]), vec!["TRASH".into()], WRITE),
            Call::Newer(ids(&[1]), vec!["INBOX".into(), "SPAM".into()], WRITE),
        ]
    );
    assert!(matches!(fake.calls()[3], Call::One(..)));
    let line = event_line(&output, "Gmail folder label write sent");
    for field in [
        "INFO inner_process_message{",
        "queue=\"primary\"",
        "newer_folder_writes=\"INBOX\"",
        "label=TRASH add=true messages=1 newer_folder_write=true newer_labels=INBOX newer_messages=1 queue=\"primary\"",
    ] {
        assert!(line.contains(field), "{field:?} in {line}");
    }
}

#[tokio::test]
async fn a_folder_write_with_no_newer_folder_write_is_counted_too() {
    let (service, fake) = make_service(true);
    let output = processed_output(&service, folder_message("INBOX", false)).await;
    assert!(fake.calls().contains(&Call::Newer(
        ids(&[1]),
        vec!["TRASH".into(), "SPAM".into()],
        WRITE
    )));
    let line = event_line(&output, "Gmail folder label write sent");
    assert!(
        line.contains("label=INBOX add=false messages=1 newer_folder_write=false newer_labels= newer_messages=0 queue=\"retry\""),
        "{line}"
    );
}

#[tokio::test]
async fn a_write_on_another_label_reads_no_newer_folder_writes() {
    let (service, fake) = make_service(false);
    let output = processed_output(&service, message(1, true)).await;
    assert!(
        !fake
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Newer(..)))
    );
    assert!(
        !output.contains("Gmail folder label write sent"),
        "{output}"
    );
}

#[tokio::test]
async fn a_failed_count_still_sends_the_folder_write() {
    let (service, fake) = make_service(false);
    fake.0.lock().unwrap().fault = Some("newer");
    let output = Output::default();
    assert!(matches!(
        service
            .process(Ok(folder_message("TRASH", true)), 1)
            .with_subscriber(subscriber(&output))
            .await,
        GmailOpsDisposition::DoneDelete
    ));
    assert!(
        fake.calls()
            .iter()
            .any(|call| matches!(call, Call::One(..)))
    );
    let output = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
    assert!(
        event_line(&output, "Failed to read newer folder label writes").starts_with(" WARN"),
        "{output}"
    );
}

#[tokio::test]
async fn each_retry_records_its_reason_on_the_span_and_its_event() {
    let cases = [
        (
            false,
            EmailApiError::RateLimited {
                retry_after: None,
                origin: RateLimitOrigin::Provider { concurrency: false },
            },
            "provider_rate_limited",
            "moving message from primary queue to retry queue",
        ),
        (
            true,
            EmailApiError::RateLimited {
                retry_after: None,
                origin: RateLimitOrigin::Local,
            },
            "local_quota",
            "retried after its backoff",
        ),
        (
            false,
            EmailApiError::Transient {
                message: "unavailable".into(),
            },
            "unavailable",
            "moving message from primary queue to retry queue",
        ),
    ];
    for (retry_worker, error, reason, message) in cases {
        let (service, fake) = make_service(retry_worker);
        fake.0.lock().unwrap().replies.push_back(Err(error));
        let output = processed_output(&service, folder_message("TRASH", true)).await;
        let queue = if retry_worker { "retry" } else { "primary" };
        let line = event_line(&output, message);
        for field in [
            format!("queue=\"{queue}\" retry_reason=\"{reason}\""),
            format!("retry_reason=\"{reason}\" queue=\"{queue}\""),
        ] {
            assert!(line.contains(&field), "{field:?} in {line}");
        }
    }
}

#[tokio::test]
async fn a_turn_wait_records_its_reason_on_the_span_and_its_event() {
    let (service, fake) = make_service(false);
    fake.0
        .lock()
        .unwrap()
        .turns
        .push_back(turns(&[(1, LabelWriteTurn::Wait)]));
    let output = processed_output(&service, message(1, true)).await;
    let line = event_line(&output, "still on their way, waiting for them");
    assert!(
        line.contains("retry_reason=\"turn_wait\" queue=\"primary\""),
        "{line}"
    );
    assert!(
        fake.calls()
            .iter()
            .any(|call| matches!(call, Call::Retry(_)))
    );
    let processed = output
        .lines()
        .rfind(|line| line.contains("inner_process_message{"))
        .unwrap();
    assert!(
        processed.contains("queue=\"primary\" retry_reason=\"turn_wait\""),
        "{output}"
    );
}
