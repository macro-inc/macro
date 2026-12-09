use super::*;

#[derive(Default)]
struct Sessions(Mutex<Vec<PendingNotification>>);

impl NotificationWriter<PgConnection> for Sessions {
    fn produce<'a>(
        &'a self,
        _: &'a mut PgConnection,
        notification: &'a PendingNotification,
    ) -> NotificationFuture<'a, ()> {
        self.0.lock().unwrap().push(notification.clone());
        Box::pin(async { Ok(()) })
    }
}

/// A repository telling `sessions` what becomes of reviewed runs.
fn notifying_repo(pool: &PgPool, sessions: &Arc<Sessions>) -> PgImportRepo {
    PgImportRepo::new(pool.clone()).with_session_notifications(Arc::clone(sessions) as _)
}

/// A user with a two-page plan presented in a session while it was being
/// planned, and the run still `running`.
async fn presented_while_planning(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
) -> (Uuid, AgentSessionId, Vec<Uuid>) {
    let (review, rows) = approved_plan(pool, owner).await;
    let session = sqlx::query_scalar!(
        "SELECT agent_session_id FROM agent_session_review WHERE id = $1",
        review
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let session = AgentSessionId::new_from_uuid(session);
    let repo = PgImportRepo::new(pool.clone());
    repo.start_run(owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    repo.attach_review(owner, ImportSource::Notion, review, session)
        .await
        .unwrap();
    (review, session, rows)
}

fn settled_import(
    notification: &PendingNotification,
) -> &agent_runtime_protocol_core::notification::ImportSettlement {
    match &notification.notification.event {
        NotificationEvent::ReviewSettled {
            settlement: ReviewSettlement::Import { import },
            ..
        } => import,
        other => panic!("expected a settled import, got {other:?}"),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_fresh_review_reopens_a_previously_discarded_explicit_root(pool: PgPool) {
    use import_core::service::notion_workspace::{plan::PlanTree, triage::Verdict};
    use import_notion_core::model::{ImportScope, Inventory, NotionParent};

    let owner = user("re-requested-root");
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );
    let repo = service.repo().clone();
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    let previous = repo
        .replace_plan(&owner, ImportSource::Notion, &[page('a', "Template")])
        .await
        .unwrap()[0]
        .id;
    assert!(repo.discard(&owner, previous).await.unwrap());

    let id = page_id('a');
    let tree = PlanTree::new(&Inventory {
        pages: vec![NotionPage {
            id: id.clone(),
            title: "Template".into(),
            url: id.url(),
            parent: NotionParent::Workspace,
            last_edited: chrono::Utc::now(),
            created: chrono::Utc::now(),
            in_trash: false,
            properties: Default::default(),
        }],
        ..Inventory::default()
    })
    .for_scope(&ImportScope::Roots {
        ids: vec![id.clone()],
    });
    let (review, rows) = approved(
        &pool,
        &owner,
        &tree.staged_rows(NotionSharing::Personal, false, &Default::default()),
    )
    .await;
    assert_eq!(rows, [previous]);
    let items = tree.triage_items(&Default::default());
    let key = id.to_string();
    let verdict = Verdict {
        key: key.clone(),
        decision: NotionDecision::Skip,
        reason: Some("Onboarding template".into()),
        task_fields: None,
        shared: None,
        shared_reason: None,
    };
    service
        .stage_verdicts(
            &owner,
            &tree,
            &items,
            futures::stream::iter([[(key, verdict)].into_iter().collect()]),
            NotionSharing::Personal,
            false,
            &JobControl::new(
                tokio_util::sync::CancellationToken::new(),
                import_core::ports::RunLease {
                    owner: Uuid::nil(),
                    epoch: 0,
                    review: None,
                    attempt: uuid::Uuid::nil(),
                },
            ),
        )
        .await
        .unwrap();
    repo.finish_run(&owner, ImportSource::Notion, RunStatus::Ready, None)
        .await
        .unwrap();

    let staged = repo.get(&owner, previous).await.unwrap().unwrap();
    assert_eq!(staged.status, ImportStatus::Staged);
    assert_eq!(staged.metadata["plan"]["decision"], "copy");
    assert_eq!(staged.review_id, Some(review));
    assert!(service.creator().documents.lock().unwrap().is_empty());
    service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let imported = repo.get(&owner, previous).await.unwrap().unwrap();
    assert_eq!(imported.status, ImportStatus::Imported);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approving_a_skipped_page_as_copy_writes_it_but_keeps_other_skips(pool: PgPool) {
    let owner = user("explicit-review-copy");
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );
    let repo = service.repo().clone();
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    let skip = |hex, title| {
        let mut row = page(hex, title);
        row.metadata["plan"]["decision"] = serde_json::json!("skip");
        row.metadata["plan"]["reason"] = serde_json::json!("Setup page");
        row
    };
    let mut by_hand = page('c', "Needs judgment");
    by_hand.metadata["plan"]["decision"] = serde_json::json!("hand");
    let (review, ids) = approved(
        &pool,
        &owner,
        &[skip('a', "Template"), skip('b', "Sample"), by_hand],
    )
    .await;
    repo.finish_run(&owner, ImportSource::Notion, RunStatus::Ready, None)
        .await
        .unwrap();
    service
        .start_notion_write(
            &owner,
            review,
            NotionWriteChoices {
                copy_skipped: vec![ids[0], ids[2], Uuid::now_v7()],
                ..NotionWriteChoices::default()
            },
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let written = repo.get(&owner, ids[0]).await.unwrap().unwrap();
    assert_eq!(written.status, ImportStatus::Imported);
    assert_eq!(written.metadata["plan"]["decision"], "copy");
    assert_eq!(
        repo.get(&owner, ids[1]).await.unwrap().unwrap().status,
        ImportStatus::Discarded
    );
    assert_eq!(
        repo.get(&owner, ids[2]).await.unwrap().unwrap().status,
        ImportStatus::Staged
    );
}

/// Saving the reviewed Copy choices happens after the fence and before the
/// run is held, so a failure there leaves the plan ready to approve again,
/// with nothing claimed and no held write.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_copy_override_save_leaves_the_plan_approvable(pool: PgPool) {
    let owner = user("copy-override-fails");
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        tokio_util::sync::CancellationToken::new(),
        tracker.clone(),
    );
    let repo = service.repo().clone();
    let mut template = page('a', "Template");
    template.metadata["plan"]["decision"] = serde_json::json!("skip");
    template.metadata["plan"]["reason"] = serde_json::json!("Setup page");
    let (review, ids) = approved(&pool, &owner, &[template]).await;
    repo.finish_run(&owner, ImportSource::Notion, RunStatus::Ready, None)
        .await
        .unwrap();
    // The save of the Copy choice fails in the database.
    sqlx::query(
        "CREATE FUNCTION refuse_copy_override() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'save refused'; END $$",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse_copy_override BEFORE UPDATE ON import_entity FOR EACH ROW WHEN (NEW.metadata->'plan'->>'decision' = 'copy') EXECUTE FUNCTION refuse_copy_override()",
    )
    .execute(&pool)
    .await
    .unwrap();

    let refused = service
        .start_notion_write(
            &owner,
            review,
            NotionWriteChoices {
                copy_skipped: vec![ids[0]],
                ..NotionWriteChoices::default()
            },
        )
        .await;
    tracker.close();
    tracker.wait().await;

    assert!(
        matches!(refused, Err(ImportError::NotStarted(_))),
        "{refused:?}"
    );
    let runs = repo.list_runs(&owner).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Ready);
    let row = repo.get(&owner, ids[0]).await.unwrap().unwrap();
    assert_eq!(row.status, ImportStatus::Staged);
    assert_eq!(row.metadata["plan"]["decision"], "skip");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn approval_keeps_discarded_by_hand_dependencies_in_the_settlement(pool: PgPool) {
    use import_core::models::NotionReviewOmissionKind;

    const REASON: &str = "The database is not shared with the Notion connection.";
    let owner = user("inline-by-hand");
    let tracker = TaskTracker::new();
    let sessions = Arc::new(Sessions::default());
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());
    let repo = service.repo().clone();
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    let mut source = planned_page('d', "Unavailable database", false);
    source.kind = ImportKind::DataSource;
    source.metadata["plan"]["decision"] = serde_json::json!("hand");
    source.metadata["plan"]["reason"] = serde_json::json!(REASON);
    source.metadata["plan"]["dependencyOf"] = serde_json::json!([page_id('a')]);
    let (review, ids) = approved(&pool, &owner, &[page('a', "Project"), source]).await;
    repo.finish_run(&owner, ImportSource::Notion, RunStatus::Ready, None)
        .await
        .unwrap();

    // The disabled Hand dependency cannot be opted in through the review.
    service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    let discarded = repo
        .list(
            &owner,
            Some(ImportSource::Notion),
            Some(ImportStatus::Discarded),
        )
        .await
        .unwrap();
    assert!(discarded.iter().any(|row| row.id == ids[1]));
    let report = service.notion_import_report(&owner).await.unwrap();
    assert_eq!(report.status, Some(RunStatus::Completed));
    let details = report.details.unwrap();
    let item = details
        .not_imported
        .iter()
        .find(|entry| entry.item.import_id == ids[1])
        .unwrap();
    assert_eq!(item.kind, NotionReviewOmissionKind::ByHand);
    assert_eq!(item.item.reason.as_deref(), Some(REASON));
    assert_eq!(report.hand_items.len(), 1);
    assert_eq!(report.hand_items[0].import_id, ids[1]);
    assert_eq!(report.hand_items[0].reason.as_deref(), Some(REASON));

    let notifications = sessions.0.lock().unwrap();
    assert_eq!(notifications.len(), 1);
    let settlement = settled_import(&notifications[0]);
    assert_eq!(settlement.outcome, ImportOutcome::Completed);
    assert_eq!(settlement.hand_items.len(), 1);
    assert_eq!(settlement.hand_items[0].title, "Unavailable database");
    assert_eq!(settlement.hand_items[0].reason.as_deref(), Some(REASON));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_presented_while_planning_tells_its_session_once_it_is_ready(pool: PgPool) {
    let owner = user("planned");
    let (review, session, _) = presented_while_planning(&pool, &owner).await;
    let sessions = Arc::new(Sessions::default());
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected));

    assert!(
        service
            .end_plan(&owner, RunStatus::Ready, None, None, None)
            .await
            .unwrap()
    );
    assert!(
        !service
            .end_plan(&owner, RunStatus::Ready, None, None, None)
            .await
            .unwrap(),
        "a plan is ready once"
    );

    let produced = sessions.0.lock().unwrap();
    assert_eq!(produced.len(), 1);
    assert_eq!(produced[0].session_id, session);
    assert_eq!(produced[0].notification.event.review(), Some(review));
    assert!(produced[0].wake);
    let NotificationEvent::ImportPlanned { plan, .. } = &produced[0].notification.event else {
        panic!("expected a ready plan");
    };
    assert_eq!(plan.source, ImportWorkspace::Notion);
    assert_eq!(plan.copy, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_linear_plan_tells_its_session_it_came_from_linear(pool: PgPool) {
    let owner = user("linear-planned");
    let issue = PlanRow {
        kind: ImportKind::Issue,
        ..page('a', "Ship importers")
    };
    let (review, _) = approved_source(&pool, &owner, &[issue], ImportSource::Linear).await;
    let session = sqlx::query_scalar!(
        "SELECT agent_session_id FROM agent_session_review WHERE id = $1",
        review
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let session = AgentSessionId::new_from_uuid(session);
    let repo = PgImportRepo::new(pool.clone());
    repo.start_run(&owner, ImportSource::Linear, &[])
        .await
        .unwrap();
    repo.attach_review(&owner, ImportSource::Linear, review, session)
        .await
        .unwrap();
    let sessions = Arc::new(Sessions::default());
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .scoped(ImportSource::Linear);

    assert!(
        service
            .end_plan(&owner, RunStatus::Ready, None, None, None)
            .await
            .unwrap()
    );

    let produced = sessions.0.lock().unwrap();
    assert_eq!(produced.len(), 1, "{produced:?}");
    assert_eq!(produced[0].session_id, session);
    let NotificationEvent::ImportPlanned { plan, .. } = &produced[0].notification.event else {
        panic!("expected a ready plan");
    };
    assert_eq!(plan.source, ImportWorkspace::Linear);
    assert_eq!(plan.task_lists, 1, "the issue becomes a task");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_that_fails_tells_no_session_it_is_ready(pool: PgPool) {
    let owner = user("plan-failed");
    let (review, _, _) = presented_while_planning(&pool, &owner).await;
    let sessions = Arc::new(Sessions::default());
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    );

    assert!(
        service
            .end_plan(
                &owner,
                RunStatus::Failed,
                Some("Notion was unreachable"),
                Some(RunErrorKind::Unreachable),
                None,
            )
            .await
            .unwrap()
    );

    assert!(sessions.0.lock().unwrap().is_empty());
    let report = service.current_report(&owner).await.unwrap();
    assert_eq!(report.status, Some(RunStatus::Failed));
    assert_eq!(report.review_id, Some(review));
    assert!(report.confirmed.is_none());
    assert_eq!(report.imported, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn cancellation_preserves_partial_rows_and_marks_sampled_settlement(pool: PgPool) {
    use agent_runtime_protocol_core::notification::MAX_IMPORT_ITEMS;
    use import_core::models::{FidelityWarning, WrittenKind, WrittenObject};

    let owner = user("cancelled-database");
    let sessions = Arc::new(Sessions::default());
    let repo = notifying_repo(&pool, &sessions);
    repo.start_run(&owner, ImportSource::Notion, &[])
        .await
        .unwrap();
    let mut source = planned_page('c', "Projects", false);
    source.kind = ImportKind::DataSource;
    source.metadata["plan"]["rows"] = serde_json::json!(99);
    let (review, rows) = approved(&pool, &owner, &[source, page('a', "Guide")]).await;
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.mark_importing(&owner, &rows).await.unwrap();
    let id = rows[0];
    assert!(
        repo.mark_import_failed(&owner, rows[1], "Page could not be copied")
            .await
            .unwrap()
    );
    repo.record_written(
        &owner,
        &[
            WrittenObject::own(id, WrittenKind::Database, Uuid::now_v7()),
            WrittenObject::for_row(id, WrittenKind::Row, &page_id('e'), Uuid::now_v7()),
            WrittenObject::for_row(id, WrittenKind::Row, &page_id('f'), Uuid::now_v7()),
        ],
    )
    .await
    .unwrap();
    let warnings: Vec<_> = (0..=MAX_IMPORT_ITEMS)
        .map(|index| FidelityWarning::Text(format!("Import notice {index}")))
        .collect();
    repo.record_warnings(&owner, id, &warnings).await.unwrap();
    let service = ImportServiceImpl::new(
        repo,
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected));

    assert!(service.cancel_notion_import(&owner).await.unwrap());
    let report = service.current_report(&owner).await.unwrap();
    assert_eq!(report.status, Some(RunStatus::Dismissed));
    assert_eq!(report.review_id, Some(review));
    let confirmed = report.confirmed.unwrap();
    assert_eq!(confirmed.databases, 0);
    assert_eq!(confirmed.database_rows, 2);
    assert_eq!(confirmed.partial_database_rows, 2);

    let produced = sessions.0.lock().unwrap();
    assert_eq!(produced.len(), 1);
    let settlement = settled_import(&produced[0]);
    assert_eq!(settlement.outcome, ImportOutcome::Cancelled);
    assert_eq!(settlement.database_rows, 2);
    assert_eq!(settlement.warnings.len(), MAX_IMPORT_ITEMS);
    let payload = serde_json::to_value(settlement).unwrap();
    assert_eq!(payload["partialDatabaseRows"], 2);
    assert_eq!(payload["failureCount"], 1);
    assert_eq!(payload["detailsTruncated"], true);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_finished_write_tells_its_session_once_with_the_final_report(pool: PgPool) {
    let owner = user("settled");
    let (review, session, rows) = presented_while_planning(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Ready,
        None,
    )
    .await
    .unwrap();
    repo.record_warnings(
        &owner,
        rows[0],
        &[
            "View filter approximated".into(),
            "Notion formula snapshot".into(),
        ],
    )
    .await
    .unwrap();
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    service.notion_import_report(&owner).await.unwrap();

    let produced = sessions.0.lock().unwrap();
    assert_eq!(produced.len(), 1, "{produced:?}");
    assert_eq!(produced[0].session_id, session);
    assert_eq!(produced[0].notification.event.review(), Some(review));
    assert!(produced[0].wake);
    let settled = settled_import(&produced[0]);
    assert_eq!(settled.source, ImportWorkspace::Notion);
    assert_eq!(settled.outcome, ImportOutcome::Completed);
    assert_eq!(settled.error, None);
    assert_eq!(settled.imported, 2);
    assert_eq!(settled.planned, 2);
    assert_eq!(settled.not_written, 0);
    assert!(settled.root_folder_id.is_some());
    assert_eq!(settled.warnings.len(), 2);
    assert_eq!(settled.failure_count, Some(0));
    assert!(!settled.details_truncated);
    assert!(
        settled
            .warnings
            .contains(&"View filter approximated".to_string())
    );
    assert!(
        settled
            .warnings
            .contains(&"Notion formula snapshot".to_string())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_write_tells_its_session_once_when_it_finishes(pool: PgPool) {
    let owner = user("adopted-settled");
    let (review, session, rows) = presented_while_planning(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    // The first process started writing and died; its lease has lapsed.
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &owner,
        Uuid::now_v7(),
        std::time::Duration::ZERO,
        &NotionJob::Write { review_id: review },
    )
    .await
    .unwrap();
    repo.mark_importing(&owner, &rows).await.unwrap();
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service.notion_import_report(&owner).await.unwrap();
    tracker.close();
    tracker.wait().await;
    service.notion_import_report(&owner).await.unwrap();

    let produced = sessions.0.lock().unwrap();
    assert_eq!(produced.len(), 1, "{produced:?}");
    assert_eq!(produced[0].session_id, session);
    let settled = settled_import(&produced[0]);
    assert_eq!(settled.outcome, ImportOutcome::Completed);
    assert_eq!(settled.imported, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_given_up_on_tells_its_session_it_failed(pool: PgPool) {
    let owner = user("given-up-settled");
    let (review, session, rows) = presented_while_planning(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Importing,
        None,
    )
    .await
    .unwrap();
    repo.take_run(
        &owner,
        Uuid::now_v7(),
        std::time::Duration::ZERO,
        &NotionJob::Write { review_id: review },
    )
    .await
    .unwrap();
    repo.mark_importing(&owner, &rows).await.unwrap();
    sqlx::query!(
        "UPDATE import_run SET adoptions = $2 WHERE user_id = $1",
        owner.as_ref(),
        i16::try_from(MAX_ADOPTIONS).unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service.notion_import_report(&owner).await.unwrap();
    tracker.close();
    tracker.wait().await;
    service.notion_import_report(&owner).await.unwrap();

    let produced = sessions.0.lock().unwrap();
    assert_eq!(produced.len(), 1, "{produced:?}");
    assert_eq!(produced[0].session_id, session);
    let settled = settled_import(&produced[0]);
    assert_eq!(settled.outcome, ImportOutcome::Failed);
    assert_eq!(settled.error_kind, Some(RunErrorKind::Interrupted));
    assert_eq!(
        settled.error.as_deref(),
        Some("it stopped before it finished; starting it again picks up what is left")
    );
    assert_eq!(settled.imported, 0);
    assert_eq!(settled.not_written, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_write_tells_its_session_why_without_the_providers_text(pool: PgPool) {
    let owner = user("write-upstream");
    let (review, _, _) = presented_while_planning(&pool, &owner).await;
    let sessions = Arc::new(Sessions::default());
    let repo = notifying_repo(&pool, &sessions);
    assert!(
        repo.transition_run(
            &owner,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        repo,
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Upstream))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());

    service
        .start_notion_write(&owner, review, NotionWriteChoices::default())
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;

    let produced = sessions.0.lock().unwrap();
    let settled = produced
        .iter()
        .find(|notification| {
            matches!(
                notification.notification.event,
                NotificationEvent::ReviewSettled { .. }
            )
        })
        .expect("the write settled");
    let payload = serde_json::to_string(&settled.notification).unwrap();
    assert!(!payload.contains("provider-secret-body"), "{payload}");
    let import = settled_import(settled);
    assert_eq!(import.error_kind, Some(RunErrorKind::Unreachable));
    assert_eq!(import.error.as_deref(), Some("Notion couldn't be reached"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_cancel_while_approval_claims_its_rows_settles_them(pool: PgPool) {
    let owner = user("cancelled-while-claiming");
    let (review, _, rows) = presented_while_planning(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Ready,
        None,
    )
    .await
    .unwrap();
    let sessions = Arc::new(Sessions::default());
    let tracker = TaskTracker::new();
    let shutdown = tokio_util::sync::CancellationToken::new();
    // A write that does start waits in its first document until the end.
    let writer = Writer {
        hold: Some((Arc::new(Notify::new()), shutdown.clone())),
        ..Writer::default()
    };
    let service = ImportServiceImpl::new(
        notifying_repo(&pool, &sessions),
        no_connections(),
        Arc::new(writer),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(shutdown.clone(), tracker.clone());
    // Another statement holds a row, so the approval, past its fence and
    // holding the run, waits in its claim of the rows.
    let mut blocker = pool.begin().await.unwrap();
    let blocker_pid = sqlx::query_scalar!(r#"SELECT pg_backend_pid() AS "pid!""#)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        rows[0]
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();
    let waiting = async |query: &str| loop {
        let found = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM pg_stat_activity
                   WHERE wait_event_type = 'Lock' AND $1 = ANY (pg_blocking_pids(pid))
                     AND query LIKE $2
               ) AS "found!""#,
            blocker_pid,
            format!("%{query}%"),
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if found {
            return;
        }
    };
    let cancelled = std::sync::atomic::AtomicBool::new(false);
    let approve = service.start_notion_write(&owner, review, NotionWriteChoices::default());
    let cancel = async {
        waiting("SET status = 'importing', last_error = NULL").await;
        let result = service.cancel_notion_import(&owner).await;
        cancelled.store(true, std::sync::atomic::Ordering::SeqCst);
        result
    };
    // The cancel lands there; the blocker lets go once the cancel is done or
    // itself waits on the approval.
    let release = async {
        waiting("SET status = 'importing', last_error = NULL").await;
        loop {
            if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let cancel_waits = sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM pg_stat_activity
                       WHERE wait_event_type = 'Lock' AND query LIKE '%status = ''dismissed''%'
                   ) AS "waits!""#,
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if cancel_waits {
                break;
            }
        }
        blocker.rollback().await.unwrap();
    };
    let (approved, cancel, ()) = tokio::join!(approve, cancel, release);
    approved.unwrap();
    assert!(cancel.unwrap());
    shutdown.cancel();
    tracker.close();
    tracker.wait().await;

    let importing = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM import_entity
           WHERE user_id = $1 AND status = 'importing'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(importing, 0, "nothing is left importing outside the cancel");
    // The cancel settled them itself, not a later report's cleanup.
    for row in &rows {
        let row = repo.get(&owner, *row).await.unwrap().unwrap();
        assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
        assert_eq!(row.last_error.as_deref(), Some("Cancelled"), "{row:?}");
    }
    let produced = sessions.0.lock().unwrap();
    let settled: Vec<_> = produced.iter().map(settled_import).collect();
    assert_eq!(settled.len(), 1, "{produced:?}");
    assert_eq!(settled[0].outcome, ImportOutcome::Cancelled);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_approval_whose_rows_stay_busy_gives_up_and_leaves_the_plan(pool: PgPool) {
    let owner = user("approval-busy-claim");
    let (review, _, rows) = presented_while_planning(&pool, &owner).await;
    let repo = PgImportRepo::new(pool.clone());
    repo.transition_run(
        &owner,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Ready,
        None,
    )
    .await
    .unwrap();
    let tracker = TaskTracker::new();
    let service = ImportServiceImpl::new(
        repo.clone(),
        no_connections(),
        Arc::new(Writer::default()),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(tokio_util::sync::CancellationToken::new(), tracker.clone());
    // Another statement holds one of the approval's rows past every bound.
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM import_entity WHERE id = $1 FOR UPDATE",
        rows[0]
    )
    .fetch_one(&mut *blocker)
    .await
    .unwrap();

    let started = tokio::time::timeout(
        Duration::from_secs(20),
        service.start_notion_write(&owner, review, NotionWriteChoices::default()),
    )
    .await
    .expect("the approval gave up within its bound");
    blocker.rollback().await.unwrap();
    tracker.close();
    tracker.wait().await;

    match started {
        Err(ImportError::NotStarted(cause)) => {
            assert!(matches!(*cause, ImportError::LedgerBusy), "{cause:?}");
        }
        other => panic!("expected a busy approval that did not start, got {other:?}"),
    }
    // The plan is as it was: ready to approve again, nobody holding it.
    let run = sqlx::query!(
        r#"SELECT status::text AS "status!", lease_owner FROM import_run
           WHERE user_id = $1 AND source = 'notion'"#,
        owner.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(run.status, "ready");
    assert_eq!(run.lease_owner, None);
    for row in &rows {
        let row = repo.get(&owner, *row).await.unwrap().unwrap();
        assert_eq!(row.status, ImportStatus::Staged, "{row:?}");
    }
}
