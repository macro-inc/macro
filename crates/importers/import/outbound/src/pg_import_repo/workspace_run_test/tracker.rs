use super::*;
use import_core::service::WorkspaceImporter;
use import_core::service::tracker_workspace::{plan as tracker_plan, values as tracker_values};
use import_tracker_core::model::{Group, GroupKind, Inventory, Issue, ObjectId};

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
            dates: None,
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
        .creator()
        .reject_tracker_links
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let repo = service.repo().clone();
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
    assert_eq!(service.creator().tracker_tasks.lock().unwrap().len(), 1);
    let created = service.creator().tracker_tasks.lock().unwrap()[0];
    assert!(service.creator().shares.lock().unwrap().is_empty());
    assert!(
        service
            .creator()
            .visibilities
            .lock()
            .unwrap()
            .contains(&(created, import_core::ports::ImportVisibility::Shared))
    );
    assert_eq!(
        *service.creator().tracker_events.lock().unwrap(),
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
        .creator()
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
    resumed.job_tracker().close();
    resumed.job_tracker().wait().await;
    let report = resumed
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert!(report.failures.is_empty());
    assert_eq!(
        service.creator().shares.lock().unwrap().as_slice(),
        [SharedEntity::Document(created)]
    );
    assert_eq!(
        service.creator().tracker_tasks.lock().unwrap().as_slice(),
        [created]
    );
    assert_eq!(
        service.creator().tracker_links.lock().unwrap().as_slice(),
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
        .with_import_rollout(Arc::new(clickup::EveryoneOn))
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
            service.repo().start_run(owner, source, &[]).await.unwrap();
            let (review, _) = approved_source(&pool, owner, &rows, source).await;
            service
                .repo()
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
        assert_eq!(service.creator().tracker_tasks.lock().unwrap().len(), 1);
        assert_eq!(service.creator().tracker_projects.lock().unwrap().len(), 1);
        assert_eq!(service.creator().tracker_links.lock().unwrap().len(), 1);
        let a = service
            .repo()
            .list(&alice, Some(source), Some(ImportStatus::Imported))
            .await
            .unwrap();
        let b = service
            .repo()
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
        .creator()
        .reject_tracker_projects
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let repo = service.repo().clone();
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
    assert_eq!(service.creator().tracker_tasks.lock().unwrap().len(), 1);
    let created = service.creator().tracker_tasks.lock().unwrap()[0];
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
    assert!(service.creator().tracker_links.lock().unwrap().is_empty());

    // A new reviewed plan retains a partially written row and its stable id.
    service
        .creator()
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
    resumed.job_tracker().close();
    resumed.job_tracker().wait().await;
    let report = resumed
        .workspace_import_report(&owner, ImportSource::Linear)
        .await
        .unwrap();
    assert!(report.failures.is_empty());
    assert_eq!(
        service.creator().tracker_tasks.lock().unwrap().as_slice(),
        [created]
    );
    assert_eq!(
        service.creator().tracker_links.lock().unwrap().as_slice(),
        [created]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_project_whose_row_stays_busy_leaves_the_rest_written(pool: PgPool) {
    let owner = user("tracker-busy-project");
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .scoped(ImportSource::Linear);
    service
        .creator()
        .reject_tracker_projects
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let gate = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    *service.creator().project_gate.lock().unwrap() = Some(gate.clone());
    let repo = service.repo().clone();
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
    let project = repo
        .list(&owner, Some(ImportSource::Linear), None)
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.kind == ImportKind::Project)
        .unwrap()
        .id;
    service
        .start_workspace_write(
            &owner,
            ImportSource::Linear,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    // While the project is being created, another statement takes its
    // ledger row, so recording its failure waits past its bound.
    gate.0.notified().await;
    let mut blocker = pool.begin().await.unwrap();
    let blocker_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        project
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();
    gate.1.notify_one();
    // The failure waits on the row, then gives up; the blocker lets go once
    // nothing waits on it any more.
    let blocked = async |waiting: bool| loop {
        let now = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_stat_activity
                   WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))
               ) AS "waiting!""#,
            blocker_pid
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if now == waiting {
            return;
        }
    };
    blocked(true).await;
    blocked(false).await;
    blocker.rollback().await.unwrap();
    tracker.close();
    tracker.wait().await;

    // The issue was still written, and the write completed.
    assert_eq!(service.creator().tracker_tasks.lock().unwrap().len(), 1);
    let runs = repo.list_runs(&owner).await.unwrap();
    let run = runs
        .iter()
        .find(|run| run.source == ImportSource::Linear)
        .unwrap();
    assert_eq!(run.status, RunStatus::Completed, "{run:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reviewed_tracker_visibility_controls_deferred_sharing(pool: PgPool) {
    use import_core::ports::ImportVisibility;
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
                        import_core::ports::TaskImportNoticeReason::PersonalAssigneeOmitted,
                    ),
                    ..Default::default()
                },
                CancellationToken::new(),
                tracker.clone(),
            )
            .with_import_rollout(Arc::new(clickup::EveryoneOn))
            .scoped(source);
            let repo = service.repo().clone();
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
            let policies = service.creator().visibilities.lock().unwrap();
            assert_eq!(policies.len(), 2, "one project and one task");
            assert!(policies.iter().all(|(_, policy)| *policy == expected));
            let task = service.creator().tracker_tasks.lock().unwrap()[0];
            let events = service.creator().tracker_events.lock().unwrap();
            match expected {
                ImportVisibility::Personal => {
                    assert!(service.creator().shares.lock().unwrap().is_empty());
                    assert_eq!(*events, vec![(task, "enrich")]);
                }
                ImportVisibility::Shared => {
                    assert_eq!(
                        *service.creator().shares.lock().unwrap(),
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
        .with_import_rollout(Arc::new(clickup::EveryoneOn))
        .scoped(source);
        let rows = tracker_plan::rows(source, &snapshot(), NotionSharing::Team, true).unwrap();
        let rows = tracker_plan::decide(
            &rows,
            &std::collections::HashMap::new(),
            NotionSharing::Team,
            true,
        )
        .unwrap();
        service.repo().start_run(&owner, source, &[]).await.unwrap();
        let (review, _) = approved_source(&pool, &owner, &rows, source).await;
        service
            .repo()
            .finish_run(&owner, source, RunStatus::Ready, None)
            .await
            .unwrap();
        service
            .start_workspace_write(&owner, source, review, NotionWriteChoices::default())
            .await
            .unwrap();
        tracker.close();
        tracker.wait().await;
        let visibilities = service.creator().visibilities.lock().unwrap();
        assert_eq!(visibilities.len(), 2);
        assert!(
            visibilities
                .iter()
                .all(|(_, visibility)| *visibility == import_core::ports::ImportVisibility::Shared)
        );
        assert!(service.creator().shares.lock().unwrap().is_empty());
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_tracker_retry_clears_the_sources_personal_omission_notice(pool: PgPool) {
    let owner = teammate(&pool, "tracker-personal-notice", Uuid::now_v7()).await;
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer {
            task_notice: Some(import_core::ports::TaskImportNoticeReason::PersonalAssigneeOmitted),
            ..Default::default()
        },
        CancellationToken::new(),
        tracker.clone(),
    )
    .scoped(ImportSource::Linear);
    service
        .creator()
        .reject_tracker_links
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let repo = service.repo().clone();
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
    assert_eq!(service.creator().tracker_tasks.lock().unwrap().len(), 1);
    let created = service.creator().tracker_tasks.lock().unwrap()[0];
    assert!(service.creator().shares.lock().unwrap().is_empty());
    assert!(
        service
            .creator()
            .visibilities
            .lock()
            .unwrap()
            .contains(&(created, import_core::ports::ImportVisibility::Personal))
    );
    assert_eq!(
        *service.creator().tracker_events.lock().unwrap(),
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
        .creator()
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
    resumed.job_tracker().close();
    resumed.job_tracker().wait().await;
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
    use import_core::ports::WrittenObjects;
    assert!(
        repo.task_notice_counts(&owner, &[staged[0].id])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        service.creator().shares.lock().unwrap().as_slice(),
        [SharedEntity::Document(created)]
    );
    assert_eq!(
        service.creator().tracker_tasks.lock().unwrap().as_slice(),
        [created]
    );
    assert_eq!(
        service.creator().tracker_links.lock().unwrap().as_slice(),
        [created]
    );
}

mod clickup;
mod lifecycle;

/// Where an approval stopped before its process went away: after the fence
/// alone or partway through the exclusions (both only as an older binary
/// orders them), or after the whole approval committed, for a run that
/// records its review or an older one whose rows alone name it.
#[derive(Clone, Copy, Debug)]
enum Stop {
    AfterFence,
    DuringExclusions,
    AfterApproval,
    AfterApprovalOfAnUnattachedRun,
}

/// An approval cut off by a stopped process is picked up by the real adopter
/// (the stalled-run sweep), which writes only what the committed approval
/// claimed: the row the owner left out never writes, the row they kept
/// personal stays owner-only, and a row of another review is untouched. A
/// partial approval an older binary left claims nothing, so it writes
/// nothing rather than guessing. Every tracker approves this way (Asana and
/// ClickUp shown).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_write_resumes_only_from_the_committed_approval(pool: PgPool) {
    use import_core::ports::{ImportVisibility, ReviewedApproval};
    let stops = [
        Stop::AfterFence,
        Stop::DuringExclusions,
        Stop::AfterApproval,
        Stop::AfterApprovalOfAnUnattachedRun,
    ];
    for (source, stop) in [ImportSource::Asana, ImportSource::Clickup]
        .into_iter()
        .flat_map(|source| stops.map(|stop| (source, stop)))
    {
        let team = Uuid::now_v7();
        let owner = teammate(
            &pool,
            &format!("adopted-{}-{stop:?}", source.as_ref()).to_lowercase(),
            team,
        )
        .await;
        let tracker = TaskTracker::new();
        let service = service(
            &pool,
            Writer::default(),
            CancellationToken::new(),
            tracker.clone(),
        )
        .with_import_rollout(Arc::new(clickup::EveryoneOn))
        .scoped(source);
        let repo = service.repo().clone();
        let mut found = snapshot();
        let template = found.issues[0].clone();
        found.issues = ["keep", "drop", "private", "stale"]
            .into_iter()
            .map(|id| Issue {
                id: ObjectId::parse(id).unwrap(),
                title: id.into(),
                ..template.clone()
            })
            .collect();
        let rows = tracker_plan::rows(source, &found, NotionSharing::Team, true).unwrap();
        let rows =
            tracker_plan::decide(&rows, &Default::default(), NotionSharing::Team, true).unwrap();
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
        // A row a newer plan took: no longer this review's.
        sqlx::query!(
            "UPDATE import_entity SET review_id = NULL WHERE id = $1",
            row("stale").await.id,
        )
        .execute(&pool)
        .await
        .unwrap();

        // A stale review cannot approve anything.
        assert!(
            repo.approve_reviewed_write(
                &owner,
                source,
                Uuid::now_v7(),
                &ReviewedApproval {
                    claim: vec![row("stale").await.id],
                    ..ReviewedApproval::default()
                },
            )
            .await
            .is_err()
        );

        match stop {
            Stop::AfterFence => {
                repo.start_reviewed_write(&owner, source, review)
                    .await
                    .unwrap();
            }
            Stop::DuringExclusions => {
                repo.start_reviewed_write(&owner, source, review)
                    .await
                    .unwrap();
                repo.set_plan_sharing(&owner, &[], &[row("private").await.id])
                    .await
                    .unwrap();
                repo.discard(&owner, row("drop").await.id).await.unwrap();
            }
            Stop::AfterApproval | Stop::AfterApprovalOfAnUnattachedRun => {
                if matches!(stop, Stop::AfterApprovalOfAnUnattachedRun) {
                    // A plan presented before runs recorded their review.
                    sqlx::query!(
                        "UPDATE import_run SET review_id = NULL, review_session_id = NULL WHERE user_id = $1",
                        owner.as_ref(),
                    )
                    .execute(&pool)
                    .await
                    .unwrap();
                }
                repo.approve_reviewed_write(
                    &owner,
                    source,
                    review,
                    &ReviewedApproval {
                        personal: vec![row("private").await.id],
                        discard: vec![row("drop").await.id],
                        claim: vec![
                            row("group:project").await.id,
                            row("keep").await.id,
                            row("private").await.id,
                        ],
                        ..ReviewedApproval::default()
                    },
                )
                .await
                .unwrap();
            }
        }
        // The process stopped without a lease; once the run looks stalled
        // the sweep adopts it and writes from the review alone.
        sqlx::query!(
            "UPDATE import_run SET updated_at = NOW() - interval '1 hour' WHERE user_id = $1",
            owner.as_ref(),
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            service.adopt_stalled(Some(&owner)).await,
            1,
            "{source:?} {stop:?}"
        );
        tracker.close();
        tracker.wait().await;

        let tasks = service.creator().tracker_tasks.lock().unwrap().clone();
        let visibilities = service.creator().visibilities.lock().unwrap().clone();
        let visibility = |id: Uuid| {
            visibilities
                .iter()
                .find(|(target, _)| *target == tracker_values::target_id(id))
                .map(|(_, visibility)| *visibility)
        };
        assert!(
            !tasks.contains(&tracker_values::target_id(row("drop").await.id)),
            "{stop:?}"
        );
        assert_eq!(row("stale").await.status, ImportStatus::Staged, "{stop:?}");
        match stop {
            Stop::AfterFence | Stop::DuringExclusions => {
                assert!(tasks.is_empty(), "{stop:?}: {tasks:?}");
            }
            Stop::AfterApproval | Stop::AfterApprovalOfAnUnattachedRun => {
                let keep = row("keep").await;
                assert_eq!(keep.status, ImportStatus::Imported, "{keep:?} {tasks:?}");
                assert_eq!(row("private").await.status, ImportStatus::Imported);
                assert_eq!(row("drop").await.status, ImportStatus::Discarded);
                assert_eq!(
                    visibility(row("keep").await.id),
                    Some(ImportVisibility::Shared)
                );
                assert_eq!(
                    visibility(row("private").await.id),
                    Some(ImportVisibility::Personal)
                );
            }
        }
    }
}

/// A ready plan reports as the review its run records, with the inventory's
/// warnings, whether it has no rows at all or only rows an earlier import
/// holds (those keep their earlier review).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_ready_plan_reports_as_its_review_with_its_warnings(pool: PgPool) {
    let owner = user("asana-ready-report");
    let source = ImportSource::Asana;
    let task_tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        task_tracker.clone(),
    )
    .with_import_rollout(Arc::new(clickup::EveryoneOn))
    .scoped(source);
    let repo = service.repo().clone();

    // No rows at all.
    let (empty, _) = approved_source(&pool, &owner, &[], source).await;
    repo.set_plan_warnings(
        &owner,
        source,
        &["Skipped 2 unreadable Asana projects (1201, 1202).".into()],
    )
    .await
    .unwrap();
    repo.finish_run(&owner, source, RunStatus::Ready, None)
        .await
        .unwrap();
    let report = service.current_report(&owner).await.unwrap();
    assert_eq!(report.review_id, Some(empty));
    assert_eq!(
        report.warnings,
        ["Skipped 2 unreadable Asana projects (1201, 1202)."]
    );

    // Everything imported under one review, then planned again under another.
    let rows = tracker_plan::rows(source, &snapshot(), NotionSharing::Personal, false).unwrap();
    let rows =
        tracker_plan::decide(&rows, &Default::default(), NotionSharing::Personal, false).unwrap();
    let (first, _) = approved_source(&pool, &owner, &rows, source).await;
    repo.finish_run(&owner, source, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_workspace_write(&owner, source, first, NotionWriteChoices::default())
        .await
        .unwrap();
    task_tracker.close();
    task_tracker.wait().await;
    let (again, _) = approved_source(&pool, &owner, &rows, source).await;
    repo.set_plan_warnings(
        &owner,
        source,
        &["1 Asana task came back without some of its fields; those were left empty.".into()],
    )
    .await
    .unwrap();
    repo.finish_run(&owner, source, RunStatus::Ready, None)
        .await
        .unwrap();
    let report = service.current_report(&owner).await.unwrap();
    assert_eq!(report.review_id, Some(again));
    assert_eq!(
        report.warnings,
        ["1 Asana task came back without some of its fields; those were left empty."]
    );
}
