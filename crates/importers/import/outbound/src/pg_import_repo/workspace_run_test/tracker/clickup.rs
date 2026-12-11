//! ClickUp plans through the tracker engine: behind its rollout flag, with
//! its own ledger kinds, and tasks dated as they were in ClickUp.
use super::*;
use import_core::ports::{ImportRollout, SourceDates};
use import_tracker_core::model::{IssueDates, TrackerError};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Counts inventory reads; it never answers, since no test may reach it
/// while ClickUp is not rolled out.
#[derive(Default)]
struct CountedReads(AtomicUsize);
#[async_trait::async_trait]
impl import_tracker_core::model::TrackerConnections for CountedReads {
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
        _: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> std::result::Result<Inventory, TrackerError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(TrackerError::NotConnected)
    }
}

pub(super) struct EveryoneOn;
#[async_trait::async_trait]
impl ImportRollout for EveryoneOn {
    async fn enabled_for(&self, _: &MacroUserIdStr<'static>, _: ImportSource) -> bool {
        true
    }
}

fn workspace() -> Inventory {
    let group = |id: &str, kind: GroupKind, parent: Option<&str>| Group {
        id: ObjectId::parse(id).unwrap(),
        title: id.into(),
        kind,
        parent: parent.map(|parent| ObjectId::parse(parent).unwrap()),
        url: None,
        description: None,
    };
    let created = Utc.with_ymd_and_hms(2024, 3, 1, 9, 0, 0).unwrap();
    let updated = Utc.with_ymd_and_hms(2024, 4, 2, 10, 30, 0).unwrap();
    let task = |id: &str, parent: Option<&str>| Issue {
        id: ObjectId::parse(id).unwrap(),
        identifier: id.into(),
        title: format!("Task {id}"),
        description: "Body".into(),
        status: "complete".into(),
        status_category: "closed".into(),
        issue_type: None,
        priority: Some("normal".into()),
        assignee_email: None,
        due_date: None,
        labels: Vec::new(),
        estimate: None,
        parent: parent.map(|parent| ObjectId::parse(parent).unwrap()),
        group: Some(ObjectId::parse("list:4").unwrap()),
        team: None,
        cycle: None,
        url: format!("https://app.clickup.com/t/{id}"),
        comments: Vec::new(),
        dates: Some(IssueDates { created, updated }),
        due_at: None,
    };
    Inventory {
        groups: vec![
            group("workspace:1", GroupKind::Workspace, None),
            group("space:2", GroupKind::Space, Some("workspace:1")),
            group("folder:3", GroupKind::Folder, Some("space:2")),
            group("list:4", GroupKind::List, Some("folder:3")),
        ],
        issues: vec![task("t2", Some("t1")), task("t1", None)],
        ..Inventory::default()
    }
}

/// While ClickUp is not rolled out to the user, a plan is refused before a
/// run starts, and a run adopted after the flag went off reads nothing.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_clickup_plan_waits_on_its_rollout(pool: PgPool) {
    let owner = user("clickup-rollout");
    let reads = Arc::new(CountedReads::default());
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_clickup(reads.clone());

    let refused = service
        .prepare_workspace_import(
            &owner,
            ImportSource::Clickup,
            Some(NotionSharing::Personal),
            std::time::Duration::ZERO,
        )
        .await;
    assert!(
        matches!(
            refused,
            Err(ImportError::NotRolledOut(ImportSource::Clickup))
        ),
        "{refused:?}"
    );
    assert!(
        PgImportRepo::new(pool.clone())
            .list_runs(&owner)
            .await
            .unwrap()
            .is_empty()
    );

    let adopted = service
        .scoped(ImportSource::Clickup)
        .plan_tracker(
            &owner,
            NotionSharing::Personal,
            &JobControl::new(
                CancellationToken::new(),
                import_core::ports::RunLease {
                    owner: Uuid::nil(),
                    epoch: 0,
                    review: None,
                    attempt: uuid::Uuid::nil(),
                },
            ),
        )
        .await;
    assert!(
        matches!(
            adopted,
            Err(ImportError::NotRolledOut(ImportSource::Clickup))
        ),
        "{adopted:?}"
    );
    assert_eq!(reads.0.load(Ordering::SeqCst), 0);
}

