//! Cancelling a reviewed write settles it in the cancel itself: its rows go
//! back to staged, parked ones too, and its session hears once that it was
//! cancelled, whatever the write's job does or whether it ever started.

use super::*;
use {
    agent_session_core::notifications::NotificationFuture,
    agent_session_core::notifications::NotificationWriter,
    agent_session_core::notifications::PendingNotification,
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

impl Sessions {
    /// How each review settled, in order.
    fn settled(&self) -> Vec<ImportOutcome> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|produced| match &produced.notification.event {
                NotificationEvent::ReviewSettled {
                    settlement: ReviewSettlement::Import { import },
                    ..
                } => Some(import.outcome),
                _ => None,
            })
            .collect()
    }
}

/// A HubSpot import service for `owner` whose ledger tells `sessions`, with
/// its plan presented in a review. Returns the service and the review.
async fn presented(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
    crm: &Arc<Crm>,
    sessions: &Arc<Sessions>,
    tracker: &TaskTracker,
) -> (Service, Uuid) {
    let service = ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()).with_session_notifications(Arc::clone(sessions) as _),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(CancellationToken::new(), tracker.clone())
    .with_hubspot(Arc::new(Reader(portal(
        owner.as_ref().trim_start_matches("macro|"),
    ))))
    .with_crm_writer(crm.clone());
    let planned = service
        .prepare_workspace_import(owner, ImportSource::Hubspot, None, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(pool, &service, owner).await;
    (service, review)
}

/// The review's rows approved and claimed for a write whose job has not
/// started: the run is writing, nobody holds its lease.
async fn approved(repo: &PgImportRepo, owner: &MacroUserIdStr<'static>, review: Uuid) {
    repo.transition_run(
        owner,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    let rows: Vec<Uuid> = repo
        .list(owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .filter(|row| row.status == ImportStatus::Staged && row.review_id == Some(review))
        .map(|row| row.id)
        .collect();
    assert!(!rows.is_empty());
    repo.claim_importing(owner, &rows, &rows, None)
        .await
        .unwrap();
}

/// The owner's rows still importing, and their run's status, as the ledger
/// has them: read straight from it, since a report's read cleans up.
async fn ledger(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> (i64, String) {
    let importing = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM import_entity
           WHERE user_id = $1 AND source = 'hubspot' AND status = 'importing'"#,
        owner.as_ref()
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let run = sqlx::query_scalar!(
        r#"SELECT status::text AS "status!" FROM import_run WHERE user_id = $1 AND source = 'hubspot'"#,
        owner.as_ref()
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (importing, run)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_cancelled_mid_write_is_settled_by_the_cancel(pool: PgPool) {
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
    let (service, review) = presented(&pool, &owner, &crm, &sessions, &tracker).await;
    service
        .start_workspace_write(
            &owner,
            ImportSource::Hubspot,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    // The write holds its lease and is in the middle of CRM, past its last
    // look at the run, when the owner cancels it.
    paused.0.notified().await;
    assert!(
        service
            .cancel_workspace_import(&owner, ImportSource::Hubspot)
            .await
            .unwrap()
    );

    // Settled before the write's job runs again.
    assert_eq!(
        ledger(&pool, &owner).await,
        (0, "dismissed".to_owned()),
        "the rows went back to staged"
    );
    assert_eq!(sessions.settled(), [ImportOutcome::Cancelled]);

    paused.1.notify_one();
    tracker.close();
    tracker.wait().await;

    // The job, fenced out, leaves the cancelled write as it was.
    assert_eq!(ledger(&pool, &owner).await, (0, "dismissed".to_owned()));
    assert_eq!(
        sessions.settled(),
        [ImportOutcome::Cancelled],
        "settled once, as cancelled"
    );
    let acme = PgImportRepo::new(pool.clone())
        .get(&owner, row_id(&pool, &owner, "company:10").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(acme.status, ImportStatus::Staged, "{acme:?}");
    assert_eq!(acme.last_error.as_deref(), Some("Cancelled"));
    let report = service
        .workspace_import_report(&owner, ImportSource::Hubspot)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Dismissed), "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_cancelled_before_its_job_starts_is_settled_once(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-cancelled-early", team).await;
    let crm = crm_for(team, &[&owner]);
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let (service, review) = presented(&pool, &owner, &crm, &sessions, &tracker).await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    // Approval committed its claims; the cancel lands before the job takes
    // the run.
    approved(&repo, &owner, review).await;

    assert!(
        service
            .cancel_workspace_import(&owner, ImportSource::Hubspot)
            .await
            .unwrap()
    );

    assert_eq!(ledger(&pool, &owner).await, (0, "dismissed".to_owned()));
    assert_eq!(sessions.settled(), [ImportOutcome::Cancelled]);
    // The job that would have written it finds no run to take.
    let taken = repo
        .take_run(
            &owner,
            Uuid::now_v7(),
            LEASE,
            &NotionJob::Write { review_id: review },
        )
        .await
        .unwrap();
    assert_eq!(taken, None);
    assert_eq!(sessions.settled(), [ImportOutcome::Cancelled]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_cancelled_write_releases_a_row_parked_on_a_live_teammate(pool: PgPool) {
    let team = Uuid::now_v7();
    let mate = teammate(&pool, "hubspot-cancel-holder", team).await;
    let owner = teammate(&pool, "hubspot-cancel-parked", team).await;
    let crm = crm_for(team, &[&mate, &owner]);
    // A teammate is writing Acme in a live process...
    let theirs = plan(
        &pool,
        portal("hubspot-cancel-parked@example.com"),
        crm.clone(),
        &mate,
    )
    .await;
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    repo.transition_run(
        &mate,
        ImportSource::Hubspot,
        &[RunStatus::Ready],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &mate,
        Uuid::now_v7(),
        LEASE,
        &NotionJob::Write {
            review_id: theirs.review,
        },
    )
    .await
    .unwrap()
    .unwrap();
    let holder = row_id(&pool, &mate, "company:10").await;
    repo.claim_importing(&mate, &[holder], &[holder], Some(team))
        .await
        .unwrap();
    // ...and the owner's write of it is parked on the teammate's.
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let (service, review) = presented(&pool, &owner, &crm, &sessions, &tracker).await;
    approved(&repo, &owner, review).await;
    let parked = row_id(&pool, &owner, "company:10").await;
    assert!(repo.wait_on(&owner, parked, holder).await.unwrap());

    assert!(
        service
            .cancel_workspace_import(&owner, ImportSource::Hubspot)
            .await
            .unwrap()
    );

    let row = repo.get(&owner, parked).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    assert_eq!(row.waiting_on, None);
    assert_eq!(row.last_error.as_deref(), Some("Cancelled"));
    assert_eq!(ledger(&pool, &owner).await, (0, "dismissed".to_owned()));
    let theirs = repo.get(&mate, holder).await.unwrap().unwrap();
    assert_eq!(
        theirs.status,
        ImportStatus::Importing,
        "the teammate writes on"
    );
    assert_eq!(sessions.settled(), [ImportOutcome::Cancelled]);
}
