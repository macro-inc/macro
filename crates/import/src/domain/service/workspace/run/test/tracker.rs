use super::*;
use crate::domain::service::WorkspaceImporter;
use crate::domain::service::tracker_workspace::{plan as tracker_plan, values as tracker_values};
use import_tracker::domain::model::{Group, GroupKind, Inventory, Issue, ObjectId};

fn snapshot() -> Inventory {
    Inventory {
        groups: vec![Group {
            id: ObjectId::parse("project").unwrap(),
            title: "Launch".into(),
            kind: GroupKind::Project,
            parent: None,
            url: None,
            description: None,
        }],
        issues: vec![Issue {
            id: ObjectId::parse("issue").unwrap(),
            identifier: "ENG-1".into(),
            title: "Ship".into(),
            description: "Body".into(),
            status: "Started".into(),
            status_category: "started".into(),
            issue_type: None,
            priority: None,
            assignee_email: None,
            due_date: None,
            due_at: None,
            labels: vec!["bug".into()],
            estimate: None,
            parent: None,
            group: Some(ObjectId::parse("project").unwrap()),
            team: None,
            cycle: None,
            url: "https://linear.app/issue/ENG-1".into(),
            comments: Vec::new(),
        }],
        ..Inventory::default()
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failed_relationships_are_reported_and_retry_reuses_the_created_task(pool: PgPool) {
    let owner = teammate(&pool, "tracker-links", Uuid::now_v7()).await;
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .scoped(ImportSource::Linear);
    service
        .creator
        .reject_tracker_links
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let repo = service.repo.clone();
    let rows =
        tracker_plan::rows(ImportSource::Linear, &snapshot(), NotionSharing::Team, true).unwrap();
    let rows = tracker_plan::decide(
        &rows,
        &std::collections::HashMap::new(),
        NotionSharing::Team,
        true,
    )
    .unwrap();
    repo.start_run(&owner, ImportSource::Linear, &[])
        .await
        .unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, ImportSource::Linear).await;
    repo.finish_run(&owner, ImportSource::Linear, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert_eq!(report.failures.len(), 1);
    assert_eq!(service.creator.tracker_tasks.lock().unwrap().len(), 1);
    let created = service.creator.tracker_tasks.lock().unwrap()[0];
    assert!(service.creator.shares.lock().unwrap().is_empty());
    assert!(
        service
            .creator
            .visibilities
            .lock()
            .unwrap()
            .contains(&(created, crate::domain::ports::ImportVisibility::Shared))
    );
    assert_eq!(
        *service.creator.tracker_events.lock().unwrap(),
        vec![(created, "enrich")]
    );
    let staged = repo
        .list(
            &owner,
            Some(ImportSource::Linear),
            Some(ImportStatus::Staged),
        )
        .await
        .unwrap();
    assert_eq!(tracker_values::target_id(staged[0].id), created);

    // A new reviewed plan retains a partially written row and its stable id.
    service
        .creator
        .reject_tracker_links
        .store(false, std::sync::atomic::Ordering::SeqCst);
    repo.start_run(&owner, ImportSource::Linear, &[RunStatus::Completed])
        .await
        .unwrap();
    let (retry, _) = approved_source(&pool, &owner, &rows, ImportSource::Linear).await;
    repo.finish_run(&owner, ImportSource::Linear, RunStatus::Ready, None)
        .await
        .unwrap();
    let resumed = service
        .clone()
        .with_job_shutdown(CancellationToken::new(), TaskTracker::new());
    resumed
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            retry,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    resumed.jobs.tracker.close();
    resumed.jobs.tracker.wait().await;
    let report = resumed
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert!(report.failures.is_empty());
    assert_eq!(
        service.creator.shares.lock().unwrap().as_slice(),
        [SharedEntity::Document(created)]
    );
    assert_eq!(
        service.creator.tracker_tasks.lock().unwrap().as_slice(),
        [created]
    );
    assert_eq!(
        service.creator.tracker_links.lock().unwrap().as_slice(),
        [created]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn linking_a_teammates_copy_never_rewrites_its_relationships(pool: PgPool) {
    // Asana, like Jira, keeps one team copy through its own team index.
    for (source, issue_kind) in [
        (ImportSource::Jira, ImportKind::JiraIssue),
        (ImportSource::Asana, ImportKind::AsanaTask),
    ] {
        let team = Uuid::now_v7();
        let alice = teammate(&pool, &format!("tracker-alice-{}", source.as_ref()), team).await;
        let bob = teammate(&pool, &format!("tracker-bob-{}", source.as_ref()), team).await;
        let tracker = TaskTracker::new();
        let service = service(
            &pool,
            Writer::default(),
            CancellationToken::new(),
            tracker.clone(),
        )
        .scoped(source);
        let rows = tracker_plan::rows(source, &snapshot(), NotionSharing::Team, true).unwrap();
        let rows = tracker_plan::decide(
            &rows,
            &std::collections::HashMap::new(),
            NotionSharing::Team,
            true,
        )
        .unwrap();
        for owner in [&alice, &bob] {
            service.repo.start_run(owner, source, &[]).await.unwrap();
            let (review, _) = approved_source(&pool, owner, &rows, source).await;
            service
                .repo
                .finish_run(owner, source, RunStatus::Ready, None)
                .await
                .unwrap();
            service
                .start_workspace_write(owner, source, review, NotionWriteChoices::default())
                .await
                .unwrap();
            // Each run uses its own tracker so its completion is a real sync point.
            tracker.close();
            tracker.wait().await;
        }
        assert_eq!(service.creator.tracker_tasks.lock().unwrap().len(), 1);
        assert_eq!(service.creator.tracker_projects.lock().unwrap().len(), 1);
        assert_eq!(service.creator.tracker_links.lock().unwrap().len(), 1);
        let a = service
            .repo
            .list(&alice, Some(source), Some(ImportStatus::Imported))
            .await
            .unwrap();
        let b = service
            .repo
            .list(&bob, Some(source), Some(ImportStatus::Imported))
            .await
            .unwrap();
        let a = a
            .iter()
            .find(|row| row.user_id == alice.as_ref() && row.kind == issue_kind)
            .unwrap();
        let b = b
            .iter()
            .find(|row| row.user_id == bob.as_ref() && row.kind == issue_kind)
            .unwrap();
        assert_eq!(a.entity_id, b.entity_id);
        assert_eq!(b.team_id, None);
    }
}
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failed_projects_keep_child_relationships_retryable(pool: PgPool) {
    let owner = user("tracker-projects");
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .scoped(ImportSource::Linear);
    service
        .creator
        .reject_tracker_projects
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let repo = service.repo.clone();
    let rows = tracker_plan::rows(
        ImportSource::Linear,
        &snapshot(),
        NotionSharing::Personal,
        false,
    )
    .unwrap();
    let rows = tracker_plan::decide(
        &rows,
        &std::collections::HashMap::new(),
        NotionSharing::Personal,
        false,
    )
    .unwrap();
    repo.start_run(&owner, ImportSource::Linear, &[])
        .await
        .unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, ImportSource::Linear).await;
    repo.finish_run(&owner, ImportSource::Linear, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert_eq!(report.failures.len(), 2);
    assert_eq!(service.creator.tracker_tasks.lock().unwrap().len(), 1);
    let created = service.creator.tracker_tasks.lock().unwrap()[0];
    let staged = repo
        .list(
            &owner,
            Some(ImportSource::Linear),
            Some(ImportStatus::Staged),
        )
        .await
        .unwrap();
    let issue = staged
        .iter()
        .find(|row| row.kind == ImportKind::Issue)
        .unwrap();
    assert_eq!(tracker_values::target_id(issue.id), created);
    assert!(service.creator.tracker_links.lock().unwrap().is_empty());

    // A new reviewed plan retains a partially written row and its stable id.
    service
        .creator
        .reject_tracker_projects
        .store(false, std::sync::atomic::Ordering::SeqCst);
    repo.start_run(&owner, ImportSource::Linear, &[RunStatus::Completed])
        .await
        .unwrap();
    let (retry, _) = approved_source(&pool, &owner, &rows, ImportSource::Linear).await;
    repo.finish_run(&owner, ImportSource::Linear, RunStatus::Ready, None)
        .await
        .unwrap();
    let resumed = service
        .clone()
        .with_job_shutdown(CancellationToken::new(), TaskTracker::new());
    resumed
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            retry,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    resumed.jobs.tracker.close();
    resumed.jobs.tracker.wait().await;
    let report = resumed
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert!(report.failures.is_empty());
    assert_eq!(
        service.creator.tracker_tasks.lock().unwrap().as_slice(),
        [created]
    );
    assert_eq!(
        service.creator.tracker_links.lock().unwrap().as_slice(),
        [created]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reviewed_tracker_visibility_controls_deferred_sharing(pool: PgPool) {
    use crate::domain::ports::ImportVisibility;
    for source in [
        ImportSource::Linear,
        ImportSource::Jira,
        ImportSource::Asana,
    ] {
        for (sharing, expected) in [
            (NotionSharing::Personal, ImportVisibility::Personal),
            (NotionSharing::Team, ImportVisibility::Shared),
        ] {
            let owner = teammate(
                &pool,
                &format!("{}-{expected:?}", source.as_ref()).to_lowercase(),
                Uuid::now_v7(),
            )
            .await;
            let tracker = TaskTracker::new();
            let service = service(
                &pool,
                Writer {
                    task_notice: (expected == ImportVisibility::Personal).then_some(
                        crate::domain::ports::TaskImportNoticeReason::PersonalAssigneeOmitted,
                    ),
                    ..Default::default()
                },
                CancellationToken::new(),
                tracker.clone(),
            )
            .scoped(source);
            let repo = service.repo.clone();
            let rows = tracker_plan::rows(source, &snapshot(), sharing, true).unwrap();
            let rows = tracker_plan::decide(&rows, &Default::default(), sharing, true).unwrap();
            repo.start_run(&owner, source, &[]).await.unwrap();
            let (review, _) = approved_source(&pool, &owner, &rows, source).await;
            repo.finish_run(&owner, source, RunStatus::Ready, None)
                .await
                .unwrap();
            service
                .start_workspace_write(&owner, source, review, NotionWriteChoices::default())
                .await
                .unwrap();
            tracker.close();
            tracker.wait().await;
            let report = service
                .workspace_import_report(&owner, source)
                .await
                .unwrap();
            assert_eq!(
                report
                    .warnings
                    .iter()
                    .filter(|warning| warning
                        .contains("1 teammate assignee omitted to keep tasks owner-only"))
                    .count(),
                if expected == ImportVisibility::Personal {
                    1
                } else {
                    0
                }
            );
            let policies = service.creator.visibilities.lock().unwrap();
            assert_eq!(policies.len(), 2, "one project and one task");
            assert!(policies.iter().all(|(_, policy)| *policy == expected));
            let task = service.creator.tracker_tasks.lock().unwrap()[0];
            let events = service.creator.tracker_events.lock().unwrap();
            match expected {
                ImportVisibility::Personal => {
                    assert!(service.creator.shares.lock().unwrap().is_empty());
                    assert_eq!(*events, vec![(task, "enrich")]);
                }
                ImportVisibility::Shared => {
                    assert_eq!(
                        *service.creator.shares.lock().unwrap(),
                        vec![SharedEntity::Document(task)]
                    );
                    assert_eq!(*events, vec![(task, "enrich"), (task, "share")]);
                }
            }
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teamless_shared_verdict_still_reaches_each_tracker_writer(pool: PgPool) {
    for source in [
        ImportSource::Linear,
        ImportSource::Jira,
        ImportSource::Asana,
    ] {
        let owner = user(&format!("teamless-{}", source.as_ref()));
        let tracker = TaskTracker::new();
        let service = service(
            &pool,
            Writer::default(),
            CancellationToken::new(),
            tracker.clone(),
        )
        .scoped(source);
        let rows = tracker_plan::rows(source, &snapshot(), NotionSharing::Team, true).unwrap();
        let rows = tracker_plan::decide(
            &rows,
            &std::collections::HashMap::new(),
            NotionSharing::Team,
            true,
        )
        .unwrap();
        service.repo.start_run(&owner, source, &[]).await.unwrap();
        let (review, _) = approved_source(&pool, &owner, &rows, source).await;
        service
            .repo
            .finish_run(&owner, source, RunStatus::Ready, None)
            .await
            .unwrap();
        service
            .start_workspace_write(&owner, source, review, NotionWriteChoices::default())
            .await
            .unwrap();
        tracker.close();
        tracker.wait().await;
        let visibilities = service.creator.visibilities.lock().unwrap();
        assert_eq!(visibilities.len(), 2);
        assert!(
            visibilities.iter().all(
                |(_, visibility)| *visibility == crate::domain::ports::ImportVisibility::Shared
            )
        );
        assert!(service.creator.shares.lock().unwrap().is_empty());
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_tracker_retry_clears_the_sources_personal_omission_notice(pool: PgPool) {
    let owner = teammate(&pool, "tracker-personal-notice", Uuid::now_v7()).await;
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer {
            task_notice: Some(
                crate::domain::ports::TaskImportNoticeReason::PersonalAssigneeOmitted,
            ),
            ..Default::default()
        },
        CancellationToken::new(),
        tracker.clone(),
    )
    .scoped(ImportSource::Linear);
    service
        .creator
        .reject_tracker_links
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let repo = service.repo.clone();
    let rows = tracker_plan::rows(
        ImportSource::Linear,
        &snapshot(),
        NotionSharing::Personal,
        true,
    )
    .unwrap();
    let rows = tracker_plan::decide(
        &rows,
        &std::collections::HashMap::new(),
        NotionSharing::Personal,
        true,
    )
    .unwrap();
    repo.start_run(&owner, ImportSource::Linear, &[])
        .await
        .unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, ImportSource::Linear).await;
    repo.finish_run(&owner, ImportSource::Linear, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert_eq!(report.failures.len(), 1);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("1 teammate assignee omitted"))
    );
    assert_eq!(service.creator.tracker_tasks.lock().unwrap().len(), 1);
    let created = service.creator.tracker_tasks.lock().unwrap()[0];
    assert!(service.creator.shares.lock().unwrap().is_empty());
    assert!(
        service
            .creator
            .visibilities
            .lock()
            .unwrap()
            .contains(&(created, crate::domain::ports::ImportVisibility::Personal))
    );
    assert_eq!(
        *service.creator.tracker_events.lock().unwrap(),
        vec![(created, "enrich")]
    );
    let staged = repo
        .list(
            &owner,
            Some(ImportSource::Linear),
            Some(ImportStatus::Staged),
        )
        .await
        .unwrap();
    assert_eq!(tracker_values::target_id(staged[0].id), created);

    // A new reviewed plan retains a partially written row and its stable id.
    service
        .creator
        .reject_tracker_links
        .store(false, std::sync::atomic::Ordering::SeqCst);
    repo.start_run(&owner, ImportSource::Linear, &[RunStatus::Completed])
        .await
        .unwrap();
    let rows =
        tracker_plan::rows(ImportSource::Linear, &snapshot(), NotionSharing::Team, true).unwrap();
    let rows = tracker_plan::decide(&rows, &Default::default(), NotionSharing::Team, true).unwrap();
    let (retry, _) = approved_source(&pool, &owner, &rows, ImportSource::Linear).await;
    repo.finish_run(&owner, ImportSource::Linear, RunStatus::Ready, None)
        .await
        .unwrap();
    let resumed = service
        .clone()
        .with_job_shutdown(CancellationToken::new(), TaskTracker::new());
    resumed
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            retry,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    resumed.jobs.tracker.close();
    resumed.jobs.tracker.wait().await;
    let report = resumed
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert!(report.failures.is_empty());
    assert!(
        report
            .warnings
            .iter()
            .all(|warning| !warning.contains("omitted to keep tasks owner-only"))
    );
    use crate::domain::ports::WrittenObjects;
    assert!(
        repo.task_notice_counts(&owner, &[staged[0].id])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        service.creator.shares.lock().unwrap().as_slice(),
        [SharedEntity::Document(created)]
    );
    assert_eq!(
        service.creator.tracker_tasks.lock().unwrap().as_slice(),
        [created]
    );
    assert_eq!(
        service.creator.tracker_links.lock().unwrap().as_slice(),
        [created]
    );
}

mod lifecycle;

/// A process that stops after approval saved the write job, before claiming
/// any row, still writes what the owner approved: the adopted write claims
/// the review's rows itself. The row the owner left out stays out, and a
/// row staged under another review is not this write's.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_write_claims_the_approved_rows_itself(pool: PgPool) {
    use crate::domain::service::workspace::Importer;
    let owner = user("asana-adopted-write");
    let source = ImportSource::Asana;
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .scoped(source);
    let repo = service.repo.clone();
    let mut found = snapshot();
    let template = found.issues[0].clone();
    found.issues = ["keep", "drop", "stale"]
        .into_iter()
        .map(|id| Issue {
            id: ObjectId::parse(id).unwrap(),
            title: id.into(),
            ..template.clone()
        })
        .collect();
    let rows = tracker_plan::rows(source, &found, NotionSharing::Personal, false).unwrap();
    let rows =
        tracker_plan::decide(&rows, &Default::default(), NotionSharing::Personal, false).unwrap();
    repo.start_run(&owner, source, &[]).await.unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, source).await;
    repo.finish_run(&owner, source, RunStatus::Ready, None)
        .await
        .unwrap();
    let row = |id: &'static str| {
        let repo = repo.clone();
        let owner = owner.clone();
        async move {
            repo.get_own_by_foreign_id(&owner, source, id)
                .await
                .unwrap()
                .unwrap()
        }
    };

    // Approval up to the saved job: the fence, then the owner's exclusion.
    repo.start_reviewed_write(&owner, source, review)
        .await
        .unwrap();
    repo.discard(&owner, row("drop").await.id).await.unwrap();
    // A row no longer under this review: a newer plan took it.
    sqlx::query!(
        "UPDATE import_entity SET review_id = NULL WHERE id = $1",
        row("stale").await.id,
    )
    .execute(&pool)
    .await
    .unwrap();
    // The process stops; the adopted job writes from the review alone.
    service
        .write(&owner, review, &JobControl::new(CancellationToken::new()))
        .await
        .unwrap();

    assert_eq!(service.creator.tracker_tasks.lock().unwrap().len(), 1);
    assert_eq!(row("keep").await.status, ImportStatus::Imported);
    assert_eq!(row("drop").await.status, ImportStatus::Discarded);
    assert_eq!(row("stale").await.status, ImportStatus::Staged);
}

/// A rollout with every import on.
struct AllRolledOut;

#[async_trait::async_trait]
impl crate::domain::ports::ImportRollout for AllRolledOut {
    async fn enabled_for(&self, _: &MacroUserIdStr<'static>, _: ImportSource) -> bool {
        true
    }
}

/// A tracker whose inventory is fixed, warnings included.
struct Fixed(std::sync::Mutex<Inventory>);

#[async_trait::async_trait]
impl import_tracker::domain::model::TrackerConnections for Fixed {
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> std::result::Result<Inventory, import_tracker::domain::model::TrackerError> {
        Ok(self.0.lock().unwrap().clone())
    }
}

/// What the inventory warned about stays in the report however the plan
/// turns out: with no rows at all, and on a re-plan whose rows an earlier
/// import already holds, where the new warnings replace the old.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn inventory_warnings_survive_an_empty_or_already_imported_plan(pool: PgPool) {
    let owner = user("asana-plan-warnings");
    let source = ImportSource::Asana;
    let tracker = Arc::new(Fixed(std::sync::Mutex::new(Inventory {
        warnings: vec!["Skipped 2 unreadable Asana projects (1201, 1202).".into()],
        ..Inventory::default()
    })));
    let task_tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        task_tracker.clone(),
    )
    .with_tracker_connections(tracker.clone(), tracker.clone(), tracker.clone())
    .with_import_rollout(Arc::new(AllRolledOut))
    .scoped(source);
    let repo = service.repo.clone();
    let control = JobControl::new(CancellationToken::new());

    // No rows at all.
    repo.start_run(&owner, source, &[]).await.unwrap();
    service
        .plan_tracker(&owner, NotionSharing::Personal, &control)
        .await
        .unwrap();
    let report = service.current_report(&owner).await.unwrap();
    assert!(
        report
            .warnings
            .contains(&"Skipped 2 unreadable Asana projects (1201, 1202).".to_string()),
        "{:?}",
        report.warnings
    );

    // Everything imported, then planned again with a new warning.
    let rows = tracker_plan::rows(source, &snapshot(), NotionSharing::Personal, false).unwrap();
    let rows =
        tracker_plan::decide(&rows, &Default::default(), NotionSharing::Personal, false).unwrap();
    let (review, _) = approved_source(&pool, &owner, &rows, source).await;
    repo.finish_run(&owner, source, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_workspace_write(&owner, source, review, NotionWriteChoices::default())
        .await
        .unwrap();
    task_tracker.close();
    task_tracker.wait().await;
    *tracker.0.lock().unwrap() = Inventory {
        warnings: vec![
            "1 Asana task came back without some of its fields; those were left empty.".into(),
        ],
        ..snapshot()
    };
    repo.start_run(&owner, source, &[RunStatus::Completed])
        .await
        .unwrap();
    service
        .plan_tracker(&owner, NotionSharing::Personal, &control)
        .await
        .unwrap();
    let report = service.current_report(&owner).await.unwrap();
    assert!(
        report.warnings.contains(
            &"1 Asana task came back without some of its fields; those were left empty."
                .to_string()
        ),
        "{:?}",
        report.warnings
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|warning| warning.contains("unreadable Asana projects")),
        "{:?}",
        report.warnings
    );
}