/// With the rollout on the plan reads ClickUp; a Workspace, Space, Folder
/// and List stage under their own kinds, parents before children, and a
/// subtask after its parent.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rolled_out_clickup_plan_reads_the_workspace(pool: PgPool) {
    let owner = user("clickup-rolled-out");
    let reads = Arc::new(CountedReads::default());
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_clickup(reads.clone())
    .with_import_rollout(Arc::new(EveryoneOn))
    .scoped(ImportSource::Clickup);
    let read = service
        .plan_tracker(
            &owner,
            NotionSharing::Personal,
            &JobControl::new(
                CancellationToken::new(),
                import_core::ports::RunLease {
                    owner: Uuid::nil(),
                    epoch: 0,
                    review: None,
                    attempt: uuid::Uuid::nil(),
                },
            ),
        )
        .await;
    assert!(
        matches!(read, Err(ImportError::Tracker(TrackerError::NotConnected))),
        "{read:?}"
    );
    assert_eq!(reads.0.load(Ordering::SeqCst), 1);

    let rows = tracker_plan::rows(
        ImportSource::Clickup,
        &workspace(),
        NotionSharing::Personal,
        false,
    )
    .unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| (row.foreign_id.as_str(), row.kind))
            .collect::<Vec<_>>(),
        [
            ("group:workspace:1", ImportKind::ClickupWorkspace),
            ("group:space:2", ImportKind::ClickupSpace),
            ("group:folder:3", ImportKind::ClickupFolder),
            ("group:list:4", ImportKind::ClickupList),
            ("t1", ImportKind::ClickupTask),
            ("t2", ImportKind::ClickupTask),
        ]
    );
    assert_eq!(rows[5].parent_foreign_id.as_deref(), Some("t1"));
    // The ledger's checks take every ClickUp kind.
    let staged = PgImportRepo::new(pool.clone())
        .replace_plan(&owner, ImportSource::Clickup, &rows)
        .await
        .unwrap();
    assert_eq!(staged.len(), 6);
}

/// An approved ClickUp write creates its tasks dated as they were in
/// ClickUp, with a closed status as Completed.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_clickup_write_dates_tasks_from_clickup(pool: PgPool) {
    let owner = teammate(&pool, "clickup-write", Uuid::now_v7()).await;
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .with_import_rollout(Arc::new(EveryoneOn))
    .scoped(ImportSource::Clickup);
    let rows = tracker_plan::rows(
        ImportSource::Clickup,
        &workspace(),
        NotionSharing::Personal,
        true,
    )
    .unwrap();
    let rows = tracker_plan::decide(&rows, &HashMap::new(), NotionSharing::Personal, true).unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, ImportSource::Clickup).await;
    PgImportRepo::new(pool.clone())
        .finish_run(&owner, ImportSource::Clickup, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_workspace_write(
            &owner,
            ImportSource::Clickup,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    let report = service
        .workspace_import_report(&owner, ImportSource::Clickup)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert_eq!(report.imported, 6);
    assert_eq!(service.creator().tracker_projects.lock().unwrap().len(), 4);
    let dates = service.creator().task_dates.lock().unwrap().clone();
    assert_eq!(dates.len(), 2);
    for (_, dated) in dates {
        assert_eq!(
            dated,
            Some(SourceDates {
                created: Utc.with_ymd_and_hms(2024, 3, 1, 9, 0, 0).unwrap(),
                last_edited: Utc.with_ymd_and_hms(2024, 4, 2, 10, 30, 0).unwrap(),
            })
        );
    }
    assert_eq!(
        tracker_values::properties(&workspace().issues[0])
            .status
            .as_deref(),
        Some("Completed")
    );
}

/// The rollout flag is a write kill switch: with it off, approving a ready
/// ClickUp plan writes nothing, and neither does a write resumed or adopted.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_clickup_write_waits_on_its_rollout(pool: PgPool) {
    let owner = teammate(&pool, "clickup-write-off", Uuid::now_v7()).await;
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .scoped(ImportSource::Clickup);
    let rows = tracker_plan::rows(
        ImportSource::Clickup,
        &workspace(),
        NotionSharing::Personal,
        true,
    )
    .unwrap();
    let rows = tracker_plan::decide(&rows, &HashMap::new(), NotionSharing::Personal, true).unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, ImportSource::Clickup).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.finish_run(&owner, ImportSource::Clickup, RunStatus::Ready, None)
        .await
        .unwrap();

    let approved = service
        .start_workspace_write(
            &owner,
            ImportSource::Clickup,
            review,
            NotionWriteChoices::default(),
        )
        .await;
    assert!(
        matches!(
            approved,
            Err(ImportError::NotRolledOut(ImportSource::Clickup))
        ),
        "{approved:?}"
    );
    let resumed = service
        .write_tracker(
            &owner,
            review,
            &JobControl::new(
                CancellationToken::new(),
                import_core::ports::RunLease {
                    owner: Uuid::nil(),
                    epoch: 0,
                    review: None,
                    attempt: uuid::Uuid::nil(),
                },
            ),
        )
        .await;
    assert!(
        matches!(
            resumed,
            Err(ImportError::NotRolledOut(ImportSource::Clickup))
        ),
        "{resumed:?}"
    );
    assert!(service.creator().tracker_tasks.lock().unwrap().is_empty());
    assert!(
        service
            .creator()
            .tracker_projects
            .lock()
            .unwrap()
            .is_empty()
    );
    let runs = repo.list_runs(&owner).await.unwrap();
    assert_eq!(
        runs[0].status,
        RunStatus::Ready,
        "the plan is left as it was"
    );
}
