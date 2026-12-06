use super::retries::{Provider, queue, row, sync};
use super::*;
use crate::domain::mailbox::claim::StreamClaim;
use crate::domain::mailbox::watches::{
    MailboxWatchNotifications, MailboxWatchRepository, WatchHint, WatchNotification,
};
use email_api_client::domain::models::MailboxState;
use sha2::{Digest, Sha256};
use sqlx::Connection;
use sqlx::postgres::{PgConnectOptions, PgConnection, PgPoolOptions};
use std::time::Duration;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_page_commit_behind_a_share_locked_link_fails_fast_then_commits(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    let lease = repo
        .claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();

    // A CRM contact population holds the link this way for its whole transaction.
    let mut population = db.begin().await.unwrap();
    sqlx::query!("SELECT id FROM email_links WHERE id=$1 FOR SHARE", link)
        .fetch_one(&mut *population)
        .await
        .unwrap();

    let blocked = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        repo.commit_page(&lease, &page(), POLL_INTERVALS),
    )
    .await;
    assert!(
        matches!(
            &blocked,
            Ok(Err(MailboxError::Database(DatabaseFailure::Sqlstate(code)))) if code == "55P03"
        ),
        "{blocked:?}"
    );
    let position = sqlx::query_scalar!(
        "SELECT position FROM email_sync_streams WHERE id = $1",
        lease.id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(position, None);
    let queued = sqlx::query_scalar!(
        "SELECT count(*) FROM email_message_reconciliation WHERE link_id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(queued, Some(0));

    population.rollback().await.unwrap();
    repo.commit_page(&lease, &page(), POLL_INTERVALS)
        .await
        .unwrap();
    let position = sqlx::query_scalar!(
        "SELECT position FROM email_sync_streams WHERE id = $1",
        lease.id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(position.as_deref(), Some("opaque-checkpoint"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_whose_ingest_times_out_on_a_lock_is_backed_off_never_abandoned(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    // One claim short of the limit that abandons a message failing on its own.
    queue(&db, link, "busy", 49).await;
    let service = sync(
        &repo,
        Provider::answering(vec![Ok(Some(snapshot(
            link,
            "busy",
            MailboxState::default(),
            "v1",
        )))]),
    );

    // A CRM contact population holds the link this way for its whole transaction.
    let mut population = db.begin().await.unwrap();
    sqlx::query!("SELECT id FROM email_links WHERE id=$1 FOR SHARE", link)
        .fetch_one(&mut *population)
        .await
        .unwrap();
    let reconciled =
        tokio::time::timeout(std::time::Duration::from_secs(10), service.reconcile_once()).await;
    assert!(
        matches!(&reconciled, Ok(Err(error)) if error.is_lock_timeout()),
        "{reconciled:?}"
    );
    population.rollback().await.unwrap();

    let waiting = row(&db, link, "busy").await;
    assert_eq!((waiting.abandoned, waiting.attempts), (false, 49));
    assert!(
        (1799..=1800).contains(&waiting.delay_seconds),
        "it waits the longest backoff, got {}",
        waiting.delay_seconds
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_messages WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

/// Over TLS, a hard close used to shut the stream down, which flushes first,
/// and a flush with nothing left to write waited for the server to speak: on
/// an idle connection, forever. The pool closes a connection hard whenever its
/// ping on release fails.
#[sqlx::test(migrations = false)]
async fn a_hard_close_over_tls_does_not_wait_for_the_server(
    _pool: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut connection = PgConnection::connect_with(&super::tls_front::start(&database).await)
        .await
        .unwrap();
    sqlx::query_scalar!(r#"SELECT 1 AS "one!""#)
        .fetch_one(&mut connection)
        .await
        .unwrap();

    let closed = tokio::time::timeout(Duration::from_secs(2), connection.close_hard()).await;
    assert!(matches!(closed, Ok(Ok(()))), "the close waited: {closed:?}");
}

/// A webhook whose caller hangs up while it waits on the link's row lock
/// leaves its statement to fail at the lock timeout, unread. The pool's ping
/// on release then reads that error and closes the connection hard, and over
/// TLS that close never ended, so the pool lost the connection's slot for good
/// and a pool of one handed out nothing more.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_webhook_cancelled_during_its_lock_wait_gives_its_connection_back(
    pool: PgPoolOptions,
    database: PgConnectOptions,
) {
    let db = pool.connect_with(database.clone()).await.unwrap();
    let (setup, link) = fixture(&db).await;
    sqlx::query!(
        "INSERT INTO email_mailbox_watch_work(link_id) VALUES($1)",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let lease = setup.claim_watch(Uuid::now_v7()).await.unwrap().unwrap();
    let attempt = Uuid::now_v7();
    setup
        .reserve_watch(
            &lease,
            attempt,
            &Sha256::digest(b"secret"),
            chrono::Utc::now() + chrono::Duration::days(3),
        )
        .await
        .unwrap();

    let tls = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(super::tls_front::start(&database).await)
        .await
        .unwrap();
    let before = backend(&tls).await;
    let notifications = MailboxWatchNotifications::new(PgMailboxSync::new(
        tls.clone(),
        crate::domain::models::UserProvider::Outlook,
    ));

    let mut population = db.begin().await.unwrap();
    sqlx::query!("SELECT id FROM email_links WHERE id=$1 FOR SHARE", link)
        .fetch_one(&mut *population)
        .await
        .unwrap();
    let holder = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *population)
        .await
        .unwrap();

    // Hang up once the webhook waits on the link, as its caller did.
    let mut receive = Box::pin(notifications.receive(
        attempt,
        vec![WatchNotification {
            subscription_id: "subscription".to_owned(),
            client_state: "secret".to_owned(),
            hint: WatchHint::Changed,
            message: None,
        }],
    ));
    tokio::select! {
        finished = &mut receive => panic!("the webhook did not wait on the link: {finished:?}"),
        waiting = tokio::time::timeout(Duration::from_secs(4), blocked_by(&db, holder)) => {
            waiting.expect("the webhook waits on the link");
        }
    }
    drop(receive);

    // The statement fails at the 5 s lock timeout, and its connection is
    // closed and replaced by a new one.
    let after = tokio::time::timeout(Duration::from_secs(15), backend(&tls)).await;
    assert!(
        matches!(after, Ok(pid) if pid != before),
        "the pool lost the connection's slot, or handed the old one back: {after:?}"
    );
    population.rollback().await.unwrap();
}

/// Returns once some backend waits on a lock that `holder` holds.
async fn blocked_by(db: &PgPool, holder: i32) {
    while !sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND $1 = ANY(pg_blocking_pids(pid))) AS "waiting!""#,
        holder,
    )
    .fetch_one(db)
    .await
    .unwrap()
    {
        tokio::task::yield_now().await;
    }
}

/// The server process behind the pool's next connection.
async fn backend(pool: &PgPool) -> i32 {
    sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(pool)
        .await
        .unwrap()
}
