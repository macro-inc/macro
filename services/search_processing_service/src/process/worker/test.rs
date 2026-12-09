use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use aws_sdk_sqs::types::{Message, MessageAttributeValue};

use super::*;

/// Records each visibility extension, requeue send, and original delete made
/// for a message.
#[derive(Clone, Default)]
struct RecordedLease {
    visibility_calls: Arc<Mutex<Vec<(Duration, i32)>>>,
    requeue_sends: Arc<Mutex<Vec<(Duration, i32, u32)>>>,
    original_deletes: Arc<Mutex<Vec<Duration>>>,
}

impl RecordedLease {
    fn visibility_calls(&self) -> Vec<(Duration, i32)> {
        self.visibility_calls.lock().unwrap().clone()
    }

    fn requeue_sends(&self) -> Vec<(Duration, i32, u32)> {
        self.requeue_sends.lock().unwrap().clone()
    }

    fn original_deletes(&self) -> Vec<Duration> {
        self.original_deletes.lock().unwrap().clone()
    }
}

struct FakeMessage {
    id: &'static str,
    started: tokio::time::Instant,
    requeues_so_far: u32,
    send_delay: Duration,
    delete_delay: Duration,
    fail_send: bool,
    fail_delete: bool,
    calls: RecordedLease,
}

impl MessageLease for FakeMessage {
    fn message_id(&self) -> &str {
        self.id
    }

    fn hide_for(&self, seconds: i32) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.calls
            .visibility_calls
            .lock()
            .unwrap()
            .push((self.started.elapsed(), seconds));
        async { Ok(()) }
    }

    fn shutdown_requeues(&self) -> u32 {
        self.requeues_so_far
    }

    fn send_requeue(
        &self,
        delay_seconds: i32,
        next_requeue_count: u32,
    ) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.calls.requeue_sends.lock().unwrap().push((
            self.started.elapsed(),
            delay_seconds,
            next_requeue_count,
        ));
        let delay = self.send_delay;
        let fail = self.fail_send;
        async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            if fail {
                anyhow::bail!("simulated SQS send failure");
            }
            Ok(())
        }
    }

    fn delete_original(&self) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.calls
            .original_deletes
            .lock()
            .unwrap()
            .push(self.started.elapsed());
        let delay = self.delete_delay;
        let fail = self.fail_delete;
        async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            if fail {
                anyhow::bail!("simulated SQS delete failure");
            }
            Ok(())
        }
    }
}

fn message() -> (FakeMessage, RecordedLease) {
    message_with(0, false)
}

fn message_with(requeues_so_far: u32, fail_send: bool) -> (FakeMessage, RecordedLease) {
    let calls = RecordedLease::default();
    (
        FakeMessage {
            id: "msg-1",
            started: tokio::time::Instant::now(),
            requeues_so_far,
            send_delay: Duration::ZERO,
            delete_delay: Duration::ZERO,
            fail_send,
            fail_delete: false,
            calls: calls.clone(),
        },
        calls,
    )
}

fn stop_after(after: Duration) -> StopDeadline {
    let token = CancellationToken::new();
    let deadline = StopDeadline::new(token.clone());
    let watcher = deadline.clone();
    tokio::spawn(async move {
        tokio::time::sleep(after).await;
        token.cancel();
        watcher.cancelled().await;
    });
    deadline
}

#[tokio::test(start_paused = true)]
async fn quick_work_leaves_the_visibility_alone() {
    let (message, calls) = message();

    let outcome = supervise(
        async {
            tokio::time::sleep(Duration::from_secs(10)).await;
            "indexed"
        },
        &message,
        &StopDeadline::new(CancellationToken::new()),
    )
    .await;

    assert_eq!(outcome, Supervised::Finished("indexed"));
    assert!(calls.visibility_calls().is_empty());
    assert!(calls.requeue_sends().is_empty());
    assert!(calls.original_deletes().is_empty());
}

