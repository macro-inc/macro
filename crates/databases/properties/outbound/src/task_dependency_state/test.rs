use super::*;
use crate::task_dependency_queries;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use system_properties_core::model::{StatusOption, SystemPropertyKey};

async fn seed(pool: &PgPool) -> anyhow::Result<(Uuid, Uuid, Uuid)> {
    let team = Uuid::now_v7();
    let user = Uuid::now_v7();
    sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'owner@example.com', 'owner@example.com', 'cus_placeholder')", user).execute(pool).await?;
    sqlx::query!("INSERT INTO \"User\" (id, email, macro_user_id) VALUES ('macro|owner@example.com', 'owner@example.com', $1)", user).execute(pool).await?;
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Test team', 'macro|owner@example.com')",
        team
    )
    .execute(pool)
    .await?;
    sqlx::query!("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, 'macro|owner@example.com', 'owner')", team).execute(pool).await?;
    let a = Uuid::now_v7();
    let b = Uuid::now_v7();
    for task in [a, b] {
        sqlx::query!("INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Test task', 'macro|owner@example.com')", task.to_string()).execute(pool).await?;
        sqlx::query!("INSERT INTO entity (id, entity_type, owner_type, owner_id) VALUES ($1, 'document', 'team', $2)", task, team.to_string()).execute(pool).await?;
        sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'document', $2, 'team', 'view')", task, team.to_string()).execute(pool).await?;
        sqlx::query!(
            "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
            task.to_string()
        )
        .execute(pool)
        .await?;
        sqlx::query!("SELECT bind_task_catalog($1)", task.to_string())
            .fetch_one(pool)
            .await?;
        for definition in [
            SystemPropertyKey::DEPENDS_ON_UUID,
            SystemPropertyKey::BLOCKING_UUID,
            SystemPropertyKey::STATUS_UUID,
        ] {
            sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id) VALUES ($1, $2, 'TASK', $3)", Uuid::now_v7(), task.to_string(), definition).execute(pool).await?;
        }
    }
    task_dependency_queries::link(pool, a, SystemPropertyKey::DEPENDS_ON_UUID, vec![], vec![b])
        .await?;
    Ok((team, a, b))
}

/// The facts the Rust writers store with a Status value selecting `status`.
/// The completion guard reads them, so raw writes in these tests set them too.
async fn facts(
    pool: &PgPool,
    status: StatusOption,
) -> Result<crate::status_facts::StatusFacts, sqlx::Error> {
    let value = serde_json::json!({"type":"SelectOption", "value":[status.uuid()]});
    crate::status_facts::status_facts_of(pool, SystemPropertyKey::STATUS_UUID, Some(&value)).await
}

