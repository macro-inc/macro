use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use system_properties::SystemPropertyKey;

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
    let invalid = Some(PropertyValue::Str("legacy agent".to_string()));
    upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::AGENT_UUID,
        invalid.clone(),
    )
    .await?;

    let error = set_entity_property_if_empty(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::AGENT_UUID,
        assignment(),
    )
    .await
    .unwrap_err();
    assert!(error.is::<InvalidStoredPropertyValue>());

    let repaired = upsert_entity_property(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::AGENT_UUID,
        Some(assignment()),
    )
    .await?;
    assert_eq!(repaired.previous_value, invalid);
    assert_eq!(repaired.value, Some(assignment()));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_inherited_agent_fills_only_an_empty_agent(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let macro_agent = PropertyValue::EntityRef(vec![EntityReference::new(
        bot_id::MACRO_NEW_BOT_ID.into_storage_id().as_ref(),
        EntityType::User,
    )]);
    // No assignment, a cleared one, and an empty list are all empty.
    for existing in [
        None,
        Some(None),
        Some(Some(PropertyValue::EntityRef(vec![]))),
    ] {
        let task_id = Uuid::now_v7().to_string();
        if let Some(existing) = existing.clone() {
            upsert_entity_property(
                &pool,
                &task_id,
                EntityType::Task,
                SystemPropertyKey::AGENT_UUID,
                existing,
            )
            .await?;
        }
        let inherited = set_entity_property_if_empty(
            &pool,
            &task_id,
            EntityType::Task,
            SystemPropertyKey::AGENT_UUID,
            assignment(),
        )
        .await?
        .expect("an empty agent takes the inherited one");
        assert_eq!(inherited.previous_value, existing.flatten());
        assert_eq!(inherited.value, Some(assignment()));

        // Now that it has one, another inheritance leaves it.
        let kept = set_entity_property_if_empty(
            &pool,
            &task_id,
            EntityType::Task,
            SystemPropertyKey::AGENT_UUID,
            macro_agent.clone(),
        )
        .await?;
        assert!(kept.is_none());
        let stored = get_entity_property_values(
            &pool,
            &task_id,
            EntityType::Task,
            &[SystemPropertyKey::AGENT_UUID],
        )
        .await?;
        assert_eq!(
            stored.get(&SystemPropertyKey::AGENT_UUID),
            Some(&assignment())
        );
    }
    Ok(())
}

/// A pinned empty field attaches where the entity lacks it and leaves a
/// stored value, such as an inherited agent, as it is.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn attaching_an_empty_property_keeps_a_stored_value(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    set_entity_property_if_empty(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::AGENT_UUID,
        assignment(),
    )
    .await?
    .expect("an empty agent takes the inherited one");

    let attached = attach_entity_property_if_absent(
        &pool,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::AGENT_UUID,
    )
    .await?;
    assert!(!attached, "an assignment already exists");
    assert!(
        attach_entity_property_if_absent(
            &pool,
            &task_id,
            EntityType::Task,
            SystemPropertyKey::STATUS_UUID,
        )
        .await?,
        "an absent property is attached"
    );

    let stored = sqlx::query!(
        r#"
        SELECT property_definition_id, values AS "values: serde_json::Value"
        FROM entity_properties
        WHERE entity_id = $1 AND entity_type = 'TASK'
        "#,
        task_id,
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|row| (row.property_definition_id, row.values))
    .collect::<HashMap<_, _>>();
    assert_eq!(
        stored.get(&SystemPropertyKey::AGENT_UUID),
        Some(&Some(serde_json::to_value(assignment())?))
    );
    assert_eq!(
        stored.get(&SystemPropertyKey::STATUS_UUID),
        Some(&Some(serde_json::Value::Null)),
        "attached the way an upsert of no value stores it"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_inherited_agent_yields_to_a_concurrent_assignment(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let task_id = Uuid::now_v7().to_string();
    let mut tx = pool.begin().await?;
    let blocker = sqlx::query_scalar!("SELECT pg_backend_pid() AS \"pid!\"")
        .fetch_one(&mut *tx)
        .await?;
    upsert_entity_property_in_transaction(
        &mut tx,
        &task_id,
        EntityType::Task,
        SystemPropertyKey::AGENT_UUID,
        Some(assignment()),
    )
    .await?;

    let writer_pool = pool.clone();
    let writer_task = task_id.clone();
    let writer = tokio::spawn(async move {
        set_entity_property_if_empty(
            &writer_pool,
            &writer_task,
            EntityType::Task,
            SystemPropertyKey::AGENT_UUID,
            PropertyValue::EntityRef(vec![EntityReference::new(
                bot_id::MACRO_NEW_BOT_ID.into_storage_id().as_ref(),
                EntityType::User,
            )]),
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
        &[SystemPropertyKey::AGENT_UUID],
    )
    .await?;
    assert_eq!(
        stored.get(&SystemPropertyKey::AGENT_UUID),
        Some(&assignment())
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