#[tokio::test(start_paused = true)]
async fn long_work_keeps_its_message_hidden() {
    let (message, calls) = message();

    let outcome = supervise(
        async { tokio::time::sleep(Duration::from_secs(100)).await },
        &message,
        &StopDeadline::new(CancellationToken::new()),
    )
    .await;

    assert_eq!(outcome, Supervised::Finished(()));
    assert_eq!(
        calls.visibility_calls(),
        [30, 60, 90].map(|at| (Duration::from_secs(at), VISIBILITY_EXTENSION_SECONDS)),
        "hidden again well before the queue's 120 s would let it go"
    );
    assert!(calls.requeue_sends().is_empty());
}

#[tokio::test(start_paused = true)]
async fn work_still_running_after_a_stop_requeues_with_delay_instead_of_visibility_zero() {
    let (message, calls) = message();
    let stop = stop_after(Duration::from_secs(1));

    let outcome = supervise(std::future::pending::<()>(), &message, &stop).await;

    assert_eq!(outcome, Supervised::Requeued);
    assert!(
        calls.visibility_calls().is_empty(),
        "must never set visibility to 0 on stop: {:?}",
        calls.visibility_calls()
    );
    assert_eq!(
        calls.requeue_sends(),
        [(
            Duration::from_secs(1) + DRAIN_GRACE,
            STOP_REQUEUE_DELAY_SECONDS,
            1
        )]
    );
    assert_eq!(
        calls.original_deletes(),
        [Duration::from_secs(1) + DRAIN_GRACE]
    );
}

#[tokio::test(start_paused = true)]
async fn work_that_finishes_within_the_grace_is_not_requeued() {
    let (message, calls) = message();
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);

    let outcome = supervise(
        async { tokio::time::sleep(DRAIN_GRACE / 2).await },
        &message,
        &stop,
    )
    .await;

    assert_eq!(outcome, Supervised::Finished(()));
    assert!(calls.visibility_calls().is_empty());
    assert!(calls.requeue_sends().is_empty());
    assert!(calls.original_deletes().is_empty());
}

#[tokio::test(start_paused = true)]
async fn messages_received_after_stop_finish_or_requeue_on_the_shared_drain_deadline() {
    let started = tokio::time::Instant::now();
    let stop = stop_after(Duration::from_secs(1));

    // Simulate an in-flight ReceiveMessage that answers 1.5 s after SIGTERM.
    let received = await_receive(
        async {
            tokio::time::sleep(Duration::from_millis(2500)).await;
            vec!["fast", "slow"]
        },
        &stop,
    )
    .await;
    assert_eq!(received, Receive::Answered(vec!["fast", "slow"]));
    assert_eq!(started.elapsed(), Duration::from_millis(2500));

    let (fast_msg, fast_calls) = message();
    let (slow_msg, slow_calls) = message();

    let (fast_outcome, slow_outcome) = tokio::join!(
        supervise(
            async {
                tokio::time::sleep(Duration::from_millis(50)).await;
                "indexed"
            },
            &fast_msg,
            &stop,
        ),
        supervise(std::future::pending::<&str>(), &slow_msg, &stop),
    );

    assert_eq!(fast_outcome, Supervised::Finished("indexed"));
    assert!(fast_calls.visibility_calls().is_empty());
    assert!(fast_calls.requeue_sends().is_empty());

    assert_eq!(slow_outcome, Supervised::Requeued);
    assert!(slow_calls.visibility_calls().is_empty());
    // Shared deadline is 1 s (stop) + DRAIN_GRACE (5 s) = 6 s from start,
    // which is 3.5 s after the receive answered at 2.5 s (not 2.5 s + 5 s).
    assert_eq!(started.elapsed(), Duration::from_secs(1) + DRAIN_GRACE);
    assert_eq!(
        slow_calls.requeue_sends(),
        [(
            Duration::from_secs(1) + DRAIN_GRACE - Duration::from_millis(2500),
            STOP_REQUEUE_DELAY_SECONDS,
            1
        )]
    );
    assert_eq!(slow_calls.original_deletes().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn messages_arriving_after_drain_grace_requeue_without_starting_work() {
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);
    tokio::time::sleep(DRAIN_GRACE + Duration::from_millis(100)).await;

    let work_polled = Arc::new(AtomicUsize::new(0));
    let work_polled_clone = Arc::clone(&work_polled);
    let (message, calls) = message();

    let outcome = supervise(
        async move {
            work_polled_clone.fetch_add(1, Ordering::SeqCst);
            "should-not-run"
        },
        &message,
        &stop,
    )
    .await;

    assert_eq!(outcome, Supervised::Requeued);
    assert_eq!(work_polled.load(Ordering::SeqCst), 0);
    assert!(calls.visibility_calls().is_empty());
    assert_eq!(
        calls.requeue_sends(),
        [(Duration::ZERO, STOP_REQUEUE_DELAY_SECONDS, 1)]
    );
    assert_eq!(calls.original_deletes(), [Duration::ZERO]);
}

#[tokio::test(start_paused = true)]
async fn interrupted_message_at_requeue_limit_is_left_to_visibility_timeout() {
    let (message, calls) = message_with(MAX_SHUTDOWN_REQUEUES, false);
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);

    let outcome = supervise(std::future::pending::<()>(), &message, &stop).await;

    assert_eq!(outcome, Supervised::Abandoned);
    assert!(
        calls.requeue_sends().is_empty(),
        "must stop requeuing once MAX_SHUTDOWN_REQUEUES is reached"
    );
    assert!(calls.original_deletes().is_empty());
    assert!(
        calls.visibility_calls().is_empty(),
        "must leave visibility untouched instead of setting it to 0"
    );
}

