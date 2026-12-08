use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use system_properties_core::model::SystemPropertyKey;

fn assignment() -> PropertyValue {
    PropertyValue::EntityRef(vec![EntityReference::new(
        bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
        EntityType::User,
    )])
}

#[test]
fn malformed_stored_values_have_a_typed_error_and_preserve_the_decode_failure() {
    for value in [
        serde_json::json!({"type": "Unknown", "value": []}),
        serde_json::json!({"type": "EntityReference", "value": "legacy"}),
        serde_json::json!({"type": "EntityReference", "value": [{}]}),
    ] {
        let error = decode_stored_property_value(Some(value)).unwrap_err();
        assert!(error.is::<InvalidStoredPropertyValue>());
        assert!(error.is::<serde_json::Error>());
    }
    assert_eq!(decode_stored_property_value(None).unwrap(), None);
    assert_eq!(
        decode_stored_property_value(Some(serde_json::Value::Null)).unwrap(),
        None
    );
    assert_eq!(
        decode_stored_property_value(Some(serde_json::to_value(assignment()).unwrap())).unwrap(),
        Some(assignment())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn inheritance_rejects_non_reference_values_without_overwriting_them(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let invalid = Some(PropertyValue::Str("legacy assignees".to_string()));
    upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        invalid.clone(),
    )
    .await?;

    let error = add_agent_assignee_unless_assigned(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        EntityReference::new(
            bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
            EntityType::User,
        ),
    )
    .await
    .unwrap_err();
    assert!(error.is::<InvalidStoredPropertyValue>());

    let repaired = upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        Some(assignment()),
    )
    .await?;
    assert_eq!(repaired.previous_value, invalid);
    assert_eq!(repaired.value, Some(assignment()));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn attaching_keeps_a_value_stored_first(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let assignees = SystemPropertyKey::ASSIGNEES_UUID;
    assert!(attach_entity_property_if_absent(&pool, &task_id, EntityType::Task, assignees).await?);
    assert!(!attach_entity_property_if_absent(&pool, &task_id, EntityType::Task, assignees).await?);

    let other_task = Uuid::now_v7().to_string();
    upsert_entity_property(
        &pool,
        &other_task,
        EntityType::Task,
        assignees,
        Some(assignment()),
    )
    .await?;
    assert!(
        !attach_entity_property_if_absent(&pool, &other_task, EntityType::Task, assignees).await?
    );
    let stored =
        get_entity_property_values(&pool, &other_task, EntityType::Task, &[assignees]).await?;
    assert_eq!(stored.get(&assignees), Some(&assignment()));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_inherited_agent_joins_the_people_already_assigned(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let human = EntityReference::new("macro|owner@example.com", EntityType::User);
    let teammate = EntityReference::new("macro|teammate@example.com", EntityType::User);
    let codex = EntityReference::new(
        bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
        EntityType::User,
    );
    let existing = PropertyValue::EntityRef(vec![human.clone(), teammate.clone()]);
    upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        Some(existing.clone()),
    )
    .await?;

    let inherited = add_agent_assignee_unless_assigned(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        codex.clone(),
    )
    .await?
    .expect("a task without an agent gets one");
    let combined = Some(PropertyValue::EntityRef(vec![human, teammate, codex]));
    assert_eq!(inherited.previous_value, Some(existing));
    assert_eq!(inherited.value, combined);

    // Inheriting again finds the agent and writes nothing.
    let repeated = add_agent_assignee_unless_assigned(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        EntityReference::new(
            bot_id::MACRO_NEW_BOT_ID.into_storage_id().as_ref(),
            EntityType::User,
        ),
    )
    .await?;
    assert!(repeated.is_none());
    let stored = get_entity_property_values(
        &pool,
        &task_id,
        EntityType::Task,
        &[SystemPropertyKey::ASSIGNEES_UUID],
    )
    .await?;
    assert_eq!(
        stored.get(&SystemPropertyKey::ASSIGNEES_UUID),
        combined.as_ref()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_task_with_its_own_agent_keeps_it(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let own = PropertyValue::EntityRef(vec![
        EntityReference::new("macro|owner@example.com", EntityType::User),
        EntityReference::new(
            bot_id::MACRO_NEW_BOT_ID.into_storage_id().as_ref(),
            EntityType::User,
        ),
    ]);
    let written = upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        Some(own.clone()),
    )
    .await?;

    let inherited = add_agent_assignee_unless_assigned(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        EntityReference::new(
            bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
            EntityType::User,
        ),
    )
    .await?;
    assert!(inherited.is_none());
    let updated_at = sqlx::query_scalar!(
        "SELECT updated_at FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
        task_id,
        SystemPropertyKey::ASSIGNEES_UUID,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        updated_at, written.property.updated_at,
        "nothing is written"
    );
    let stored = get_entity_property_values(
        &pool,
        &task_id,
        EntityType::Task,
        &[SystemPropertyKey::ASSIGNEES_UUID],
    )
    .await?;
    assert_eq!(stored.get(&SystemPropertyKey::ASSIGNEES_UUID), Some(&own));
    Ok(())
}

/// Inheritance waits for an assignment in flight, then sees its agent.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_assigned_concurrently_is_kept(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    let own = PropertyValue::EntityRef(vec![EntityReference::new(
        bot_id::MACRO_NEW_BOT_ID.into_storage_id().as_ref(),
        EntityType::User,
    )]);
    upsert_entity_property_in_transaction(
        &mut tx,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        Some(own.clone()),
    )
    .await?;

    let writer_pool = pool.clone();
    let writer_task = task_id.clone();
    let writer = tokio::spawn(async move {
        add_agent_assignee_unless_assigned(
            &writer_pool,
            &writer_task,
            EntityType::Task,
            SystemPropertyKey::ASSIGNEES_UUID,
            EntityReference::new(
                bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
                EntityType::User,
            ),
        )
        .await
    });
    wait_for_blocked_writer(&pool, blocker).await?;
    tx.commit().await?;
    assert!(writer.await??.is_none());
    let stored = get_entity_property_values(
        &pool,
        &task_id,
        EntityType::Task,
        &[SystemPropertyKey::ASSIGNEES_UUID],
    )
    .await?;
    assert_eq!(stored.get(&SystemPropertyKey::ASSIGNEES_UUID), Some(&own));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn inherited_agents_merge_with_a_concurrent_assignment(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    let human = EntityReference::new("macro|owner@example.com", EntityType::User);
    let existing = PropertyValue::EntityRef(vec![human.clone()]);
    upsert_entity_property_in_transaction(
        &mut tx,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        Some(existing.clone()),
    )
    .await?;

    let writer_pool = pool.clone();
    let writer = tokio::spawn(async move {
        add_agent_assignee_unless_assigned(
            &writer_pool,
            &task_id,
            EntityType::Task,
            SystemPropertyKey::ASSIGNEES_UUID,
            EntityReference::new(
                bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
                EntityType::User,
            ),
        )
        .await
    });
    wait_for_blocked_writer(&pool, blocker).await?;
    tx.commit().await?;
    let inherited = writer.await??.expect("a person-only task gets the agent");
    assert_eq!(inherited.previous_value, Some(existing));
    assert_eq!(
        inherited.value,
        Some(PropertyValue::EntityRef(vec![
            human,
            EntityReference::new(
                bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
                EntityType::User
            ),
        ]))
    );
    Ok(())
}

