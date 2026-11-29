use std::time::Duration;

use macro_env::Environment;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use super::{ProbeOutcome, connect_options, connection_wait, primary_limits, readonly_limits};

/// Dev DSS runs up to 3 tasks, and a rolling deployment starts a replacement
/// for each before stopping the old one.
const DEV_TASKS_DURING_A_DEPLOYMENT: u32 = 6;

/// Sessions dev DSS may hold on each 8 GiB dev database. The primary ran out
/// of memory at 330-435 sessions across every dev service.
const DEV_SESSION_BUDGET_PER_DATABASE: u32 = 120;

#[test]
fn dev_primary_sessions_stay_bounded_during_a_rolling_deployment() {
    let primary = primary_limits(Environment::Develop);

    assert_eq!((primary.min_connections, primary.max_connections), (2, 20));
    assert!(
        primary.max_connections * DEV_TASKS_DURING_A_DEPLOYMENT <= DEV_SESSION_BUDGET_PER_DATABASE
    );
    assert_eq!(primary.acquire_timeout, Duration::from_secs(30));
}

#[test]
fn dev_reader_limits_are_set_apart_from_the_primary() {
    let readonly = readonly_limits(Environment::Develop);

    assert_eq!(
        (readonly.min_connections, readonly.max_connections),
        (2, 20)
    );
    assert!(
        readonly.max_connections * DEV_TASKS_DURING_A_DEPLOYMENT <= DEV_SESSION_BUDGET_PER_DATABASE
    );
    assert_eq!(readonly.acquire_timeout, Duration::from_secs(30));
}

#[test]
fn production_tasks_keep_ten_to_fifty_connections_per_pool() {
    let primary = primary_limits(Environment::Production);
    let readonly = readonly_limits(Environment::Production);

    assert_eq!((primary.min_connections, primary.max_connections), (10, 50));
    assert_eq!(
        (readonly.min_connections, readonly.max_connections),
        (10, 50)
    );
}

#[test]
fn sessions_carry_the_service_name() {
    let options = connect_options("postgres://user@localhost/macrodb").unwrap();

    assert_eq!(
        options.get_application_name(),
        Some("document_storage_service")
    );
}

#[sqlx::test(migrations = false)]
async fn probe_reports_the_wait_of_a_full_pool_as_a_timeout(
    _pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) {
    let acquire_timeout = Duration::from_secs(2);
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(acquire_timeout)
        .connect_with(connect_options)
        .await
        .unwrap();

    let held = pool.acquire().await.unwrap();
    let (waited, outcome) = connection_wait(&pool).await;

    assert_eq!(outcome, ProbeOutcome::TimedOut);
    assert!(waited >= acquire_timeout);

    drop(held);
    let (_, outcome) = connection_wait(&pool).await;

    assert_eq!(outcome, ProbeOutcome::Acquired);
}

#[sqlx::test(migrations = false)]
async fn probe_leaves_an_idle_connection_in_the_pool(
    _pool_options: PgPoolOptions,
    connect_options: PgConnectOptions,
) {
    let pool = PgPoolOptions::new()
        .min_connections(1)
        .max_connections(1)
        .connect_with(connect_options)
        .await
        .unwrap();
    assert_eq!(pool.num_idle(), 1);

    let (waited, outcome) = connection_wait(&pool).await;

    assert_eq!((waited, outcome), (Duration::ZERO, ProbeOutcome::Acquired));
}