#[tokio::test(start_paused = true)]
async fn failed_requeue_send_never_deletes_original_or_sets_visibility_zero() {
    let (message, calls) = message_with(1, true);
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);

    let outcome = supervise(std::future::pending::<()>(), &message, &stop).await;

    assert_eq!(outcome, Supervised::Abandoned);
    assert_eq!(
        calls.requeue_sends(),
        [(DRAIN_GRACE, STOP_REQUEUE_DELAY_SECONDS, 2)]
    );
    assert!(
        calls.original_deletes().is_empty(),
        "must never delete original when replacement send failed"
    );
    assert!(
        calls.visibility_calls().is_empty(),
        "a failed requeue must never fall back to visibility 0"
    );
}

#[tokio::test(start_paused = true)]
async fn delete_after_fast_send_gets_full_remaining_requeue_budget() {
    let calls = RecordedLease::default();
    let msg = FakeMessage {
        id: "msg-slow-delete",
        started: tokio::time::Instant::now(),
        requeues_so_far: 0,
        send_delay: Duration::from_millis(100),
        // Longer than STOP_REQUEUE_DELETE_RESERVE (1 s) but inside the
        // 2.9 s remaining of STOP_REQUEUE_TIMEOUT (3 s).
        delete_delay: Duration::from_secs(2),
        fail_send: false,
        fail_delete: false,
        calls: calls.clone(),
    };
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);
    let started = tokio::time::Instant::now();

    let outcome = supervise(std::future::pending::<()>(), &msg, &stop).await;

    assert_eq!(outcome, Supervised::Requeued);
    assert_eq!(started.elapsed(), DRAIN_GRACE + Duration::from_millis(2100));
    assert_eq!(calls.requeue_sends().len(), 1);
    assert_eq!(calls.original_deletes().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn stalled_delete_after_successful_send_stays_bounded_and_still_reports_requeued() {
    let calls = RecordedLease::default();
    let msg = FakeMessage {
        id: "msg-stalled-delete",
        started: tokio::time::Instant::now(),
        requeues_so_far: 0,
        send_delay: Duration::from_millis(1900),
        delete_delay: Duration::from_secs(600),
        fail_send: false,
        fail_delete: false,
        calls: calls.clone(),
    };
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);
    let started = tokio::time::Instant::now();

    let outcome = supervise(std::future::pending::<()>(), &msg, &stop).await;

    assert_eq!(outcome, Supervised::Requeued);
    assert_eq!(started.elapsed(), DRAIN_GRACE + STOP_REQUEUE_TIMEOUT);
    assert_eq!(calls.requeue_sends().len(), 1);
    assert_eq!(calls.original_deletes().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn failed_delete_after_successful_send_still_reports_requeued() {
    let calls = RecordedLease::default();
    let msg = FakeMessage {
        id: "msg-failed-delete",
        started: tokio::time::Instant::now(),
        requeues_so_far: 0,
        send_delay: Duration::ZERO,
        delete_delay: Duration::ZERO,
        fail_send: false,
        fail_delete: true,
        calls: calls.clone(),
    };
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);

    let outcome = supervise(std::future::pending::<()>(), &msg, &stop).await;

    assert_eq!(outcome, Supervised::Requeued);
    assert_eq!(calls.requeue_sends().len(), 1);
    assert_eq!(calls.original_deletes().len(), 1);
    assert!(calls.visibility_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_stalled_requeue_send_does_not_hold_a_stop_up() {
    let calls = RecordedLease::default();
    let msg = FakeMessage {
        id: "msg-stalled-send",
        started: tokio::time::Instant::now(),
        requeues_so_far: 0,
        send_delay: Duration::from_secs(600),
        delete_delay: Duration::ZERO,
        fail_send: false,
        fail_delete: false,
        calls: calls.clone(),
    };
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);
    let started = tokio::time::Instant::now();

    let outcome = supervise(std::future::pending::<()>(), &msg, &stop).await;

    assert_eq!(outcome, Supervised::Abandoned);
    assert_eq!(started.elapsed(), DRAIN_GRACE + STOP_REQUEUE_SEND_TIMEOUT);
    assert!(calls.original_deletes().is_empty());
}

#[tokio::test(start_paused = true)]
async fn work_past_the_processing_timeout_is_abandoned() {
    let (message, calls) = message();

    let outcome = supervise(
        std::future::pending::<()>(),
        &message,
        &StopDeadline::new(CancellationToken::new()),
    )
    .await;

    assert_eq!(outcome, Supervised::TimedOut);
    assert!(
        calls.requeue_sends().is_empty(),
        "processing timeouts must not requeue"
    );
}

/// Records each call like [`FakeMessage`], but never answers a heartbeat;
/// a stop requeue answers at once.
struct StalledHeartbeat(FakeMessage);

impl MessageLease for StalledHeartbeat {
    fn message_id(&self) -> &str {
        self.0.message_id()
    }

    fn hide_for(&self, seconds: i32) -> impl Future<Output = anyhow::Result<()>> + Send {
        let _record = self.0.hide_for(seconds);
        async move {
            std::future::pending::<()>().await;
            Ok(())
        }
    }

    fn shutdown_requeues(&self) -> u32 {
        self.0.shutdown_requeues()
    }

    fn send_requeue(
        &self,
        delay_seconds: i32,
        next_requeue_count: u32,
    ) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.0.send_requeue(delay_seconds, next_requeue_count)
    }

    fn delete_original(&self) -> impl Future<Output = anyhow::Result<()>> + Send {
        self.0.delete_original()
    }
}

#[tokio::test(start_paused = true)]
async fn a_stop_during_a_stalled_heartbeat_requeues_the_message_on_time() {
    let (message, calls) = message();
    let stop = stop_after(Duration::from_secs(31));

    let outcome = supervise(
        std::future::pending::<()>(),
        &StalledHeartbeat(message),
        &stop,
    )
    .await;

    assert_eq!(outcome, Supervised::Requeued);
    assert_eq!(
        calls.visibility_calls(),
        [(VISIBILITY_HEARTBEAT, VISIBILITY_EXTENSION_SECONDS)]
    );
    assert_eq!(
        calls.requeue_sends(),
        [(
            Duration::from_secs(31) + DRAIN_GRACE,
            STOP_REQUEUE_DELAY_SECONDS,
            1
        )]
    );
}

#[tokio::test(start_paused = true)]
async fn work_that_finishes_during_a_stalled_heartbeat_returns_at_once() {
    let (message, _) = message();
    let started = tokio::time::Instant::now();

    let outcome = supervise(
        async { tokio::time::sleep(Duration::from_secs(31)).await },
        &StalledHeartbeat(message),
        &StopDeadline::new(CancellationToken::new()),
    )
    .await;

    assert_eq!(outcome, Supervised::Finished(()));
    assert_eq!(started.elapsed(), Duration::from_secs(31));
}

#[tokio::test(start_paused = true)]
async fn a_batch_requeued_at_a_stop_runs_concurrently() {
    let token = CancellationToken::new();
    token.cancel();
    let stop = StopDeadline::new(token);
    tokio::time::sleep(DRAIN_GRACE).await;
    let started = tokio::time::Instant::now();

    let admitted: Vec<_> = (0..10)
        .map(|_| {
            let calls = RecordedLease::default();
            (
                FakeMessage {
                    id: "slow-requeue",
                    started,
                    requeues_so_far: 0,
                    send_delay: Duration::from_secs(1),
                    delete_delay: Duration::from_secs(1),
                    fail_send: false,
                    fail_delete: false,
                    calls,
                },
                (),
            )
        })
        .collect();

    let outcomes = run_batch(admitted, |msg| {
        let stop = stop.clone();
        async move { supervise(std::future::pending::<()>(), &msg, &stop).await }
    })
    .await;

    assert_eq!(outcomes.len(), 10);
    assert!(outcomes.iter().all(|o| *o == Supervised::Requeued));
    assert_eq!(started.elapsed(), Duration::from_secs(2));
}

#[tokio::test(start_paused = true)]
async fn a_receive_unanswered_after_a_stop_is_given_up_inside_the_stop_timeout() {
    let stop = stop_after(Duration::from_secs(1));
    let started = tokio::time::Instant::now();

    let received = await_receive(std::future::pending::<()>(), &stop).await;

    assert_eq!(received, Receive::Stopped);
    assert_eq!(
        started.elapsed(),
        Duration::from_secs(1) + STOPPED_RECEIVE_GRACE
    );
}

#[tokio::test(start_paused = true)]
async fn a_receive_answered_soon_after_a_stop_keeps_what_it_brought() {
    let stop = stop_after(Duration::from_secs(1));

    let received = await_receive(
        async {
            tokio::time::sleep(Duration::from_secs(3)).await;
            "messages"
        },
        &stop,
    )
    .await;

    assert_eq!(received, Receive::Answered("messages"));
}

#[tokio::test(start_paused = true)]
async fn a_receive_without_a_stop_runs_to_its_deadline() {
    let started = tokio::time::Instant::now();

    let received = await_receive(
        std::future::pending::<()>(),
        &StopDeadline::new(CancellationToken::new()),
    )
    .await;

    assert_eq!(received, Receive::TimedOut);
    assert_eq!(started.elapsed(), ADMITTED_RECEIVE_DEADLINE);
}

#[tokio::test(start_paused = true)]
async fn no_heartbeat_is_sent_after_a_stop() {
    let (message, calls) = message();
    let stop = stop_after(Duration::from_secs(28));

    let outcome = supervise(
        async { tokio::time::sleep(Duration::from_secs(32)).await },
        &message,
        &stop,
    )
    .await;

    assert_eq!(outcome, Supervised::Finished(()));
    assert!(
        calls.visibility_calls().is_empty(),
        "no heartbeat should start after stop: {:?}",
        calls.visibility_calls()
    );
}

#[test]
fn shutdown_requeues_reads_the_message_attribute() {
    assert_eq!(shutdown_requeues(&Message::builder().build()), 0);

    let with_count = Message::builder()
        .message_attributes(
            SHUTDOWN_REQUEUE_ATTRIBUTE,
            MessageAttributeValue::builder()
                .data_type("Number")
                .string_value("2")
                .build()
                .unwrap(),
        )
        .build();
    assert_eq!(shutdown_requeues(&with_count), 2);

    let invalid = Message::builder()
        .message_attributes(
            SHUTDOWN_REQUEUE_ATTRIBUTE,
            MessageAttributeValue::builder()
                .data_type("String")
                .string_value("not-a-number")
                .build()
                .unwrap(),
        )
        .build();
    assert_eq!(shutdown_requeues(&invalid), 0);
}

#[test]
fn requeue_message_attributes_caps_at_sqs_limit_and_sets_counter() {
    let empty = requeue_message_attributes(None, 1).unwrap();
    assert_eq!(empty.len(), 1);
    assert_eq!(empty[SHUTDOWN_REQUEUE_ATTRIBUTE].string_value(), Some("1"));

    let mut full = HashMap::new();
    for i in 0..SQS_MAX_MESSAGE_ATTRIBUTES {
        full.insert(
            format!("attr_{i:02}"),
            MessageAttributeValue::builder()
                .data_type("String")
                .string_value("v")
                .build()
                .unwrap(),
        );
    }
    let capped = requeue_message_attributes(Some(&full), 2).unwrap();
    assert_eq!(capped.len(), SQS_MAX_MESSAGE_ATTRIBUTES);
    assert_eq!(capped[SHUTDOWN_REQUEUE_ATTRIBUTE].string_value(), Some("2"));
    assert!(!capped.contains_key("attr_00"));
    assert!(capped.contains_key("attr_09"));
}

#[tokio::test(start_paused = true)]
async fn run_batch_finishes_fast_messages_and_requeues_slow_ones_at_stop() {
    let stop = stop_after(Duration::from_secs(1));
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let admitted = vec![
        (Message::builder().message_id("fast-1").build(), ()),
        (Message::builder().message_id("slow-1").build(), ()),
        (Message::builder().message_id("capped-1").build(), ()),
    ];

    let slow_calls = RecordedLease::default();
    let capped_calls = RecordedLease::default();

    let results = run_batch(admitted, |msg| {
        let stop = stop.clone();
        let slow_calls = slow_calls.clone();
        let capped_calls = capped_calls.clone();
        async move {
            let id = msg.message_id.as_deref().unwrap_or_default().to_owned();
            let outcome = match id.as_str() {
                "fast-1" => {
                    let (lease, _) = message();
                    supervise(
                        async {
                            tokio::time::sleep(Duration::from_millis(20)).await;
                            Ok(())
                        },
                        &lease,
                        &stop,
                    )
                    .await
                }
                "slow-1" => {
                    let lease = FakeMessage {
                        id: "slow-1",
                        started: tokio::time::Instant::now(),
                        requeues_so_far: 0,
                        send_delay: Duration::ZERO,
                        delete_delay: Duration::ZERO,
                        fail_send: false,
                        fail_delete: false,
                        calls: slow_calls,
                    };
                    supervise(std::future::pending::<anyhow::Result<()>>(), &lease, &stop).await
                }
                _ => {
                    let lease = FakeMessage {
                        id: "capped-1",
                        started: tokio::time::Instant::now(),
                        requeues_so_far: MAX_SHUTDOWN_REQUEUES,
                        send_delay: Duration::ZERO,
                        delete_delay: Duration::ZERO,
                        fail_send: false,
                        fail_delete: false,
                        calls: capped_calls,
                    };
                    supervise(std::future::pending::<anyhow::Result<()>>(), &lease, &stop).await
                }
            };
            (id, outcome)
        }
    })
    .await;

    assert_eq!(results.len(), 3);
    assert!(
        results
            .iter()
            .any(|(id, outcome)| id == "fast-1" && matches!(outcome, Supervised::Finished(Ok(()))))
    );
    assert!(
        results
            .iter()
            .any(|(id, outcome)| id == "slow-1" && matches!(outcome, Supervised::Requeued))
    );
    assert!(
        results
            .iter()
            .any(|(id, outcome)| id == "capped-1" && matches!(outcome, Supervised::Abandoned))
    );
    assert!(slow_calls.visibility_calls().is_empty());
    assert_eq!(slow_calls.requeue_sends().len(), 1);
    assert_eq!(slow_calls.original_deletes().len(), 1);
    assert!(capped_calls.visibility_calls().is_empty());
    assert!(capped_calls.requeue_sends().is_empty());
}
