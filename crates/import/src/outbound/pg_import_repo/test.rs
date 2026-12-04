use super::*;
use crate::domain::models::{
    ImportTargetKey, ImportTargetKind, SlackConversationId, SlackWorkspaceId,
};
use crate::domain::ports::{
    CanonicalImportRepo, NotionPlanRepo, NotionRunRepo, PlanRow, UnreviewableRun,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_members_returns_only_the_requested_roster(pool: PgPool) {
    let owner = ledger_actor(&pool, "roster-owner").await;
    let peer = ledger_actor(&pool, "roster-peer").await;
    let outsider = ledger_actor(&pool, "roster-outsider").await;
    let team = ledger_team(&pool, &owner).await;
    join_ledger_team(&pool, &peer, team).await;
    ledger_team(&pool, &outsider).await;
    let repo = PgImportRepo::new(pool);

    let members = repo.team_members(team).await.unwrap();
    assert_eq!(members.len(), 2);
    assert!(members.contains(&owner));
    assert!(members.contains(&peer));
    assert!(repo.team_members(Uuid::now_v7()).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn run_inserts_running_without_an_error(pool: PgPool) {
    let actor = ledger_actor(&pool, "run-insert").await;
    let repo = PgImportRepo::new(pool);
    assert!(repo.list_runs(&actor).await.unwrap().is_empty());
    assert!(
        repo.start_run(&actor, ImportSource::Slack, &[])
            .await
            .unwrap()
    );

    let runs = repo.list_runs(&actor).await.unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].source, ImportSource::Slack);
    assert_eq!(runs[0].status, RunStatus::Running);
    assert!(runs[0].error.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn run_restarts_terminal_runs_and_clears_their_error(pool: PgPool) {
    let repo = PgImportRepo::new(pool.clone());
    let from = [
        RunStatus::Ready,
        RunStatus::Completed,
        RunStatus::Failed,
        RunStatus::Dismissed,
    ];
    for status in from {
        let actor = ledger_actor(&pool, status.as_ref()).await;
        assert!(
            repo.start_run(&actor, ImportSource::Slack, &[])
                .await
                .unwrap()
        );
        assert!(
            repo.finish_run(&actor, ImportSource::Slack, status, Some("previous error"))
                .await
                .unwrap()
        );

        assert!(
            repo.start_run(&actor, ImportSource::Slack, &from)
                .await
                .unwrap()
        );
        let runs = repo.list_runs(&actor).await.unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, RunStatus::Running);
        assert!(runs[0].error.is_none());
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn run_does_not_take_over_a_running_run(pool: PgPool) {
    let actor = ledger_actor(&pool, "run-active").await;
    let repo = PgImportRepo::new(pool);
    let from = [
        RunStatus::Ready,
        RunStatus::Completed,
        RunStatus::Failed,
        RunStatus::Dismissed,
    ];
    assert!(
        repo.start_run(&actor, ImportSource::Slack, &[])
            .await
            .unwrap()
    );
    let before = repo.list_runs(&actor).await.unwrap().pop().unwrap();
    assert!(
        !repo
            .start_run(&actor, ImportSource::Slack, &from)
            .await
            .unwrap()
    );
    let after = repo.list_runs(&actor).await.unwrap().pop().unwrap();
    assert_eq!(after.status, RunStatus::Running);
    assert_eq!(after.updated_at, before.updated_at);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn runs_left_running_or_importing_are_reaped_once_stale(pool: PgPool) {
    let stale = ledger_actor(&pool, "stale-run").await;
    let legacy = ledger_actor(&pool, "legacy-run").await;
    let fresh = ledger_actor(&pool, "fresh-run").await;
    let repo = PgImportRepo::new(pool.clone());
    for actor in [&stale, &legacy, &fresh] {
        assert!(
            repo.start_run(actor, ImportSource::Slack, &[])
                .await
                .unwrap()
        );
    }
    sqlx::query!(
        "UPDATE import_run SET updated_at = NOW() - interval '1 hour' WHERE user_id = $1",
        stale.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        UPDATE import_run SET status = 'importing', updated_at = NOW() - interval '1 hour'
        WHERE user_id = $1
        "#,
        legacy.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();

    for actor in [&stale, &legacy] {
        assert_eq!(repo.fail_stale_runs(actor, 600).await.unwrap(), 1);
        let run = repo.list_runs(actor).await.unwrap().pop().unwrap();
        assert_eq!(run.status, RunStatus::Failed);
        assert_eq!(
            run.error.as_deref(),
            Some("discovery was interrupted — try again")
        );
        // A reaped run is terminal, so discovery can start again.
        assert!(
            repo.start_run(actor, ImportSource::Slack, &[RunStatus::Failed])
                .await
                .unwrap()
        );
    }

    assert_eq!(repo.fail_stale_runs(&fresh, 600).await.unwrap(), 0);
    assert_eq!(
        repo.list_runs(&fresh).await.unwrap()[0].status,
        RunStatus::Running
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn staged_manual_entity_round_trips(pool: PgPool) {
    let actor = ledger_actor(&pool, "manual-entity").await;
    let repo = PgImportRepo::new(pool);
    let metadata = serde_json::json!({"name": "general", "channel_id": "C123"});
    let row = repo
        .upsert_staged(
            &actor,
            ImportSource::Slack,
            ImportKind::Channel,
            Initiator::Manual,
            "C123",
            &metadata,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.initiator, Initiator::Manual);
    assert_eq!(row.status, ImportStatus::Staged);
    let stored = repo.get(&actor, row.id).await.unwrap().unwrap();
    assert_eq!(stored.initiator, Initiator::Manual);
    assert_eq!(stored.metadata, metadata);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn read_only_targets_are_exact_scoped_and_never_reserve(pool: PgPool) {
    use crate::domain::{models::ImportTargetLookup, ports::ImportTargetReader};
    let admin = ledger_actor(&pool, "reader").await;
    let peer = ledger_actor(&pool, "other-reader").await;
    let team = ledger_team(&pool, &admin).await;
    let other_team = ledger_team(&pool, &peer).await;
    let repo = PgImportRepo::new(pool.clone());
    let binding = repo
        .bind_source(team, Some(&SlackWorkspaceId::new("T1").unwrap()), false)
        .await
        .unwrap();
    let other_binding = repo
        .bind_source(
            other_team,
            Some(&SlackWorkspaceId::new("T2").unwrap()),
            false,
        )
        .await
        .unwrap();
    let channel = Uuid::now_v7();
    let other_channel = Uuid::now_v7();
    ledger_channel(&pool, channel, Some(team), ImportTargetKind::Team).await;
    ledger_channel(
        &pool,
        other_channel,
        Some(other_team),
        ImportTargetKind::Team,
    )
    .await;
    legacy_mapping(&repo, &admin, &target_key(team, "C1"), channel).await;
    legacy_mapping(&repo, &peer, &target_key(other_team, "C1"), other_channel).await;
    repo.reserve_target(
        &admin,
        &target_key(team, "C2"),
        ImportTargetKind::Team,
        None,
    )
    .await
    .unwrap();
    let ids: Vec<_> = ["C1", "C2", "C3"]
        .map(|id| SlackConversationId::new(id).unwrap())
        .into();
    let before = sqlx::query_scalar!("SELECT count(*) FROM import_target_reservation")
        .fetch_one(&pool)
        .await
        .unwrap();
    let rows = repo.lookup_targets(team, &binding, &ids).await.unwrap();
    assert!(
        matches!(&rows[0], ImportTargetLookup::Ready { channel_id, .. } if *channel_id == channel)
    );
    assert_eq!(
        rows[1..],
        [ImportTargetLookup::Pending, ImportTargetLookup::Missing]
    );
    assert!(
        matches!(&repo.lookup_targets(other_team, &other_binding, &ids).await.unwrap()[0], ImportTargetLookup::Ready { channel_id, .. } if *channel_id == other_channel)
    );
    assert_eq!(
        repo.lookup_targets(team, &other_binding, &ids)
            .await
            .unwrap(),
        vec![ImportTargetLookup::Missing; 3]
    );
    assert_eq!(
        before,
        sqlx::query_scalar!("SELECT count(*) FROM import_target_reservation")
            .fetch_one(&pool)
            .await
            .unwrap()
    );
    // Same-name or ambiguous legacy rows cannot select an arbitrary channel.
    let conflict = Uuid::now_v7();
    ledger_channel(&pool, conflict, Some(team), ImportTargetKind::Team).await;
    let third = ledger_actor(&pool, "conflicting-reader").await;
    legacy_mapping(&repo, &third, &target_key(team, "C1"), conflict).await;
    assert_eq!(
        repo.lookup_targets(team, &binding, &ids).await.unwrap()[0],
        ImportTargetLookup::Missing
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rows_record_their_kind_and_legacy_rows_read_as_the_source_default(pool: PgPool) {
    let actor = ledger_actor(&pool, "kinds").await;
    let repo = PgImportRepo::new(pool.clone());
    let database = repo
        .upsert_staged(
            &actor,
            ImportSource::Notion,
            ImportKind::Database,
            Initiator::Chat,
            "0123456789abcdef0123456789abcdef",
            &serde_json::json!({"title": "Roadmap"}),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(database.kind, ImportKind::Database);
    assert_eq!(database.parent_id, None);
    assert_eq!(database.review_id, None);

    // A replica still running code from before `kind` existed writes NULL.
    let legacy = sqlx::query_scalar!(
        r#"
        INSERT INTO import_entity (user_id, source, foreign_id, status, initiator, metadata)
        VALUES ($1, 'linear', 'ENG-1', 'staged', 'chat', '{"title": "Legacy"}')
        RETURNING id
        "#,
        actor.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        repo.get(&actor, legacy).await.unwrap().unwrap().kind,
        ImportKind::Issue
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_kind_from_another_source_is_rejected(pool: PgPool) {
    let actor = ledger_actor(&pool, "wrong-kind").await;
    let repo = PgImportRepo::new(pool);
    let result = repo
        .upsert_staged(
            &actor,
            ImportSource::Notion,
            ImportKind::Issue,
            Initiator::Chat,
            "0123456789abcdef0123456789abcdef",
            &serde_json::json!({"title": "Roadmap"}),
        )
        .await;
    let error = result.expect_err("a Linear kind cannot describe a Notion row");
    assert!(
        error.to_string().contains("import_entity_kind_check"),
        "{error}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_keeps_one_copy_of_each_notion_object(pool: PgPool) {
    let owner = ledger_actor(&pool, "notion-owner").await;
    let teammate = ledger_actor(&pool, "notion-teammate").await;
    let team = ledger_team(&pool, &owner).await;
    join_ledger_team(&pool, &teammate, team).await;
    let repo = PgImportRepo::new(pool);
    let page = "0123456789abcdef0123456789abcdef";

    repo.upsert_imported(
        &owner,
        ImportSource::Notion,
        ImportKind::Page,
        Initiator::Chat,
        page,
        &serde_json::json!({"title": "Handbook"}),
        "doc-1",
        "md",
        Some(team),
    )
    .await
    .unwrap();
    let duplicate = repo
        .upsert_imported(
            &teammate,
            ImportSource::Notion,
            ImportKind::Page,
            Initiator::Chat,
            page,
            &serde_json::json!({"title": "Handbook"}),
            "doc-2",
            "md",
            Some(team),
        )
        .await;
    let error = duplicate.expect_err("a teammate cannot import a second copy");
    assert!(
        error.to_string().contains("import_entity_team_object_key"),
        "{error}"
    );

    // Without a team scope each user keeps their own row, as before.
    repo.upsert_imported(
        &teammate,
        ImportSource::Notion,
        ImportKind::Page,
        Initiator::Chat,
        page,
        &serde_json::json!({"title": "Handbook"}),
        "doc-3",
        "md",
        None,
    )
    .await
    .unwrap();

    // Slack rows carry team_id but keep their own reservations, so teammates'
    // rows for one channel are not constrained.
    for actor in [&owner, &teammate] {
        repo.upsert_imported(
            actor,
            ImportSource::Slack,
            ImportKind::Channel,
            Initiator::Manual,
            "C0123456789",
            &serde_json::json!({"name": "general"}),
            "channel-1",
            "channel",
            Some(team),
        )
        .await
        .unwrap();
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recording_an_import_never_overwrites_a_row_a_running_import_holds(pool: PgPool) {
    let actor = ledger_actor(&pool, "held-row").await;
    let repo = PgImportRepo::new(pool);
    let page = "0123456789abcdef0123456789abcdef";
    let staged = repo
        .upsert_staged(
            &actor,
            ImportSource::Notion,
            ImportKind::Page,
            Initiator::Chat,
            page,
            &serde_json::json!({"title": "Handbook"}),
        )
        .await
        .unwrap()
        .unwrap();
    let claimed = repo.mark_importing(&actor, &[staged.id]).await.unwrap();
    assert_eq!(claimed.len(), 1);

    let result = repo
        .upsert_imported(
            &actor,
            ImportSource::Notion,
            ImportKind::Page,
            Initiator::Chat,
            page,
            &serde_json::json!({"title": "Someone else's page"}),
            "doc-elsewhere",
            "md",
            None,
        )
        .await;

    assert!(
        matches!(result, Err(ImportError::ImportRunning)),
        "{result:?}"
    );
    let stored = repo.get(&actor, staged.id).await.unwrap().unwrap();
    assert_eq!(stored.status, ImportStatus::Importing);
    assert_eq!(stored.entity_id, None);
    assert_eq!(stored.metadata, serde_json::json!({"title": "Handbook"}));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recording_an_import_over_a_staged_row_marks_it_imported(pool: PgPool) {
    let actor = ledger_actor(&pool, "staged-row").await;
    let repo = PgImportRepo::new(pool);
    let page = "0123456789abcdef0123456789abcdef";
    let staged = repo
        .upsert_staged(
            &actor,
            ImportSource::Notion,
            ImportKind::Page,
            Initiator::Chat,
            page,
            &serde_json::json!({"title": "Handbook"}),
        )
        .await
        .unwrap()
        .unwrap();

    let row = repo
        .upsert_imported(
            &actor,
            ImportSource::Notion,
            ImportKind::Page,
            Initiator::Chat,
            page,
            &serde_json::json!({"title": "Handbook"}),
            "doc-1",
            "md",
            None,
        )
        .await
        .unwrap();

    assert_eq!(row.id, staged.id);
    assert_eq!(row.status, ImportStatus::Imported);
    assert_eq!(row.entity_id.as_deref(), Some("doc-1"));
}

async fn ledger_actor(pool: &PgPool, label: &str) -> MacroUserIdStr<'static> {
    let id = Uuid::now_v7();
    let email = format!("{label}@example.com");
    let user_id = format!("macro|{email}");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2)",
        id,
        label,
        email,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO \"User\" (id, email, macro_user_id) VALUES ($1, $2, $3)",
        user_id,
        email,
        id,
    )
    .execute(pool)
    .await
    .unwrap();
    MacroUserIdStr::parse_from_str(&user_id)
        .unwrap()
        .into_owned()
}

async fn ledger_team(pool: &PgPool, owner: &MacroUserIdStr<'static>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Ledger test', $2)",
        id,
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    join_ledger_team(pool, owner, id).await;
    id
}

async fn join_ledger_team(pool: &PgPool, user: &MacroUserIdStr<'static>, team: Uuid) {
    sqlx::query!(
        r#"INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'admin')
           ON CONFLICT (user_id) DO UPDATE SET team_id = EXCLUDED.team_id"#,
        user.as_ref(),
        team,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn target_key(team_id: Uuid, foreign_id: &str) -> ImportTargetKey {
    ImportTargetKey {
        team_id,
        foreign_id: SlackConversationId::new(foreign_id).unwrap(),
    }
}

async fn ledger_channel(pool: &PgPool, id: Uuid, team: Option<Uuid>, kind: ImportTargetKind) {
    sqlx::query!(
        r#"INSERT INTO comms_channels (id, name, channel_type, team_id, owner_id)
           VALUES ($1, CASE WHEN $2 = 'direct_message' THEN NULL ELSE 'Historical' END,
                   $2::comms_channel_type, $3, 'macro|admin@example.com')"#,
        id,
        kind.as_ref() as &str,
        team,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn legacy_mapping(
    repo: &PgImportRepo,
    user: &MacroUserIdStr<'static>,
    key: &ImportTargetKey,
    channel_id: Uuid,
) {
    repo.upsert_imported(
        user,
        ImportSource::Slack,
        ImportKind::Channel,
        Initiator::Manual,
        key.foreign_id.as_str(),
        &serde_json::json!({"name": "Historical"}),
        &channel_id.to_string(),
        "channel",
        Some(key.team_id),
    )
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_admins_reserve_one_recoverable_uuid(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let peer = ledger_actor(&pool, "peer").await;
    let team = ledger_team(&pool, &admin).await;
    join_ledger_team(&pool, &peer, team).await;
    let repo = PgImportRepo::new(pool.clone());
    let key = target_key(team, "C123");
    let (a, b) = tokio::join!(
        repo.reserve_target(&admin, &key, ImportTargetKind::Team, None),
        repo.reserve_target(&peer, &key, ImportTargetKind::Team, None),
    );
    let reserved = a.unwrap();
    assert_eq!(reserved, b.unwrap());
    assert!(!reserved.ready);
    assert_eq!(reserved.channel_id.get_version_num(), 7);
    assert_eq!(
        PgImportRepo::new(pool.clone())
            .reserve_target(&admin, &key, ImportTargetKind::Team, None)
            .await
            .unwrap(),
        reserved,
        "a new repository instance recovers the committed pending UUID"
    );
    assert!(matches!(
        repo.complete_target(&key, reserved.channel_id, ImportTargetKind::Team)
            .await,
        Err(ImportError::TargetConflict)
    ));
    ledger_channel(
        &pool,
        reserved.channel_id,
        Some(team),
        ImportTargetKind::Team,
    )
    .await;
    // Simulate a crash after creation but before completion.
    assert_eq!(
        repo.reserve_target(&peer, &key, ImportTargetKind::Team, None)
            .await
            .unwrap(),
        reserved
    );
    assert!(matches!(
        repo.complete_target(&key, Uuid::now_v7(), ImportTargetKind::Team)
            .await,
        Err(ImportError::TargetConflict)
    ));
    let (a, b) = tokio::join!(
        repo.complete_target(&key, reserved.channel_id, ImportTargetKind::Team),
        repo.complete_target(&key, reserved.channel_id, ImportTargetKind::Team),
    );
    assert_eq!(a.as_ref().unwrap(), b.as_ref().unwrap());
    assert!(a.unwrap().ready);
    assert!(
        repo.reserve_target(&peer, &key, ImportTargetKind::Team, None)
            .await
            .unwrap()
            .ready
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reservations_find_own_and_explicit_team_mappings(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let peer = ledger_actor(&pool, "peer").await;
    let team = ledger_team(&pool, &admin).await;
    join_ledger_team(&pool, &peer, team).await;
    let repo = PgImportRepo::new(pool.clone());
    let key = target_key(team, "COWN");
    let channel = Uuid::now_v7();
    ledger_channel(&pool, channel, Some(team), ImportTargetKind::Team).await;
    legacy_mapping(&repo, &admin, &key, channel).await;
    assert!(
        repo.find_team_imported(&admin, ImportSource::Slack, "COWN")
            .await
            .unwrap()
            .is_none()
    );
    let own = repo
        .reserve_target(&admin, &key, ImportTargetKind::Team, None)
        .await
        .unwrap();
    assert_eq!(own.channel_id, channel);
    assert!(own.ready);

    let other = target_key(team, "CPEER");
    legacy_mapping(&repo, &peer, &other, channel).await;
    let new_owner = ledger_actor(&pool, "new-owner").await;
    let new_team = ledger_team(&pool, &new_owner).await;
    join_ledger_team(&pool, &admin, new_team).await;
    assert!(
        repo.find_team_imported(&admin, ImportSource::Slack, "CPEER")
            .await
            .unwrap()
            .is_none()
    );
    // The explicit scope, not the admin's newly joined team, controls lookup.
    assert_eq!(
        repo.reserve_target(&admin, &other, ImportTargetKind::Team, None)
            .await
            .unwrap()
            .channel_id,
        channel
    );
    assert!(matches!(
        repo.reserve_target(
            &admin,
            &target_key(new_team, "COWN"),
            ImportTargetKind::Team,
            None
        )
        .await,
        Err(ImportError::TargetConflict)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn conflicting_historical_rows_fail_closed(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let peer = ledger_actor(&pool, "peer").await;
    let third = ledger_actor(&pool, "third").await;
    let team = ledger_team(&pool, &admin).await;
    let repo = PgImportRepo::new(pool.clone());
    let key = target_key(team, "CCONFLICT");
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();
    ledger_channel(&pool, first, Some(team), ImportTargetKind::Team).await;
    ledger_channel(&pool, second, Some(team), ImportTargetKind::Team).await;
    legacy_mapping(&repo, &admin, &key, first).await;
    legacy_mapping(&repo, &peer, &key, first).await;
    // Repeated compatible mappings must not hide a third conflicting mapping.
    legacy_mapping(&repo, &third, &key, second).await;
    assert!(matches!(
        repo.reserve_target(&admin, &key, ImportTargetKind::Team, None)
            .await,
        Err(ImportError::TargetConflict)
    ));
    assert!(matches!(
        repo.complete_target(&key, first, ImportTargetKind::Team)
            .await,
        Err(ImportError::TargetNotReserved)
    ));

    let non_channel = target_key(team, "CNOTCHANNEL");
    repo.upsert_imported(
        &admin,
        ImportSource::Slack,
        ImportKind::Channel,
        Initiator::Chat,
        non_channel.foreign_id.as_str(),
        &serde_json::json!({}),
        &first.to_string(),
        "task",
        Some(team),
    )
    .await
    .unwrap();
    assert!(matches!(
        repo.reserve_target(&admin, &non_channel, ImportTargetKind::Team, None)
            .await,
        Err(ImportError::TargetConflict)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn names_cannot_claim_slack_ids_and_pending_ids_cannot_be_replaced(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let team = ledger_team(&pool, &admin).await;
    let repo = PgImportRepo::new(pool.clone());
    let channel = Uuid::now_v7();
    ledger_channel(&pool, channel, Some(team), ImportTargetKind::Team).await;
    repo.upsert_imported(
        &admin,
        ImportSource::Slack,
        ImportKind::Channel,
        Initiator::Manual,
        "#C123",
        &serde_json::json!({"name": "C123", "channel_id": "C123"}),
        &channel.to_string(),
        "channel",
        Some(team),
    )
    .await
    .unwrap();
    let key = target_key(team, "C123");
    let reserved = repo
        .reserve_target(&admin, &key, ImportTargetKind::Team, None)
        .await
        .unwrap();
    assert_ne!(reserved.channel_id, channel);
    assert!(!reserved.ready);
    assert!(matches!(
        repo.reserve_target(&admin, &key, ImportTargetKind::Team, Some(channel))
            .await,
        Err(ImportError::TargetConflict)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_and_dm_provenance_stays_out_of_legacy_listing(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let peer = ledger_actor(&pool, "peer").await;
    let team = ledger_team(&pool, &admin).await;
    join_ledger_team(&pool, &peer, team).await;
    let repo = PgImportRepo::new(pool.clone());
    for (source, kind) in [
        ("GPRIVATE", ImportTargetKind::Private),
        ("DDM", ImportTargetKind::DirectMessage),
    ] {
        let key = target_key(team, source);
        let reserved = repo.reserve_target(&admin, &key, kind, None).await.unwrap();
        ledger_channel(&pool, reserved.channel_id, None, kind).await;
        repo.complete_target(&key, reserved.channel_id, kind)
            .await
            .unwrap();
        assert!(
            repo.reserve_target(&peer, &key, kind, None)
                .await
                .unwrap()
                .ready
        );
        assert!(
            repo.find_team_imported(&peer, ImportSource::Slack, source)
                .await
                .unwrap()
                .is_none()
        );
        assert!(repo.list(&peer, None, None).await.unwrap().is_empty());
        assert!(repo.list(&admin, None, None).await.unwrap().is_empty());
        assert!(matches!(
            repo.reserve_target(&admin, &key, ImportTargetKind::Team, None)
                .await,
            Err(ImportError::TargetConflict)
        ));
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn authorized_existing_claims_cannot_cross_teams(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let peer = ledger_actor(&pool, "peer").await;
    let team = ledger_team(&pool, &admin).await;
    let other_team = ledger_team(&pool, &peer).await;
    let repo = PgImportRepo::new(pool.clone());
    let channel = Uuid::now_v7();
    ledger_channel(&pool, channel, None, ImportTargetKind::DirectMessage).await;
    let a_key = target_key(team, "D123");
    let b_key = target_key(other_team, "D123");
    let (a, b) = tokio::join!(
        repo.reserve_target(
            &admin,
            &a_key,
            ImportTargetKind::DirectMessage,
            Some(channel)
        ),
        repo.reserve_target(
            &peer,
            &b_key,
            ImportTargetKind::DirectMessage,
            Some(channel)
        ),
    );
    assert_ne!(
        a.is_ok(),
        b.is_ok(),
        "only one team may establish provenance"
    );
    let (winner, loser) = if a.is_ok() { (a, b) } else { (b, a) };
    assert_eq!(winner.unwrap().channel_id, channel);
    assert!(matches!(loser, Err(ImportError::TargetConflict)));

    let team_channel = Uuid::now_v7();
    ledger_channel(
        &pool,
        team_channel,
        Some(other_team),
        ImportTargetKind::Team,
    )
    .await;
    assert!(matches!(
        repo.reserve_target(
            &admin,
            &target_key(team, "CWRONG"),
            ImportTargetKind::Team,
            Some(team_channel)
        )
        .await,
        Err(ImportError::TargetConflict)
    ));

    let legacy_private = Uuid::now_v7();
    ledger_channel(&pool, legacy_private, None, ImportTargetKind::Private).await;
    legacy_mapping(
        &repo,
        &peer,
        &target_key(other_team, "GOLD"),
        legacy_private,
    )
    .await;
    assert!(matches!(
        repo.reserve_target(
            &admin,
            &target_key(team, "GNEW"),
            ImportTargetKind::Private,
            Some(legacy_private)
        )
        .await,
        Err(ImportError::TargetConflict)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_legacy_mapping_requires_authorized_claim(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let team = ledger_team(&pool, &admin).await;
    let repo = PgImportRepo::new(pool.clone());
    let channel = Uuid::now_v7();
    ledger_channel(&pool, channel, None, ImportTargetKind::Private).await;
    let key = target_key(team, "G123");
    repo.upsert_imported(
        &admin,
        ImportSource::Slack,
        ImportKind::Channel,
        Initiator::Chat,
        "G123",
        &serde_json::json!({}),
        &channel.to_string(),
        "channel",
        None,
    )
    .await
    .unwrap();
    assert!(matches!(
        repo.reserve_target(&admin, &key, ImportTargetKind::Private, None)
            .await,
        Err(ImportError::TargetConflict)
    ));
    let reserved = repo
        .reserve_target(&admin, &key, ImportTargetKind::Private, Some(channel))
        .await
        .unwrap();
    assert_eq!(reserved.channel_id, channel);
    assert!(reserved.ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn source_binding_requires_confirmation_and_rejects_second_workspace(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let team = ledger_team(&pool, &admin).await;
    let repo = PgImportRepo::new(pool);
    assert!(repo.source_binding(team).await.unwrap().is_none());
    assert!(matches!(
        repo.bind_source(team, None, false).await,
        Err(ImportError::SourceConfirmationRequired)
    ));
    let unknown = repo.bind_source(team, None, true).await.unwrap();
    assert!(unknown.workspace_id.is_none());
    assert!(unknown.confirmed_unknown_at.is_some());
    assert_eq!(repo.bind_source(team, None, true).await.unwrap(), unknown);
    let workspace = SlackWorkspaceId::new("T123").unwrap();
    let known = repo
        .bind_source(team, Some(&workspace), false)
        .await
        .unwrap();
    assert_eq!(known.workspace_id.as_ref(), Some(&workspace));
    assert_eq!(known.confirmed_unknown_at, unknown.confirmed_unknown_at);
    assert_eq!(
        repo.bind_source(team, Some(&workspace), false)
            .await
            .unwrap(),
        known
    );
    assert!(matches!(
        repo.bind_source(team, None, false).await,
        Err(ImportError::SourceConfirmationRequired)
    ));
    assert_eq!(repo.bind_source(team, None, true).await.unwrap(), known);
    assert!(matches!(
        repo.bind_source(team, Some(&SlackWorkspaceId::new("TSECOND").unwrap()), true)
            .await,
        Err(ImportError::SourceMismatch)
    ));
    assert_eq!(repo.source_binding(team).await.unwrap().unwrap(), known);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_different_workspace_bindings_have_one_winner(pool: PgPool) {
    let admin = ledger_actor(&pool, "admin").await;
    let team = ledger_team(&pool, &admin).await;
    let repo = PgImportRepo::new(pool);
    let first = SlackWorkspaceId::new("TFIRST").unwrap();
    let second = SlackWorkspaceId::new("TSECOND").unwrap();
    let (a, b) = tokio::join!(
        repo.bind_source(team, Some(&first), false),
        repo.bind_source(team, Some(&second), false)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let (winner, loser) = if a.is_ok() { (a, b) } else { (b, a) };
    assert!(matches!(loser, Err(ImportError::SourceMismatch)));
    let known = winner.unwrap();
    assert_eq!(repo.source_binding(team).await.unwrap().unwrap(), known);
    assert!(known.confirmed_unknown_at.is_none());
    let confirmed = repo.bind_source(team, None, true).await.unwrap();
    assert_eq!(confirmed.workspace_id, known.workspace_id);
    assert!(confirmed.confirmed_unknown_at.is_some());
}

fn plan_row(foreign_id: &str, parent: Option<&str>, title: &str) -> PlanRow {
    PlanRow {
        kind: ImportKind::Page,
        foreign_id: foreign_id.to_string(),
        parent_foreign_id: parent.map(str::to_string),
        metadata: serde_json::json!({
            "title": title,
            "url": null,
            "summary": null,
            "plan": { "decision": "copy", "path": [] }
        }),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_plan_replaces_the_staged_one_links_parents_and_keeps_imported_rows(pool: PgPool) {
    let actor = ledger_actor(&pool, "plan-replace").await;
    let repo = PgImportRepo::new(pool);
    let first = repo
        .replace_plan(
            &actor,
            ImportSource::Notion,
            &[
                plan_row("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", None, "Engineering"),
                plan_row(
                    "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                    "Q3 plan",
                ),
                plan_row("cccccccccccccccccccccccccccccccc", None, "Dropped later"),
            ],
        )
        .await
        .unwrap();
    assert_eq!(first.len(), 3);
    let engineering = first[0].id;
    assert_eq!(first[1].parent_id, Some(engineering));

    // Engineering gets imported before the next plan.
    repo.mark_importing(&actor, &[engineering]).await.unwrap();
    repo.mark_imported(&actor, engineering, "doc-1", "md", None)
        .await
        .unwrap();

    let second = repo
        .replace_plan(
            &actor,
            ImportSource::Notion,
            &[
                plan_row("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", None, "Engineering"),
                plan_row(
                    "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                    "Q3 plan, renamed",
                ),
            ],
        )
        .await
        .unwrap();

    // The imported row stays imported and is not restaged; its child still
    // hangs under it.
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].parent_id, Some(engineering));
    assert_eq!(second[0].metadata["title"], "Q3 plan, renamed");
    let all = repo
        .list(&actor, Some(ImportSource::Notion), None)
        .await
        .unwrap();
    assert_eq!(all.len(), 2, "the dropped row of the old plan is gone");
    assert!(
        all.iter()
            .any(|row| row.id == engineering && row.status == ImportStatus::Imported)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_review_ties_only_the_staged_plan_and_runs_move_only_from_the_given_states(pool: PgPool) {
    let actor = ledger_actor(&pool, "plan-review").await;
    let repo = PgImportRepo::new(pool.clone());
    let staged = repo
        .replace_plan(
            &actor,
            ImportSource::Notion,
            &[plan_row(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                None,
                "Engineering",
            )],
        )
        .await
        .unwrap();
    // A page staged one at a time is not part of the plan.
    repo.upsert_staged(
        &actor,
        ImportSource::Notion,
        ImportKind::Page,
        Initiator::Chat,
        "dddddddddddddddddddddddddddddddd",
        &serde_json::json!({ "title": "Single page", "url": null, "summary": null }),
    )
    .await
    .unwrap();
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    assert_eq!(
        repo.attach_review(
            &actor,
            ImportSource::Notion,
            review,
            agent_session::domain::model::AgentSessionId::new_from_uuid(session),
        )
        .await
        .unwrap(),
        1
    );
    let tied = repo.get(&actor, staged[0].id).await.unwrap().unwrap();
    assert_eq!(tied.review_id, Some(review));

    assert!(
        !repo
            .transition_run(
                &actor,
                ImportSource::Notion,
                &[RunStatus::Ready],
                RunStatus::Importing,
                None,
            )
            .await
            .unwrap(),
        "a running plan cannot start writing"
    );
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Dismissed,
            Some("Cancelled"),
        )
        .await
        .unwrap()
    );
    let runs = repo.list_runs(&actor).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Dismissed);
    assert_eq!(runs[0].error.as_deref(), Some("Cancelled"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn scan_counts_show_only_while_the_run_is_running_and_reset_on_restart(pool: PgPool) {
    let actor = ledger_actor(&pool, "run-scan").await;
    let repo = PgImportRepo::new(pool);
    assert!(
        !repo
            .record_scan(
                &actor,
                ImportSource::Notion,
                ScanCounts {
                    pages: 1,
                    data_sources: 1
                },
                None
            )
            .await
            .unwrap()
    );

    repo.start_run(&actor, ImportSource::Notion, &[])
        .await
        .unwrap();
    assert_eq!(repo.list_runs(&actor).await.unwrap()[0].scanned, None);
    assert!(
        repo.record_scan(
            &actor,
            ImportSource::Notion,
            ScanCounts {
                pages: 40,
                data_sources: 12
            },
            None
        )
        .await
        .unwrap()
    );
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].scanned,
        Some(ScanCounts {
            pages: 40,
            data_sources: 12
        })
    );

    repo.transition_run(
        &actor,
        ImportSource::Notion,
        &[RunStatus::Running],
        RunStatus::Ready,
        None,
    )
    .await
    .unwrap();
    assert_eq!(repo.list_runs(&actor).await.unwrap()[0].scanned, None);
    assert!(
        !repo
            .record_scan(
                &actor,
                ImportSource::Notion,
                ScanCounts {
                    pages: 41,
                    data_sources: 12
                },
                None
            )
            .await
            .unwrap()
    );

    repo.start_run(&actor, ImportSource::Notion, &[RunStatus::Ready])
        .await
        .unwrap();
    assert_eq!(repo.list_runs(&actor).await.unwrap()[0].scanned, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_review_is_refused_for_a_failed_or_missing_run_and_ties_nothing(pool: PgPool) {
    let actor = ledger_actor(&pool, "refused-review").await;
    let repo = PgImportRepo::new(pool.clone());
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let session = agent_session::domain::model::AgentSessionId::new_from_uuid(session);

    let missing = repo
        .attach_review(&actor, ImportSource::Notion, Uuid::now_v7(), session)
        .await;
    assert!(
        matches!(
            missing,
            Err(ImportError::RunNotReviewable(UnreviewableRun::Missing))
        ),
        "{missing:?}"
    );

    // An older plan's staged row, left from before planning failed.
    let staged = repo
        .replace_plan(
            &actor,
            ImportSource::Notion,
            &[plan_row(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                None,
                "Engineering",
            )],
        )
        .await
        .unwrap();
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    let reason = "Notion object not found or not shared with the connection";
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Failed,
            Some(reason),
        )
        .await
        .unwrap()
    );

    let review = Uuid::now_v7();
    let failed = repo
        .attach_review(&actor, ImportSource::Notion, review, session)
        .await;
    match failed {
        Err(ImportError::RunNotReviewable(UnreviewableRun::Failed { error_kind })) => {
            // A plain transition records no kind; the reason stays off it.
            assert_eq!(error_kind, None);
        }
        other => panic!("expected a failed-run refusal, got {other:?}"),
    }
    let row = repo.get(&actor, staged[0].id).await.unwrap().unwrap();
    assert_eq!(row.review_id, None, "a refused review ties no rows");
    let runs = repo.list_runs(&actor).await.unwrap();
    assert_eq!(runs[0].status, RunStatus::Failed);
    assert_eq!(runs[0].review_id, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_the_ready_plan_a_review_holds_can_start_writing(pool: PgPool) {
    let actor = ledger_actor(&pool, "fenced-write").await;
    let repo = PgImportRepo::new(pool.clone());
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
    for review in [first, second] {
        sqlx::query!(
            r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
            review,
            session,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let session = agent_session::domain::model::AgentSessionId::new_from_uuid(session);

    // No run at all.
    let missing = repo
        .start_reviewed_write(&actor, ImportSource::Notion, first)
        .await;
    assert!(
        matches!(
            missing,
            Err(ImportError::RunNotReviewable(UnreviewableRun::Missing))
        ),
        "{missing:?}"
    );

    // Presented while planning: it cannot be written until it is ready.
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    repo.replace_plan(
        &actor,
        ImportSource::Notion,
        &[plan_row(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            None,
            "Engineering",
        )],
    )
    .await
    .unwrap();
    repo.attach_review(&actor, ImportSource::Notion, first, session)
        .await
        .unwrap();
    let planning = repo
        .start_reviewed_write(&actor, ImportSource::Notion, first)
        .await;
    assert!(
        matches!(
            planning,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::StillPlanning
            ))
        ),
        "{planning:?}"
    );

    // Ready: a second review is refused, keeps the first review's hold, and
    // cannot start the first review's write.
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    let elsewhere = repo
        .attach_review(&actor, ImportSource::Notion, second, session)
        .await;
    assert!(
        matches!(
            elsewhere,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::PresentedElsewhere
            ))
        ),
        "{elsewhere:?}"
    );
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].review_id,
        Some(first)
    );
    let wrong_review = repo
        .start_reviewed_write(&actor, ImportSource::Notion, second)
        .await;
    assert!(
        matches!(
            wrong_review,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::PresentedElsewhere
            ))
        ),
        "{wrong_review:?}"
    );

    // The holding review starts the write, once.
    repo.start_reviewed_write(&actor, ImportSource::Notion, first)
        .await
        .unwrap();
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].status,
        RunStatus::Importing
    );
    let again = repo
        .start_reviewed_write(&actor, ImportSource::Notion, first)
        .await;
    assert!(
        matches!(
            again,
            Err(ImportError::RunNotReviewable(UnreviewableRun::Importing))
        ),
        "{again:?}"
    );

    // A replan that fails leaves the old review's card unable to write.
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Importing],
            RunStatus::Completed,
            None
        )
        .await
        .unwrap()
    );
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[RunStatus::Completed])
            .await
            .unwrap()
    );
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Failed,
            Some("Notion was unreachable"),
        )
        .await
        .unwrap()
    );
    let failed = repo
        .start_reviewed_write(&actor, ImportSource::Notion, first)
        .await;
    match failed {
        Err(ImportError::RunNotReviewable(UnreviewableRun::Failed { error_kind })) => {
            assert_eq!(error_kind, None);
        }
        other => panic!("expected a failed-run refusal, got {other:?}"),
    }
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].status,
        RunStatus::Failed
    );
}

/// A write that failed may be retried by the review whose write was admitted,
/// and only by it: the admission is recorded with the first write, never
/// inferred, and a new plan forgets it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_the_review_admitted_to_write_can_retry_its_failed_write(pool: PgPool) {
    let actor = ledger_actor(&pool, "write-retry").await;
    let repo = PgImportRepo::new(pool.clone());
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
    for review in [first, second] {
        sqlx::query!(
            r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
            review,
            session,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let session = agent_session::domain::model::AgentSessionId::new_from_uuid(session);
    let to = |from: RunStatus, to: RunStatus| {
        let repo = repo.clone();
        let actor = actor.clone();
        async move {
            assert!(
                repo.transition_run(&actor, ImportSource::Notion, &[from], to, None)
                    .await
                    .unwrap()
            );
        }
    };
    let start = |review: Uuid| {
        let repo = repo.clone();
        let actor = actor.clone();
        async move {
            repo.start_reviewed_write(&actor, ImportSource::Notion, review)
                .await
        }
    };
    let plan = || {
        let repo = repo.clone();
        let actor = actor.clone();
        async move {
            assert!(
                repo.start_run(
                    &actor,
                    ImportSource::Notion,
                    &[RunStatus::Failed, RunStatus::Completed]
                )
                .await
                .unwrap()
            );
            repo.replace_plan(
                &actor,
                ImportSource::Notion,
                &[plan_row(
                    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    None,
                    "Engineering",
                )],
            )
            .await
            .unwrap();
            repo.attach_review(&actor, ImportSource::Notion, first, session)
                .await
                .unwrap();
        }
    };

    // A plan that failed before any write was admitted cannot be retried.
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    repo.replace_plan(
        &actor,
        ImportSource::Notion,
        &[plan_row(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            None,
            "Engineering",
        )],
    )
    .await
    .unwrap();
    repo.attach_review(&actor, ImportSource::Notion, first, session)
        .await
        .unwrap();
    to(RunStatus::Running, RunStatus::Failed).await;
    let never_admitted = start(first).await;
    assert!(
        matches!(
            never_admitted,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::Failed { .. }
            ))
        ),
        "{never_admitted:?}"
    );

    // The first submit starts from Ready and records the admission.
    plan().await;
    to(RunStatus::Running, RunStatus::Ready).await;
    assert_eq!(start(first).await.unwrap(), RunStatus::Ready);

    // The write fails: the admitted review retries it, once; no other
    // review can.
    to(RunStatus::Importing, RunStatus::Failed).await;
    let other = start(second).await;
    assert!(
        matches!(
            other,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::Failed { .. }
            ))
        ),
        "{other:?}"
    );
    // A writer that may still be alive (its lease not yet expired) blocks
    // the retry; once it has lapsed, the retry starts from Failed with its
    // adoption budget reset.
    sqlx::query!(
        "UPDATE import_run SET lease_owner = gen_random_uuid(), lease_expires_at = NOW() + interval '1 minute', adoptions = 3 WHERE user_id = $1",
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let live_writer = start(first).await;
    assert!(
        matches!(
            live_writer,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::Failed { .. }
            ))
        ),
        "{live_writer:?}"
    );
    sqlx::query!(
        "UPDATE import_run SET lease_expires_at = NOW() - interval '1 second' WHERE user_id = $1",
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(start(first).await.unwrap(), RunStatus::Failed);
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].status,
        RunStatus::Importing
    );
    let adoptions = sqlx::query_scalar!(
        "SELECT adoptions FROM import_run WHERE user_id = $1",
        actor.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(adoptions, 0);
    let twice = start(first).await;
    assert!(
        matches!(
            twice,
            Err(ImportError::RunNotReviewable(UnreviewableRun::Importing))
        ),
        "{twice:?}"
    );

    // A finished write is never retried.
    to(RunStatus::Importing, RunStatus::Completed).await;
    let finished = start(first).await;
    assert!(
        matches!(
            finished,
            Err(ImportError::RunNotReviewable(UnreviewableRun::Completed))
        ),
        "{finished:?}"
    );

    // A new plan forgets the admission: its failure is not retryable.
    plan().await;
    to(RunStatus::Running, RunStatus::Failed).await;
    let replanned = start(first).await;
    assert!(
        matches!(
            replanned,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::Failed { .. }
            ))
        ),
        "{replanned:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_plan_presented_while_ready_before_the_run_held_reviews_can_still_be_written(
    pool: PgPool,
) {
    let actor = ledger_actor(&pool, "legacy-ready").await;
    let repo = PgImportRepo::new(pool.clone());
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    let staged = repo
        .replace_plan(
            &actor,
            ImportSource::Notion,
            &[plan_row(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                None,
                "Engineering",
            )],
        )
        .await
        .unwrap();
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );
    // Tied the way older hosts did: the rows, not the run.
    sqlx::query!(
        "UPDATE import_entity SET review_id = $2 WHERE id = $1",
        staged[0].id,
        review,
    )
    .execute(&pool)
    .await
    .unwrap();

    repo.start_reviewed_write(&actor, ImportSource::Notion, review)
        .await
        .unwrap();
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].status,
        RunStatus::Importing
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_review_holds_a_plan_whatever_rows_an_older_review_left(pool: PgPool) {
    let actor = ledger_actor(&pool, "review-hold").await;
    let repo = PgImportRepo::new(pool.clone());
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let (old, first, second) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for review in [old, first, second] {
        sqlx::query!(
            r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
            review,
            session,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let session = agent_session::domain::model::AgentSessionId::new_from_uuid(session);
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    let staged = repo
        .replace_plan(
            &actor,
            ImportSource::Notion,
            &[plan_row(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                None,
                "Engineering",
            )],
        )
        .await
        .unwrap();
    // A staged row an earlier review's write left behind.
    sqlx::query!(
        "UPDATE import_entity SET review_id = $2 WHERE id = $1",
        staged[0].id,
        old,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.transition_run(
            &actor,
            ImportSource::Notion,
            &[RunStatus::Running],
            RunStatus::Ready,
            None
        )
        .await
        .unwrap()
    );

    // The run holds no review yet, so the first one presenting it takes it.
    repo.attach_review(&actor, ImportSource::Notion, first, session)
        .await
        .unwrap();
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].review_id,
        Some(first)
    );
    // Re-presenting the same review is fine; another review is refused.
    repo.attach_review(&actor, ImportSource::Notion, first, session)
        .await
        .unwrap();
    let elsewhere = repo
        .attach_review(&actor, ImportSource::Notion, second, session)
        .await;
    assert!(
        matches!(
            elsewhere,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::PresentedElsewhere
            ))
        ),
        "{elsewhere:?}"
    );

    // Dismissing the first review lets go of the plan; the next one takes it.
    repo.release_review(&actor, ImportSource::Notion, first)
        .await
        .unwrap();
    assert_eq!(repo.list_runs(&actor).await.unwrap()[0].review_id, None);
    repo.attach_review(&actor, ImportSource::Notion, second, session)
        .await
        .unwrap();
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].review_id,
        Some(second)
    );
    repo.start_reviewed_write(&actor, ImportSource::Notion, second)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_second_review_while_planning_is_refused(pool: PgPool) {
    let actor = ledger_actor(&pool, "planning-hold").await;
    let repo = PgImportRepo::new(pool.clone());
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
    for review in [first, second] {
        sqlx::query!(
            r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
            review,
            session,
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let session = agent_session::domain::model::AgentSessionId::new_from_uuid(session);
    assert!(
        repo.start_run(&actor, ImportSource::Notion, &[])
            .await
            .unwrap()
    );
    repo.attach_review(&actor, ImportSource::Notion, first, session)
        .await
        .unwrap();

    let second_review = repo
        .attach_review(&actor, ImportSource::Notion, second, session)
        .await;
    assert!(
        matches!(
            second_review,
            Err(ImportError::RunNotReviewable(
                UnreviewableRun::PresentedElsewhere
            ))
        ),
        "{second_review:?}"
    );
    assert_eq!(
        repo.list_runs(&actor).await.unwrap()[0].review_id,
        Some(first)
    );
}

/// The discovery reapers leave every reviewed workspace import alone: its
/// lease and heartbeat keep it alive, and resetting an aged row of a write in
/// progress would drop its team claim and let a teammate copy it again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn discovery_reapers_skip_reviewed_workspace_imports(pool: PgPool) {
    for source in ImportSource::all() {
        if source == ImportSource::Slack {
            continue;
        }
        let actor = ledger_actor(&pool, &format!("reaper-{}", source.as_ref())).await;
        let repo = PgImportRepo::new(pool.clone()).for_source(source);
        assert!(repo.start_run(&actor, source, &[]).await.unwrap());
        let row = PlanRow {
            kind: source.default_kind(),
            foreign_id: "aged".into(),
            parent_foreign_id: None,
            metadata: serde_json::json!({"title": "Aged", "plan": {}}),
        };
        let staged = repo.replace_plan(&actor, source, &[row]).await.unwrap();
        repo.claim_importing(&actor, &[staged[0].id], &[], None)
            .await
            .unwrap();
        sqlx::query!(
            r#"
            WITH run AS (
                UPDATE import_run SET updated_at = NOW() - interval '1 hour'
                WHERE user_id = $1
            )
            UPDATE import_entity SET updated_at = NOW() - interval '1 hour'
            WHERE user_id = $1
            "#,
            actor.as_ref(),
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            repo.fail_stale_importing(&actor, 180).await.unwrap(),
            0,
            "{source:?}"
        );
        assert_eq!(
            repo.fail_stale_runs(&actor, 600).await.unwrap(),
            0,
            "{source:?}"
        );
        let row = repo.get(&actor, staged[0].id).await.unwrap().unwrap();
        assert_eq!(row.status, ImportStatus::Importing, "{source:?}");
        assert_eq!(
            repo.list_runs(&actor).await.unwrap()[0].status,
            RunStatus::Running,
            "{source:?}"
        );
    }
}

/// During a rollout an older binary reads rows a newer one wrote for a
/// source it does not know (as ClickUp rows are to a build before it). They
/// are skipped, not a failure of the whole tray or of a by-id read.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rows_of_a_source_this_build_does_not_know_are_skipped(pool: PgPool) {
    let actor = ledger_actor(&pool, "future-source").await;
    let repo = PgImportRepo::new(pool.clone());
    assert!(
        repo.start_run(&actor, ImportSource::Slack, &[])
            .await
            .unwrap()
    );
    // The newer binary's migration widened the checks; drop them to stand in.
    sqlx::query!("ALTER TABLE import_run DROP CONSTRAINT import_run_source_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("ALTER TABLE import_entity DROP CONSTRAINT import_entity_source_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("ALTER TABLE import_entity DROP CONSTRAINT import_entity_kind_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status) VALUES ($1, 'future_tracker', 'running')",
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let row = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO import_entity (id, user_id, source, kind, foreign_id, status, initiator, metadata) \
         VALUES ($1, $2, 'future_tracker', 'future_task', 'x:1', 'staged', 'chat', '{}'::jsonb)",
        row,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let runs = repo.list_runs(&actor).await.unwrap();

    assert_eq!(
        runs.iter().map(|run| run.source).collect::<Vec<_>>(),
        [ImportSource::Slack]
    );
    assert!(repo.get(&actor, row).await.unwrap().is_none());
}

/// An account with Slack, ClickUp and a source this build does not know,
/// all left active an hour ago: stale-row repair fails only the Slack run
/// and restages only the Slack row. The ClickUp run belongs to its lease
/// and adoption, and the unknown source to the binary that wrote it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stale_repair_touches_only_sources_this_build_manages(pool: PgPool) {
    let actor = ledger_actor(&pool, "mixed-sources").await;
    let repo = PgImportRepo::new(pool.clone());
    for source in [ImportSource::Slack, ImportSource::Clickup] {
        assert!(repo.start_run(&actor, source, &[]).await.unwrap());
    }
    // A newer binary's migration widened the checks; drop them to stand in.
    sqlx::query!("ALTER TABLE import_run DROP CONSTRAINT import_run_source_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("ALTER TABLE import_entity DROP CONSTRAINT import_entity_source_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("ALTER TABLE import_entity DROP CONSTRAINT import_entity_kind_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO import_run (user_id, source, status) VALUES ($1, 'future_tracker', 'running')",
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let (slack, clickup, future) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query!(
        r#"
        INSERT INTO import_entity (id, user_id, source, kind, foreign_id, status, initiator, metadata) VALUES
            ($1, $4, 'slack', 'channel', 'C0123ABCD', 'importing', 'chat', '{"name": "general"}'::jsonb),
            ($2, $4, 'clickup', 'clickup_task', '9hx', 'importing', 'chat', '{"plan": {}}'::jsonb),
            ($3, $4, 'future_tracker', 'future_task', 'x:1', 'importing', 'chat', '{}'::jsonb)
        "#,
        slack,
        clickup,
        future,
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE import_run SET updated_at = NOW() - interval '1 hour' WHERE user_id = $1",
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE import_entity SET updated_at = NOW() - interval '1 hour' WHERE user_id = $1",
        actor.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(repo.fail_stale_runs(&actor, 600).await.unwrap(), 1);
    assert_eq!(repo.fail_stale_importing(&actor, 600).await.unwrap(), 1);

    let runs = repo.list_runs(&actor).await.unwrap();
    let status = |source| {
        runs.iter()
            .find(|run| run.source == source)
            .map(|run| run.status)
    };
    assert_eq!(status(ImportSource::Slack), Some(RunStatus::Failed));
    assert_eq!(status(ImportSource::Clickup), Some(RunStatus::Running));
    assert_eq!(runs.len(), 2, "the unknown source's run is left out");
    let statuses: Vec<(Uuid, String)> = sqlx::query!(
        "SELECT id, status::text AS \"status!\" FROM import_entity WHERE user_id = $1 ORDER BY id",
        actor.as_ref(),
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.id, row.status))
    .collect();
    assert_eq!(
        statuses,
        [
            (slack, "staged".to_owned()),
            (clickup, "importing".to_owned()),
            (future, "importing".to_owned()),
        ]
    );
    let future_run: String = sqlx::query_scalar!(
        "SELECT status::text AS \"status!\" FROM import_run WHERE user_id = $1 AND source = 'future_tracker'",
        actor.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(future_run, "running");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_reviewed_lookup_traces_the_ledger_row_never_the_drive_file_id(pool: PgPool) {
    const FILE: &str = "1DriveFileTraceProbeZq9";
    let owner = ledger_actor(&pool, "drive-trace-lookup").await;
    let row = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO import_entity (id, user_id, source, kind, foreign_id, status, initiator, metadata)
           VALUES ($1, $2, 'google_drive', 'drive_document', $3, 'staged', 'chat', '{}'::jsonb)"#,
        row,
        owner.as_ref(),
        FILE
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = PgImportRepo::new(pool);

    let (fields, _guard) = crate::span_capture::SpanFields::capture();
    let found = repo
        .get_own_by_foreign_id(&owner, ImportSource::GoogleDrive, FILE)
        .await
        .unwrap();
    assert_eq!(found.map(|found| found.id), Some(row));
    let recorded = fields.recorded();
    assert!(
        recorded.contains(&("import_id".to_string(), row.to_string())),
        "{recorded:?}"
    );
    assert!(
        recorded.iter().all(|(_, value)| !value.contains(FILE)),
        "{recorded:?}"
    );
}
