//! A reviewed write cancelled while its job holds the run settles once: its
//! session hears that it was cancelled, and the rows it left go back to
//! staged.

use super::*;
use agent_session::domain::notifications::{
    NotificationFuture, NotificationWriter, PendingNotification,
};

/// Every notification the ledger produces, in order.
#[derive(Default)]
struct Sessions(Mutex<Vec<PendingNotification>>);

impl NotificationWriter<sqlx::PgConnection> for Sessions {
    fn produce<'a>(
        &'a self,
        _: &'a mut sqlx::PgConnection,
        notification: &'a PendingNotification,
    ) -> NotificationFuture<'a, ()> {
        self.0.lock().unwrap().push(notification.clone());
        Box::pin(async { Ok(()) })
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_leased_write_cancelled_mid_write_settles_as_cancelled(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-cancelled", team).await;
    let crm = crm_for(team, &[&owner]);
    let paused = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    crm.pauses
        .lock()
        .unwrap()
        .insert("Acme".into(), paused.clone());
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()).with_session_notifications(Arc::clone(&sessions) as _),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(CancellationToken::new(), tracker.clone())
    .with_hubspot(Arc::new(Reader(portal("hubspot-cancelled@example.com"))))
    .with_crm_writer(crm.clone());
    let planned = service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(&pool, &service, &owner).await;
    service
        .start_workspace_write(
            &owner,
            ImportSource::Hubspot,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    // The write holds its lease and is in the middle of CRM when the owner
    // cancels it.
    paused.0.notified().await;
    assert!(
        service
            .cancel_workspace_import(&owner, ImportSource::Hubspot)
            .await
            .unwrap()
    );
    paused.1.notify_one();
    tracker.close();
    tracker.wait().await;

    let settled: Vec<_> = sessions
        .0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|produced| match &produced.notification.event {
            NotificationEvent::ReviewSettled(ReviewSettlement::Import { import }) => {
                Some(import.outcome)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        settled,
        [ImportOutcome::Cancelled],
        "settled once, as cancelled"
    );
    // What the cancelled job left in the ledger, read before a report, whose
    // read would clean up after it.
    let importing = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM import_entity
           WHERE user_id = $1 AND source = 'hubspot' AND status = 'importing'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(importing, 0, "the rows it left went back to staged");
    let run = sqlx::query_scalar!(
        r#"SELECT status::text AS "status!" FROM import_run WHERE user_id = $1 AND source = 'hubspot'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(run, "dismissed");
    let report = service
        .workspace_import_report(&owner, ImportSource::Hubspot)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Dismissed), "{report:?}");
}