/// Writes a task's Status the way the Rust writers do: with its stored facts.
async fn set_status(pool: &PgPool, task: Uuid, status: StatusOption) -> Result<(), sqlx::Error> {
    let value = serde_json::json!({"type":"SelectOption", "value":[status.uuid()]});
    let facts = facts(pool, status).await?;
    sqlx::query!(
        "UPDATE entity_properties SET values = $1, status_option_group = $4, status_source_option_id = $5 WHERE entity_id = $2 AND entity_type = 'TASK' AND property_definition_id = $3",
        value,
        task.to_string(),
        SystemPropertyKey::STATUS_UUID,
        facts.group,
        facts.source_option_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batched_state_tracks_completion_reopening_and_deleted_blockers(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_, a, b) = seed(&pool).await?;
    let repository = PgTaskDependencyStateRepository::new(pool.clone());
    let states = repository.load(&[a, b]).await?;
    assert_eq!(
        states
            .iter()
            .find(|state| state.task_id == a)
            .unwrap()
            .open_blocker_ids,
        vec![b]
    );
    assert_eq!(
        states
            .iter()
            .find(|state| state.task_id == b)
            .unwrap()
            .dependent_ids,
        vec![a]
    );
    set_status(&pool, b, StatusOption::Completed).await?;
    assert!(repository.load(&[a]).await?[0].open_blocker_ids.is_empty());
    set_status(&pool, b, StatusOption::InProgress).await?;
    assert_eq!(repository.load(&[a]).await?[0].open_blocker_ids, vec![b]);
    set_status(&pool, b, StatusOption::Canceled).await?;
    assert!(repository.load(&[a]).await?[0].open_blocker_ids.is_empty());
    set_status(&pool, b, StatusOption::InProgress).await?;
    assert_eq!(repository.load(&[a]).await?[0].open_blocker_ids, vec![b]);
    sqlx::query!(
        "UPDATE \"Document\" SET \"deletedAt\" = NOW() WHERE id = $1",
        b.to_string()
    )
    .execute(&pool)
    .await?;
    assert!(repository.load(&[a]).await?[0].open_blocker_ids.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn storage_guard_covers_direct_and_bulk_status_writes_and_defaults_off(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, a, b) = seed(&pool).await?;
    set_status(&pool, a, StatusOption::Completed).await?;
    set_status(&pool, a, StatusOption::InProgress).await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    let error = set_status(&pool, a, StatusOption::Completed)
        .await
        .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().constraint(),
        Some("task_completion_blocked")
    );
    let value =
        serde_json::json!({"type":"SelectOption", "value":[StatusOption::Completed.uuid()]});
    let completed = facts(&pool, StatusOption::Completed).await?;
    let error = sqlx::query!("UPDATE entity_properties SET values = $1, status_option_group = $4, status_source_option_id = $5 WHERE entity_id = ANY($2) AND property_definition_id = $3", value, &[a.to_string()], SystemPropertyKey::STATUS_UUID, completed.group, completed.source_option_id)
        .execute(&pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().constraint(),
        Some("task_completion_blocked")
    );
    let repository = PgTaskDependencyStateRepository::new(pool.clone());
    assert_eq!(repository.load(&[a]).await?[0].open_blocker_ids, vec![b]);
    set_status(&pool, b, StatusOption::Canceled).await?;
    set_status(&pool, a, StatusOption::Completed).await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn completion_admission_serializes_with_blocker_reopen_in_both_orders(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, a, b) = seed(&pool).await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    for closed in [StatusOption::Completed, StatusOption::Canceled] {
        set_status(&pool, a, StatusOption::InProgress).await?;
        set_status(&pool, b, closed).await?;
        let mut complete = pool.begin().await?;
        let value =
            serde_json::json!({"type":"SelectOption", "value":[StatusOption::Completed.uuid()]});
        let stored = facts(&pool, StatusOption::Completed).await?;
        sqlx::query!(
            "UPDATE entity_properties SET values = $1, status_option_group = $4,
            status_source_option_id = $5 WHERE entity_id = $2
            AND entity_type = 'TASK' AND property_definition_id = $3",
            value,
            a.to_string(),
            SystemPropertyKey::STATUS_UUID,
            stored.group,
            stored.source_option_id,
        )
        .execute(&mut *complete)
        .await?;
        let error = set_status(&pool, b, StatusOption::InProgress)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("40001")
        );
        complete.commit().await?;
        set_status(&pool, b, StatusOption::InProgress).await?;

        set_status(&pool, a, StatusOption::InProgress).await?;
        set_status(&pool, b, closed).await?;
        let mut reopen = pool.begin().await?;
        let value =
            serde_json::json!({"type":"SelectOption", "value":[StatusOption::InProgress.uuid()]});
        let stored = facts(&pool, StatusOption::InProgress).await?;
        sqlx::query!(
            "UPDATE entity_properties SET values = $1, status_option_group = $4,
            status_source_option_id = $5 WHERE entity_id = $2
            AND entity_type = 'TASK' AND property_definition_id = $3",
            value,
            b.to_string(),
            SystemPropertyKey::STATUS_UUID,
            stored.group,
            stored.source_option_id,
        )
        .execute(&mut *reopen)
        .await?;
        let error = set_status(&pool, a, StatusOption::Completed)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().code().as_deref(),
            Some("40001")
        );
        reopen.commit().await?;
        let error = set_status(&pool, a, StatusOption::Completed)
            .await
            .unwrap_err();
        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some("task_completion_blocked")
        );
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn policy_toggle_and_completion_lock_in_both_orders(pool: PgPool) -> anyhow::Result<()> {
    let (team, a, b) = seed(&pool).await?;
    let mut toggle = pool.begin().await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&mut *toggle)
    .await?;
    let error = set_status(&pool, a, StatusOption::Completed)
        .await
        .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("40001")
    );
    toggle.commit().await?;
    assert_eq!(
        set_status(&pool, a, StatusOption::Completed)
            .await
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .constraint(),
        Some("task_completion_blocked")
    );

    set_status(&pool, b, StatusOption::Canceled).await?;
    let mut completion = pool.begin().await?;
    let value =
        serde_json::json!({"type":"SelectOption", "value":[StatusOption::Completed.uuid()]});
    let stored = facts(&pool, StatusOption::Completed).await?;
    sqlx::query!("UPDATE entity_properties SET values = $1, status_option_group = $4, status_source_option_id = $5 WHERE entity_id = $2 AND property_definition_id = $3",
        value, a.to_string(), SystemPropertyKey::STATUS_UUID, stored.group, stored.source_option_id)
        .execute(&mut *completion).await?;
    let mut concurrent_toggle = pool.begin().await?;
    sqlx::query!("SET LOCAL lock_timeout = '100ms'")
        .execute(&mut *concurrent_toggle)
        .await?;
    let error = sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = FALSE WHERE id = $1",
        team
    )
    .execute(&mut *concurrent_toggle)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("55P03")
    );
    concurrent_toggle.rollback().await?;
    completion.commit().await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = FALSE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pinned_personal_policy_ignores_new_team_sharing(pool: PgPool) -> anyhow::Result<()> {
    let (team, _, blocker) = seed(&pool).await?;
    let task = Uuid::now_v7();
    sqlx::query!("INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Private task', 'macro|owner@example.com')", task.to_string()).execute(&pool).await?;
    sqlx::query!(
        "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
        task.to_string()
    )
    .execute(&pool)
    .await?;
    sqlx::query!("SELECT bind_task_catalog($1)", task.to_string())
        .fetch_one(&pool)
        .await?;
    let scope = sqlx::query!(
        "SELECT scope_kind, scope_user_id FROM resolve_task_policy_scope($1)",
        task
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(scope.scope_kind.as_deref(), Some("personal"));
    assert_eq!(
        scope.scope_user_id.as_deref(),
        Some("macro|owner@example.com")
    );
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id) VALUES ($1, $2, 'TASK', $3)",
        Uuid::now_v7(), task.to_string(), SystemPropertyKey::DEPENDS_ON_UUID).execute(&pool).await?;
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id) VALUES ($1, $2, 'TASK', $3)",
        Uuid::now_v7(), task.to_string(), SystemPropertyKey::STATUS_UUID).execute(&pool).await?;
    task_dependency_queries::link(
        &pool,
        task,
        SystemPropertyKey::DEPENDS_ON_UUID,
        vec![],
        vec![blocker],
    )
    .await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'document', $2, 'team', 'view')", task, team.to_string()).execute(&pool).await?;
    assert!(
        !PgTaskDependencyStateRepository::new(pool.clone())
            .load(&[task])
            .await?[0]
            .completion_policy_enabled
    );
    set_status(&pool, task, StatusOption::Completed).await?;
    set_status(&pool, task, StatusOption::InProgress).await?;
    sqlx::query!("UPDATE \"User\" SET prevent_completing_blocked_tasks = TRUE WHERE id = 'macro|owner@example.com'").execute(&pool).await?;
    assert_eq!(
        set_status(&pool, task, StatusOption::Completed)
            .await
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .constraint(),
        Some("task_completion_blocked")
    );
    Ok(())
}
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn missing_binding_refuses_blocked_completion_without_binding_unblocked_creation(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_, _, blocker) = seed(&pool).await?;
    let task = Uuid::now_v7();
    sqlx::query!("INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Legacy task', 'macro|owner@example.com')", task.to_string()).execute(&pool).await?;
    let dependent_property = Uuid::now_v7();
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id) VALUES ($1, $2, 'TASK', $3)", dependent_property, task.to_string(), SystemPropertyKey::DEPENDS_ON_UUID).execute(&pool).await?;
    let completed =
        serde_json::json!({"type":"SelectOption", "value":[StatusOption::Completed.uuid()]});
    let stored = facts(&pool, StatusOption::Completed).await?;
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, status_option_group, status_source_option_id) VALUES ($1, $2, 'TASK', $3, $4, $5, $6)",
        Uuid::now_v7(), task.to_string(), SystemPropertyKey::STATUS_UUID, completed, stored.group, stored.source_option_id).execute(&pool).await?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM task_catalog_bindings WHERE document_id = $1",
            task.to_string()
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    set_status(&pool, task, StatusOption::InProgress).await?;
    let inverse = sqlx::query_scalar!(
        "SELECT id FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
        blocker.to_string(),
        SystemPropertyKey::BLOCKING_UUID
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query!("INSERT INTO task_dependency_edges (dependent_task_id, blocker_task_id, dependent_property_id, blocking_property_id) VALUES ($1, $2, $3, $4)", task, blocker, dependent_property, inverse).execute(&pool).await?;
    assert_eq!(
        set_status(&pool, task, StatusOption::Completed)
            .await
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .constraint(),
        Some("task_catalog_binding_missing")
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM task_catalog_bindings WHERE document_id = $1",
            task.to_string()
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleted_team_controller_defaults_off_without_switching_scope(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, task, _) = seed(&pool).await?;
    sqlx::query!("UPDATE \"User\" SET prevent_completing_blocked_tasks = TRUE WHERE id = 'macro|owner@example.com'").execute(&pool).await?;
    sqlx::query!("DELETE FROM team WHERE id = $1", team)
        .execute(&pool)
        .await?;
    let policy = sqlx::query!(
        "SELECT scope, team_id, enabled FROM resolve_task_completion_policy($1)",
        task
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(policy.scope.as_deref(), Some("team"));
    assert_eq!(policy.team_id, Some(team));
    assert_eq!(policy.enabled, Some(false));
    set_status(&pool, task, StatusOption::Completed).await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn missing_personal_controller_does_not_switch_to_team_policy(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, _, blocker) = seed(&pool).await?;
    let task = Uuid::now_v7();
    sqlx::query!("INSERT INTO \"Document\" (id, name, owner) VALUES ($1, 'Orphaned task', 'macro|removed@example.com')", task.to_string()).execute(&pool).await?;
    sqlx::query!(
        "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
        task.to_string()
    )
    .execute(&pool)
    .await?;
    sqlx::query!("SELECT bind_task_catalog($1)", task.to_string())
        .fetch_one(&pool)
        .await?;
    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'document', $2, 'team', 'view')", task, team.to_string()).execute(&pool).await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    let policy = sqlx::query!(
        "SELECT scope, enabled FROM resolve_task_completion_policy($1)",
        task
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(policy.scope.as_deref(), Some("personal"));
    assert_eq!(policy.enabled, Some(false));
    let dependent_property = Uuid::now_v7();
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id) VALUES ($1, $2, 'TASK', $3)", dependent_property, task.to_string(), SystemPropertyKey::DEPENDS_ON_UUID).execute(&pool).await?;
    let inverse = sqlx::query_scalar!(
        "SELECT id FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
        blocker.to_string(),
        SystemPropertyKey::BLOCKING_UUID
    )
    .fetch_one(&pool)
    .await?;
    sqlx::query!("INSERT INTO task_dependency_edges (dependent_task_id, blocker_task_id, dependent_property_id, blocking_property_id) VALUES ($1, $2, $3, $4)", task, blocker, dependent_property, inverse).execute(&pool).await?;
    let completed =
        serde_json::json!({"type":"SelectOption", "value":[StatusOption::Completed.uuid()]});
    let stored = facts(&pool, StatusOption::Completed).await?;
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, status_option_group, status_source_option_id) VALUES ($1, $2, 'TASK', $3, $4, $5, $6)", Uuid::now_v7(), task.to_string(), SystemPropertyKey::STATUS_UUID, completed, stored.group, stored.source_option_id).execute(&pool).await?;
    Ok(())
}