async fn wait_for_blocked_writer(pool: &Pool<Postgres>, blocker: i32) -> anyhow::Result<()> {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let waiting = sqlx::query_scalar!(
                "SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND $1 = ANY(pg_blocking_pids(pid))) AS \"exists!\"",
                blocker,
            )
            .fetch_one(pool)
            .await?;
            if waiting {
                return Ok::<_, sqlx::Error>(());
            }
            tokio::task::yield_now().await;
        }
    })
    .await??;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_identical_assignments_report_only_one_new_assignment(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    for preattached in [false, true] {
        let task_id = Uuid::now_v7().to_string();
        if preattached {
            upsert_entity_property(
                &pool,
                &task_id,
                EntityType::Task,
                SystemPropertyKey::ASSIGNEES_UUID,
                None,
            )
            .await?;
        }

        let mut tx = pool.begin().await?;
        let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
            .fetch_one(&mut *tx)
            .await?;
        let first = upsert_entity_property_in_transaction(
            &mut tx,
            &task_id,
            EntityType::Task,
            SystemPropertyKey::ASSIGNEES_UUID,
            Some(assignment()),
        )
        .await?;

        let writer_pool = pool.clone();
        let writer = tokio::spawn(async move {
            upsert_entity_property(
                &writer_pool,
                &task_id,
                EntityType::Task,
                SystemPropertyKey::ASSIGNEES_UUID,
                Some(assignment()),
            )
            .await
        });
        // The second request must already be waiting before the first commits:
        // a pre-lock statement snapshot would still see the old empty value.
        wait_for_blocked_writer(&pool, blocker).await?;
        tx.commit().await?;
        let second = writer.await??;

        assert_eq!(first.previous_value, None, "preattached: {preattached}");
        assert_eq!(second.previous_value, Some(assignment()));
        assert_eq!(first.property.id, second.property.id);
        assert_eq!(first.value, second.value);
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn assignment_snapshot_waits_for_writers_using_only_row_locks(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::ASSIGNEES_UUID,
        Some(assignment()),
    )
    .await?;

    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    // Deletion takes only PostgreSQL's row lock, and releases the assignment.
    // The waiting assignment must observe that removal after it commits.
    sqlx::query!(
        "DELETE FROM entity_properties WHERE entity_id = $1 AND entity_type = $2",
        task_id,
        EntityType::Task as EntityType,
    )
    .execute(&mut *tx)
    .await?;

    let writer_pool = pool.clone();
    let writer = tokio::spawn(async move {
        upsert_entity_property(
            &writer_pool,
            &task_id,
            EntityType::Task,
            SystemPropertyKey::ASSIGNEES_UUID,
            Some(assignment()),
        )
        .await
    });
    wait_for_blocked_writer(&pool, blocker).await?;
    tx.commit().await?;
    let reassigned = writer.await??;

    assert_eq!(reassigned.previous_value, None);
    assert_eq!(reassigned.value, Some(assignment()));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_statement_sets_and_clears_a_property_across_entities(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let [first, second, third] = [(); 3].map(|_| Uuid::now_v7().to_string());
    let definition = SystemPropertyKey::ASSIGNEES_UUID;
    let mut tx = pool.begin().await?;
    let created = set_entity_values_in_transaction(
        &mut tx,
        EntityType::Task,
        definition,
        &[
            (first.clone(), Some(PropertyValue::Num(1.0))),
            (second.clone(), Some(PropertyValue::Num(2.0))),
        ],
    )
    .await?;
    assert_eq!(created, 2);
    // First changes, second is cleared, third is new.
    let changed = set_entity_values_in_transaction(
        &mut tx,
        EntityType::Task,
        definition,
        &[
            (first.clone(), Some(PropertyValue::Num(3.0))),
            (second.clone(), None),
            (third.clone(), Some(PropertyValue::Num(4.0))),
        ],
    )
    .await?;
    assert_eq!(changed, 3);
    let unchanged = set_entity_values_in_transaction(
        &mut tx,
        EntityType::Task,
        definition,
        &[
            (first.clone(), Some(PropertyValue::Num(3.0))),
            (third.clone(), Some(PropertyValue::Num(4.0))),
        ],
    )
    .await?;
    assert_eq!(unchanged, 0);

    let mut stored = entity_values_in_transaction(
        &mut tx,
        EntityType::Task,
        &[first.clone(), second, third.clone()],
        Some(&[definition]),
    )
    .await?;
    stored.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(
        stored,
        vec![
            (first, definition, PropertyValue::Num(3.0)),
            (third, definition, PropertyValue::Num(4.0)),
        ]
    );
    Ok(())
}
