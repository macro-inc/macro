use super::*;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

#[tokio::test]
async fn disabled_startup_launches_neither_consumer_nor_worker() {
    let lifecycle = ServiceLifecycle::default();
    start_event_tasks(
        false,
        &lifecycle,
        || async { panic!("disabled consumer was polled") },
        async { panic!("disabled worker was polled") },
    );
    assert!(lifecycle.consumers.is_empty());
    assert!(lifecycle.workers.is_empty());
    lifecycle.stop();
    lifecycle.drain().await;
}

#[tokio::test]
async fn enabled_startup_tracks_and_stops_both_background_tasks() {
    let lifecycle = ServiceLifecycle::default();
    let worker_shutdown = lifecycle.stop_workers.clone();
    start_event_tasks(true, &lifecycle, std::future::pending, async move {
        worker_shutdown.cancelled().await
    });
    assert_eq!(lifecycle.consumers.len(), 1);
    assert_eq!(lifecycle.workers.len(), 1);
    lifecycle.stop();
    tokio::time::timeout(Duration::from_secs(1), lifecycle.drain())
        .await
        .unwrap();
    assert!(lifecycle.consumers.is_empty());
    assert!(lifecycle.workers.is_empty());
}

#[tokio::test]
async fn consumer_failure_and_unexpected_exit_restart_from_a_fresh_factory() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let shutdown = CancellationToken::new();
    let calls = Arc::clone(&attempts);
    let stop = shutdown.clone();
    supervise_consumer(
        move || {
            let call = calls.fetch_add(1, Ordering::SeqCst);
            let stop = stop.clone();
            async move {
                match call {
                    0 => Err(rootcause::report!("transient retries exhausted")),
                    1 => Ok(()),
                    _ => {
                        stop.cancel();
                        Ok(())
                    }
                }
            }
        },
        shutdown,
        Duration::ZERO,
    )
    .await;
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn shutdown_interrupts_consumer_restart_backoff() {
    let shutdown = CancellationToken::new();
    let stop = shutdown.clone();
    tokio::time::timeout(
        Duration::from_secs(1),
        supervise_consumer(
            move || {
                stop.cancel();
                async { Err(rootcause::report!("consumer failed")) }
            },
            shutdown,
            Duration::from_secs(60),
        ),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn shutdown_drains_executions() {
    let lifecycle = ServiceLifecycle::default();
    let stop = lifecycle.stop_executions.clone();
    let finished = Arc::new(AtomicUsize::new(0));
    let completed = Arc::clone(&finished);
    lifecycle.executions.spawn(async move {
        stop.cancelled().await;
        completed.fetch_add(1, Ordering::SeqCst);
    });
    let executions = lifecycle.executions.clone();
    SchedulingRuntime {
        router: Router::new(),
        owned_actions: Arc::new(NoOwnedActions),
        lifecycle,
    }
    .shutdown()
    .await;
    assert_eq!(finished.load(Ordering::SeqCst), 1);
    assert!(executions.is_empty());
}

#[tokio::test(start_paused = true)]
async fn one_deadline_bounds_stalled_background_work() {
    let lifecycle = ServiceLifecycle::default();
    let task = lifecycle.executions.spawn(std::future::pending::<()>());
    let consumers = lifecycle.stop_consumers.clone();
    let workers = lifecycle.stop_workers.clone();
    let executions = lifecycle.stop_executions.clone();
    let started = tokio::time::Instant::now();
    SchedulingRuntime {
        router: Router::new(),
        owned_actions: Arc::new(NoOwnedActions),
        lifecycle,
    }
    .shutdown()
    .await;
    assert_eq!(started.elapsed(), SHUTDOWN_TIMEOUT);
    assert!(consumers.is_cancelled());
    assert!(workers.is_cancelled());
    assert!(executions.is_cancelled());
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn a_stalled_sweep_holds_up_no_other() {
    let lifecycle = ServiceLifecycle::default();
    let interval = Duration::from_secs(60);
    spawn_sweep(&lifecycle, interval, std::future::pending::<()>);
    let runs = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&runs);
    spawn_sweep(&lifecycle, interval, move || {
        counted.fetch_add(1, Ordering::SeqCst);
        std::future::ready(())
    });
    tokio::time::sleep(interval * 2 + Duration::from_secs(1)).await;
    // At once, then each minute.
    assert_eq!(runs.load(Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn a_slow_sweep_is_followed_by_a_full_interval() {
    let lifecycle = ServiceLifecycle::default();
    let interval = Duration::from_secs(60);
    let slow = interval * 5 / 2;
    let started = tokio::time::Instant::now();
    let starts = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&starts);
    spawn_sweep(&lifecycle, interval, move || {
        let mut starts = recorded.lock().unwrap();
        starts.push(started.elapsed());
        // Only the first sweep runs past its next two ticks.
        let length = if starts.len() == 1 {
            slow
        } else {
            Duration::ZERO
        };
        tokio::time::sleep(length)
    });
    tokio::time::sleep(interval * 4).await;
    // The missed ticks make one late sweep, not a burst of them.
    assert_eq!(
        *starts.lock().unwrap(),
        [Duration::ZERO, slow, slow + interval]
    );
}

fn docs_router() -> Router {
    mount_router(Router::new().route(
        "/health",
        axum::routing::get(scheduled_action_inbound::axum_router::health),
    ))
}

#[tokio::test]
async fn openapi_is_served_at_gateway_prefix() {
    let app = docs_router();

    for (uri, expected) in [
        ("/scheduled-action/api-doc/openapi.json", StatusCode::OK),
        ("/api-doc/openapi.json", StatusCode::NOT_FOUND),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .method("GET")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), expected, "openapi at {uri}");
    }
}

#[tokio::test]
async fn health_is_served_at_gateway_prefix() {
    let app = docs_router();

    for (uri, expected) in [
        ("/scheduled-action/health", StatusCode::OK),
        ("/health", StatusCode::NOT_FOUND),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .method("GET")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "health at {uri}");
    }
}

/// The suggestions brief names the SDK symbols a session reads in its one
/// documentation call; a renamed symbol would leave the session guessing.
#[test]
fn the_suggestions_brief_names_only_real_sdk_symbols() {
    let missing: Vec<_> = suggestions_core::prompt::SYMBOLS
        .iter()
        .filter(|symbol| agent_code_mode_core::symbol_reference(symbol).is_none())
        .collect();
    assert!(missing.is_empty(), "unknown SDK symbols: {missing:?}");
    let reference = agent_code_mode_core::index_digest(
        suggestions_core::prompt::SYMBOLS,
        suggestions_core::prompt::FIELDS_OF,
    );
    for symbol in suggestions_core::prompt::SYMBOLS {
        assert!(
            reference.contains(&format!("- `{symbol}`:")),
            "{symbol} isn't in the reference"
        );
    }
    for class in suggestions_core::prompt::FIELDS_OF {
        assert!(
            reference.contains(&format!("### {class}\nFields:")),
            "{class}'s fields aren't in the reference"
        );
    }
}

/// A live check's error reaches `routine.unusable_knobs`'s span, so a stored
/// owner that doesn't parse, which carries the raw principal, stays out of it
/// however the lookup wraps it; other errors keep their detail.
#[test]
fn live_check_errors_leave_out_a_stored_owner() {
    let principal = "someone-stored-wrongly";
    let decode = || {
        let Err(error) = model_owner::Owner::from_principal_str(principal) else {
            panic!("{principal} parsed");
        };
        sqlx::Error::Decode(Box::new(error))
    };
    let chat = ai_chat_core::models::ChatErr::Unknown(anyhow::Error::from(decode()));
    for report in [live_check_error(&decode()), live_check_error(&chat)] {
        let text = format!("{report:?} {report}");
        assert!(!text.contains("someone"), "{text}");
        assert!(text.contains("stored owner doesn't parse"), "{text}");
    }
    let timeout = live_check_error(&sqlx::Error::PoolTimedOut);
    assert!(format!("{timeout}").contains("PoolTimedOut"), "{timeout}");
}

/// Shutdown never reaches owner removal.
struct NoOwnedActions;

impl crate::rpc::OwnedActions for NoOwnedActions {
    fn purge(
        &self,
        _: uuid::Uuid,
        _: agent_harness_rpc::api::Owner,
    ) -> futures::future::BoxFuture<'_, anyhow::Result<shared_entity_registry::OwnedPurgeOutcome>>
    {
        unreachable!("shutdown purges nothing")
    }

    fn delete_user(
        &self,
        _: agent_harness_rpc::api::MacroUserIdStr<'static>,
    ) -> futures::future::BoxFuture<'_, anyhow::Result<()>> {
        unreachable!("shutdown deletes nothing")
    }
}