mod completion;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn updated_roots_require_explicit_task_subtype_but_deletions_keep_adjacency(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_, a, b) = seed(&pool).await?;
    let repository = PgTaskDependencyStateRepository::new(pool.clone());
    sqlx::query!(
        "DELETE FROM document_sub_type WHERE document_id = ANY($1)",
        &[a.to_string(), b.to_string()]
    )
    .execute(&pool)
    .await?;
    // Missing subtype must not count as a task, even with historical edges.
    assert!(repository.neighbors(&[a, b], true).await?.is_empty());
    sqlx::query!("INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task'), ($2, 'snippet')", a.to_string(), b.to_string()).execute(&pool).await?;
    assert_eq!(repository.neighbors(&[a, b], true).await?, vec![b]);
    assert!(repository.neighbors(&[b], true).await?.is_empty());
    sqlx::query!(
        "DELETE FROM document_sub_type WHERE document_id = $1",
        a.to_string()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE \"Document\" SET \"deletedAt\" = NOW() WHERE id = $1",
        a.to_string()
    )
    .execute(&pool)
    .await?;
    // Lifecycle and property fanout does not depend on subtype or live roots.
    assert_eq!(repository.neighbors(&[a], false).await?, vec![b]);
    assert_eq!(repository.neighbors(&[b], false).await?, vec![a]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn neighbor_pool_preserves_options_and_enforces_server_deadline(
    pool: PgPool,
) -> anyhow::Result<()> {
    let options = (*pool.connect_options())
        .clone()
        .application_name("b11-neighbor-timeout")
        .options([("statement_timeout", "1s"), ("search_path", "public")]);
    let source = PgPoolOptions::new().connect_lazy_with(options);
    let repository = PgTaskDependencyStateRepository::new(source.clone());
    assert_eq!(repository.neighbor_pool.size(), 0);
    assert_eq!(repository.neighbor_pool.options().get_max_connections(), 2);
    assert_eq!(repository.neighbor_pool.options().get_min_connections(), 0);
    let settings = sqlx::query!("SELECT current_setting('statement_timeout') AS \"timeout!\", current_setting('application_name') AS \"application!\", current_setting('search_path') AS \"search_path!\"")
        .fetch_one(&repository.neighbor_pool).await?;
    assert_eq!(settings.timeout, "10s");
    assert_eq!(settings.application, "b11-neighbor-timeout");
    assert_eq!(settings.search_path, "public");
    let mut lock = pool.begin().await?;
    sqlx::query!("LOCK TABLE task_dependency_edges IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await?;
    let start = std::time::Instant::now();
    let error = repository
        .neighbors(&[Uuid::now_v7()], false)
        .await
        .unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<sqlx::Error>()
            .unwrap()
            .as_database_error()
            .unwrap()
            .code()
            .as_deref(),
        Some("57014")
    );
    eprintln!(
        "neighbor server timeout: SQLSTATE 57014 after {:?}; startup statement_timeout=10s",
        start.elapsed()
    );
    assert!(start.elapsed() >= std::time::Duration::from_secs(9));
    lock.rollback().await?;
    assert!(
        repository
            .neighbors(&[Uuid::now_v7()], false)
            .await?
            .is_empty()
    );
    repository.neighbor_pool.close().await;
    source.close().await;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn neighbors_do_not_truncate_historical_adjacency(pool: PgPool) -> anyhow::Result<()> {
    let root = Uuid::now_v7();
    let endpoints = (0..5001).map(|_| Uuid::now_v7()).collect::<Vec<_>>();
    let mut fixture = pool.begin().await?;
    // Reproduce pre-cap historical data without invoking current admission triggers.
    sqlx::query!("SET LOCAL session_replication_role = replica")
        .execute(&mut *fixture)
        .await?;
    sqlx::query!("INSERT INTO task_dependency_edges (dependent_task_id, blocker_task_id, dependent_property_id, blocking_property_id) SELECT $1, id, $3, $4 FROM unnest($2::uuid[]) endpoint(id)", root, &endpoints, Uuid::now_v7(), Uuid::now_v7()).execute(&mut *fixture).await?;
    fixture.commit().await?;
    let repository = PgTaskDependencyStateRepository::new(pool);
    let mut actual = repository.neighbors(&[root], false).await?;
    actual.sort();
    let mut expected = endpoints;
    expected.sort();
    assert_eq!(actual, expected);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pinned_team_policy_ignores_sharing_and_recipient_teams(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, task, _) = seed(&pool).await?;
    let repository = PgTaskDependencyStateRepository::new(pool.clone());
    let owner = "macro|owner@example.com";
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND entity_type = 'document'",
        task
    )
    .execute(&pool)
    .await?;
    assert!(repository.load(&[task]).await?[0].completion_policy_enabled);
    let blocked = set_status(&pool, task, StatusOption::Completed)
        .await
        .unwrap_err();
    assert_eq!(
        blocked.as_database_error().unwrap().constraint(),
        Some("task_completion_blocked")
    );

    // Membership and task numbering cannot change a pinned controller.
    sqlx::query!(
        "INSERT INTO team_task (team_id, document_id, task_num) VALUES ($1, $2, 1)",
        team,
        task.to_string()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = FALSE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE \"User\" SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        owner
    )
    .execute(&pool)
    .await?;
    assert!(!repository.load(&[task]).await?[0].completion_policy_enabled);
    set_status(&pool, task, StatusOption::Completed).await?;
    set_status(&pool, task, StatusOption::InProgress).await?;

    let recipient = Uuid::now_v7();
    let recipient_owner = "macro|recipient@example.com";
    let recipient_user = Uuid::now_v7();
    sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'recipient@example.com', 'recipient@example.com', 'cus_recipient')", recipient_user).execute(&pool).await?;
    sqlx::query!(
        "INSERT INTO \"User\" (id, email, macro_user_id) VALUES ($1, 'recipient@example.com', $2)",
        recipient_owner,
        recipient_user
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Recipient team', $2)",
        recipient,
        recipient_owner
    )
    .execute(&pool)
    .await?;
    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'document', $2, 'team', 'view')", task, recipient.to_string())
        .execute(&pool).await?;
    assert!(!repository.load(&[task]).await?[0].completion_policy_enabled);
    set_status(&pool, task, StatusOption::Completed).await?;
    set_status(&pool, task, StatusOption::InProgress).await?;
    sqlx::query!(
        "DELETE FROM team_user WHERE team_id = $1 AND user_id = $2",
        team,
        owner
    )
    .execute(&pool)
    .await?;
    assert!(!repository.load(&[task]).await?[0].completion_policy_enabled);
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    assert!(repository.load(&[task]).await?[0].completion_policy_enabled);
    assert_eq!(
        set_status(&pool, task, StatusOption::Completed)
            .await
            .unwrap_err()
            .as_database_error()
            .unwrap()
            .constraint(),
        Some("task_completion_blocked")
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn task_settings_guard_member_writes_and_scope_changes(pool: PgPool) -> anyhow::Result<()> {
    use crate::task_settings::PgTaskSettingsRepository;
    use properties_core::task_settings::{
        TaskSettingsError, TaskSettingsScope, TaskSettingsService,
    };

    let owner = "macro|settings-owner@example.com";
    let member = "macro|settings-member@example.com";
    let owner_id = Uuid::now_v7();
    let member_id = Uuid::now_v7();
    let team = Uuid::now_v7();
    for (user, id) in [(owner, owner_id), (member, member_id)] {
        sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)", id, user, id.to_string()).execute(&pool).await?;
        sqlx::query!(
            "INSERT INTO \"User\" (id, email, macro_user_id) VALUES ($1, $1, $2)",
            user,
            id
        )
        .execute(&pool)
        .await?;
    }
    let service = TaskSettingsService::new(PgTaskSettingsRepository::new(pool.clone()));
    let personal = service.read(member, false).await?;
    assert_eq!(personal.personal.scope, TaskSettingsScope::Personal);
    assert!(personal.team.is_none());
    assert!(personal.personal.can_edit);
    service
        .patch(member, false, TaskSettingsScope::Personal, None, true)
        .await?;

    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Settings team', $2)",
        team,
        owner
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')",
        team,
        owner
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        team,
        member
    )
    .execute(&pool)
    .await?;
    let settings = service.read(member, false).await?;
    assert!(settings.personal.prevent_completing_blocked_tasks);
    assert!(settings.personal.can_edit);
    let member_team = settings.team.as_ref().unwrap();
    assert_eq!(member_team.team_id, Some(team));
    assert_eq!(member_team.team_name.as_deref(), Some("Settings team"));
    assert!(!member_team.can_edit);
    service
        .patch(member, false, TaskSettingsScope::Personal, None, false)
        .await?;
    assert!(
        !service
            .read(member, false)
            .await?
            .personal
            .prevent_completing_blocked_tasks
    );
    assert!(matches!(
        service
            .patch(member, false, TaskSettingsScope::Team, Some(team), true)
            .await,
        Err(TaskSettingsError::Forbidden)
    ));
    assert!(matches!(
        service
            .patch(member, true, TaskSettingsScope::Personal, None, true)
            .await,
        Err(TaskSettingsError::Forbidden)
    ));
    assert!(!service.read(member, true).await?.personal.can_edit);
    assert!(matches!(
        service
            .patch(owner, true, TaskSettingsScope::Team, Some(team), true)
            .await,
        Err(TaskSettingsError::Forbidden)
    ));
    assert!(matches!(
        service
            .patch(
                owner,
                false,
                TaskSettingsScope::Team,
                Some(Uuid::now_v7()),
                true
            )
            .await,
        Err(TaskSettingsError::Conflict)
    ));

    service
        .patch(owner, false, TaskSettingsScope::Team, Some(team), true)
        .await?;
    assert!(
        service
            .read(member, false)
            .await?
            .team
            .unwrap()
            .prevent_completing_blocked_tasks
    );
    sqlx::query!(
        "UPDATE team_user SET team_role = 'admin' WHERE team_id = $1 AND user_id = $2",
        team,
        member
    )
    .execute(&pool)
    .await?;
    assert!(service.read(member, false).await?.team.unwrap().can_edit);
    service
        .patch(member, false, TaskSettingsScope::Team, Some(team), false)
        .await?;
    sqlx::query!(
        "DELETE FROM team_user WHERE team_id = $1 AND user_id = $2",
        team,
        member
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        service
            .patch(member, false, TaskSettingsScope::Team, Some(team), true)
            .await,
        Err(TaskSettingsError::Conflict)
    ));
    assert!(service.read(member, false).await?.team.is_none());
    assert!(service.read(member, false).await?.personal.can_edit);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn task_settings_borrowed_transaction_rolls_back_and_commits(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::task_settings::PgTaskSettingsRepository;
    use properties_core::task_settings::TaskSettingsScope;

    let (team, _, _) = seed(&pool).await?;
    let owner = "macro|owner@example.com";
    let mut transaction = pool.begin().await?;
    sqlx::query!("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!("SET LOCAL lock_timeout = '2s'")
        .execute(&mut *transaction)
        .await?;
    assert!(
        PgTaskSettingsRepository::update_in_transaction(
            &mut transaction,
            owner,
            TaskSettingsScope::Personal,
            None,
            true,
        )
        .await?
    );
    assert!(
        PgTaskSettingsRepository::update_in_transaction(
            &mut transaction,
            owner,
            TaskSettingsScope::Team,
            Some(team),
            true,
        )
        .await?
    );
    transaction.rollback().await?;

    let personal = sqlx::query_scalar!(
        "SELECT prevent_completing_blocked_tasks FROM \"User\" WHERE id = $1",
        owner
    )
    .fetch_one(&pool)
    .await?;
    let team_enabled = sqlx::query_scalar!(
        "SELECT prevent_completing_blocked_tasks FROM team WHERE id = $1",
        team
    )
    .fetch_one(&pool)
    .await?;
    assert!(!personal);
    assert!(!team_enabled);

    let mut transaction = pool.begin().await?;
    sqlx::query!("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!("SET LOCAL lock_timeout = '2s'")
        .execute(&mut *transaction)
        .await?;
    assert!(
        PgTaskSettingsRepository::update_in_transaction(
            &mut transaction,
            owner,
            TaskSettingsScope::Personal,
            None,
            true,
        )
        .await?
    );
    assert!(
        PgTaskSettingsRepository::update_in_transaction(
            &mut transaction,
            owner,
            TaskSettingsScope::Team,
            Some(team),
            true,
        )
        .await?
    );
    transaction.commit().await?;

    let personal = sqlx::query_scalar!(
        "SELECT prevent_completing_blocked_tasks FROM \"User\" WHERE id = $1",
        owner
    )
    .fetch_one(&pool)
    .await?;
    let team_enabled = sqlx::query_scalar!(
        "SELECT prevent_completing_blocked_tasks FROM team WHERE id = $1",
        team
    )
    .fetch_one(&pool)
    .await?;
    assert!(personal);
    assert!(team_enabled);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn completed_group_extends_the_locked_guard(pool: PgPool) -> anyhow::Result<()> {
    let (team, task, blocker) = seed(&pool).await?;
    sqlx::query!(
        "UPDATE team SET prevent_completing_blocked_tasks = TRUE WHERE id = $1",
        team
    )
    .execute(&pool)
    .await?;
    set_status(&pool, task, StatusOption::Canceled).await?;
    set_status(&pool, task, StatusOption::InProgress).await?;

    // Another option in the completed group is a completion too: the guard
    // reads the stored group, not a fixed list of options.
    sqlx::query!(
        "UPDATE property_options SET option_group = 'completed' WHERE id = $1",
        StatusOption::CANCELED_UUID
    )
    .execute(&pool)
    .await?;
    let error = set_status(&pool, task, StatusOption::Canceled)
        .await
        .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().constraint(),
        Some("task_completion_blocked")
    );
    set_status(&pool, blocker, StatusOption::Completed).await?;
    set_status(&pool, task, StatusOption::Canceled).await?;
    Ok(())
}
