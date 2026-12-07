use super::*;
use properties_types::service::property_value::PropertyValue;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn no_edge_delta_repairs_dirty_primary_and_returns_canonical_value(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let a = Uuid::from_u128(0xabcdef);
    let b = Uuid::from_u128(0xfedcba);
    for id in [a, b] {
        task(&pool, id).await?;
    }
    for key in [
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID,
    ] {
        link(&pool, a, key, vec![], vec![b]).await?;
        // Reproduce dirty historical storage; JSON no longer mutates the graph.
        let mut tx = pool.begin().await?;
        sqlx::query!("UPDATE entity_properties SET values = $1 WHERE entity_id = $2 AND property_definition_id = $3",
            serde_json::json!({"type":"EntityReference","value":[
                {"entity_id":b.to_string().to_uppercase(),"entity_type":"TASK"},
                {"entity_id":b.to_string(),"entity_type":"TASK"}
            ]}), a.to_string(), key).execute(&mut *tx).await?;
        tx.commit().await?;
        let TaskDependencyLinkOutcome::Updated(snapshot, effects) =
            link(&pool, a, key, vec![b], vec![b]).await?
        else {
            anyhow::bail!("expected canonical repair");
        };
        assert!(effects.is_empty());
        assert!(
            matches!(snapshot.value, Some(PropertyValue::EntityRef(ref refs))
            if refs.len() == 1 && refs[0].entity_id == b.to_string())
        );
        let stored = sqlx::query_scalar!(
            "SELECT values FROM entity_properties WHERE id = $1",
            snapshot.property.id
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(
            stored,
            Some(
                serde_json::json!({"type":"EntityReference","value":[{"entity_id":b.to_string(),"entity_type":"TASK"}]})
            )
        );
        link(&pool, a, key, vec![b], vec![]).await?;
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn legacy_no_delta_normalizes_and_historical_cycles_allow_unrelated_removal(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let a = Uuid::from_u128(0xabcdef);
    let b = Uuid::from_u128(0xfedcba);
    let c = Uuid::from_u128(0x123abc);
    for id in [a, b, c] {
        task(&pool, id).await?;
    }
    link(
        &pool,
        a,
        SystemPropertyKey::DEPENDS_ON_UUID,
        vec![],
        vec![b, c],
    )
    .await?;
    // Historical direct cycles predate admission checks.
    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO task_dependency_edges SELECT $1, $2, d.id, i.id
        FROM entity_properties d CROSS JOIN entity_properties i
        WHERE d.entity_id = $3 AND d.property_definition_id = $5
        AND i.entity_id = $4 AND i.property_definition_id = $6",
        b,
        a,
        b.to_string(),
        a.to_string(),
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    // Clear an unrelated historical edge through the graph-backed replacement API.
    link(
        &pool,
        a,
        SystemPropertyKey::DEPENDS_ON_UUID,
        vec![b, c],
        vec![b],
    )
    .await?;
    for key in [
        SystemPropertyKey::DEPENDS_ON_UUID,
        SystemPropertyKey::BLOCKING_UUID,
    ] {
        let target = if key == SystemPropertyKey::DEPENDS_ON_UUID {
            a
        } else {
            b
        };
        let endpoint = if target == a { b } else { a };
        let dirty = serde_json::json!({"type":"EntityReference","value":[
            {"entity_id":endpoint.to_string().to_uppercase(),"entity_type":"TASK"},
            {"entity_id":endpoint.to_string(),"entity_type":"TASK"}
        ]});
        sqlx::query!("UPDATE entity_properties SET values = $1 WHERE entity_id = $2 AND property_definition_id = $3",
            dirty, target.to_string(), key).execute(&pool).await?;
        link(&pool, target, key, vec![endpoint], vec![endpoint]).await?;
        let stored = sqlx::query_scalar!("SELECT values FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
            target.to_string(),key).fetch_one(&pool).await?;
        assert_eq!(
            stored,
            Some(
                serde_json::json!({"type":"EntityReference","value":[{"entity_id":endpoint.to_string(),"entity_type":"TASK"}]})
            )
        );
    }
    let mut connection = pool.acquire().await?;
    assert_eq!(
        targets(&mut connection, a, SystemPropertyKey::DEPENDS_ON_UUID).await?,
        vec![b]
    );
    assert_eq!(
        targets(&mut connection, b, SystemPropertyKey::DEPENDS_ON_UUID).await?,
        vec![a]
    );
    Ok(())
}

#[sqlx::test(migrations = false)]
async fn legacy_backfill_retries_batches_and_recovers_dense_projections_on_a_fresh_connection(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use sqlx::Connection;
    // Upgrade a pristine database: dropping the pre-migrated template's full
    // schema itself exceeds default lock-table capacity, unrelated to graph locks.
    let database = format!("dependency_upgrade_{}", Uuid::now_v7().simple());
    sqlx::raw_sql(&format!("CREATE DATABASE {database} TEMPLATE template0"))
        .execute(&pool)
        .await?;
    let legacy = sqlx::postgres::PgPoolOptions::new()
        .connect_with((*pool.connect_options()).clone().database(&database))
        .await?;
    let result: anyhow::Result<()> = async {
    let pool = legacy.clone();
    let before_graph = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(MACRO_DB_MIGRATIONS.iter()
            .filter(|migration| migration.version < 20261122044210).cloned().collect()),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    before_graph.run(&pool).await?;
    let root = Uuid::now_v7();
    let root_assignment = Uuid::now_v7();
    let targets = (0..10_001).map(|_| Uuid::now_v7()).collect::<Vec<_>>();
    let assignments = targets.iter().map(|_| Uuid::now_v7()).collect::<Vec<_>>();
    let target_names = targets.iter().map(ToString::to_string).collect::<Vec<_>>();
    let missing = Uuid::now_v7();
    let mut refs = targets.iter().map(|id| serde_json::json!({
        "entity_type":"TASK", "entity_id":id.to_string()
    })).collect::<Vec<_>>();
    refs.extend([
        serde_json::json!({"entity_type":"TASK", "entity_id":missing.to_string()}),
        serde_json::json!({"entity_type":"DOCUMENT", "entity_id":targets[0].to_string()}),
        serde_json::json!({"entity_type":"TASK", "entity_id":"invalid"}),
        serde_json::json!({"entity_type":"TASK", "entity_id":root.to_string()}),
    ]);
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES ($1, $2, 'TASK', $3, $4)", root_assignment, root.to_string(),
        SystemPropertyKey::DEPENDS_ON_UUID,
        serde_json::json!({"type":"EntityReference", "value":refs}))
        .execute(&pool).await?;
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id)
        SELECT assignment, task, 'TASK', $3 FROM unnest($1::uuid[], $2::text[]) input(assignment, task)",
        &assignments, &target_names, SystemPropertyKey::DEPENDS_ON_UUID)
        .execute(&pool).await?;
    let invalid_source = Uuid::now_v7();
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
        VALUES ($1, 'invalid-source', 'TASK', $2, $3)", invalid_source,
        SystemPropertyKey::DEPENDS_ON_UUID,
        serde_json::json!({"type":"EntityReference", "value":[{
            "entity_type":"TASK", "entity_id":targets[0].to_string()
        }]})).execute(&pool).await?;
    let with_graph = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(MACRO_DB_MIGRATIONS.iter()
            .filter(|migration| migration.version <= 20261122044257).cloned().collect()),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    with_graph.run(&pool).await?;
    // Sequence increments survive failed subtransactions. First force an internal
    // retry, then fail a later batch after the dense source committed.
    sqlx::raw_sql("CREATE SEQUENCE dependency_backfill_attempts;
        CREATE FUNCTION fail_dependency_backfill_batch() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE attempt bigint;
        BEGIN
          attempt := nextval('dependency_backfill_attempts');
          IF attempt = 1 THEN RAISE EXCEPTION USING ERRCODE = '40001'; END IF;
          IF attempt = 3 THEN RAISE EXCEPTION USING ERRCODE = 'XX001'; END IF;
          RETURN NULL;
        END $$;
        CREATE TRIGGER fail_dependency_backfill_batch BEFORE INSERT ON task_dependency_edges
        FOR EACH STATEMENT EXECUTE FUNCTION fail_dependency_backfill_batch();")
        .execute(&pool).await?;
    let mut first = sqlx::PgConnection::connect_with(pool.connect_options().as_ref()).await?;
    let error = sqlx::raw_sql("CALL backfill_task_dependency_edges()")
        .execute(&mut first).await.unwrap_err();
    assert_eq!(error.as_database_error().and_then(|error| error.code()).as_deref(), Some("XX001"));
    first.close().await?;
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM task_dependency_edges")
        .fetch_one(&pool).await?, Some(10_001));
    let mut next = sqlx::PgConnection::connect_with(pool.connect_options().as_ref()).await?;
    sqlx::raw_sql("CALL backfill_task_dependency_edges()").execute(&mut next).await?;
    next.close().await?;
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM task_dependency_edges")
        .fetch_one(&pool).await?, Some(10_001));
    let value = sqlx::query_scalar!("SELECT values FROM entity_properties WHERE id = $1", root_assignment)
        .fetch_one(&pool).await?.unwrap();
    assert_eq!(value["value"].as_array().unwrap().len(), 10_001);
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM entity_properties
        WHERE property_definition_id = $1 AND values->'value' @> $2::jsonb",
        SystemPropertyKey::BLOCKING_UUID,
        serde_json::json!([{"entity_type":"TASK", "entity_id":root.to_string()}]))
        .fetch_one(&pool).await?, Some(10_001));
    assert_eq!(sqlx::query_scalar!("SELECT values FROM entity_properties WHERE id = $1", invalid_source)
        .fetch_one(&pool).await?, None);
    let mut tx = pool.begin().await?;
    lock_endpoints(&mut tx, &targets).await?;
    let locks = sqlx::query_scalar!("SELECT count(*) FROM pg_locks
        WHERE pid = pg_backend_pid() AND locktype = 'advisory' AND classid = 1413567307")
        .fetch_one(&mut *tx).await?.unwrap();
    assert!(locks > 0 && locks <= 1024);
    tx.rollback().await?;
    sqlx::raw_sql("DROP TRIGGER fail_dependency_backfill_batch ON task_dependency_edges;
        DROP FUNCTION fail_dependency_backfill_batch(); DROP SEQUENCE dependency_backfill_attempts;")
        .execute(&pool).await?;
    MACRO_DB_MIGRATIONS.run(&pool).await?;
    Ok(())
    }.await;
    legacy.close().await;
    sqlx::raw_sql(&format!("DROP DATABASE {database}"))
        .execute(&pool)
        .await?;
    result
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bulk_option_rejection_preserves_graph_and_json_without_the_bridge(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use properties_core::error::PropertiesErr;
    use properties_core::model::{EditReceipt, EntityPropertyOptionUpdate, ViewReceipt};
    use properties_core::ports::{MockNotificationService, MockPermissionService};
    use properties_core::{PropertiesService, PropertiesServiceImpl};

    let bridge_removed = sqlx::query_scalar!(
        "SELECT NOT EXISTS (SELECT 1 FROM pg_trigger
             WHERE tgrelid = 'entity_properties'::regclass
               AND tgname = 'task_dependency_json_changed')
             AND to_regprocedure('sync_legacy_task_dependency_write()') IS NULL AS \"removed!\""
    )
    .fetch_one(&pool)
    .await?;
    assert!(bridge_removed);
    let user = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ($1, 'dependency@example.com', 'dependency@example.com', 'cus_placeholder')",
        user,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO \"User\" (id, email, macro_user_id)
         VALUES ('macro|dependency@example.com', 'dependency@example.com', $1)",
        user,
    )
    .execute(&pool)
    .await?;

    let service = PropertiesServiceImpl::new(
        crate::properties_pg_repo::PropertiesPgRepo::new(pool.clone()),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    for (definition, inverse) in [
        (
            SystemPropertyKey::DEPENDS_ON_UUID,
            SystemPropertyKey::BLOCKING_UUID,
        ),
        (
            SystemPropertyKey::BLOCKING_UUID,
            SystemPropertyKey::DEPENDS_ON_UUID,
        ),
    ] {
        let primary = Uuid::now_v7();
        let existing = Uuid::now_v7();
        let added = Uuid::now_v7();
        for id in [primary, existing, added] {
            sqlx::query!(
                "INSERT INTO \"Document\" (id, name, owner)
                 VALUES ($1, 'Dependency task', 'macro|dependency@example.com')",
                id.to_string(),
            )
            .execute(&pool)
            .await?;
            sqlx::query!(
                "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
                id.to_string(),
            )
            .execute(&pool)
            .await?;
            task(&pool, id).await?;
        }
        link(&pool, primary, definition, vec![], vec![existing]).await?;
        let names = [primary.to_string(), existing.to_string(), added.to_string()];
        let before = sqlx::query_scalar!(
            "SELECT values FROM entity_properties WHERE entity_id = ANY($1)
             ORDER BY entity_id, property_definition_id",
            &names,
        )
        .fetch_all(&pool)
        .await?;
        let access = EditReceipt::dangerously_assert_internal_user(
            &primary.to_string(),
            entity_access_core::models::EntityType::Document,
        );
        for (add_option_ids, remove_option_ids) in [
            (vec![added], vec![]),
            (vec![], vec![existing]),
            (vec![added], vec![existing]),
        ] {
            let error = service
                .bulk_update_entity_property_options(
                    &access,
                    vec![EntityPropertyOptionUpdate {
                        property_definition_id: definition,
                        add_option_ids: add_option_ids.clone(),
                        remove_option_ids: remove_option_ids.clone(),
                    }],
                )
                .await
                .unwrap_err();
            assert!(matches!(
                error,
                PropertiesErr::DependencyOptionDeltaUnsupported
            ));
            let error = service
                .bulk_update_entities_property_options(
                    std::slice::from_ref(&access),
                    definition,
                    add_option_ids,
                    remove_option_ids,
                )
                .await
                .unwrap_err();
            assert!(matches!(
                error,
                PropertiesErr::DependencyOptionDeltaUnsupported
            ));
        }
        let after = sqlx::query_scalar!(
            "SELECT values FROM entity_properties WHERE entity_id = ANY($1)
             ORDER BY entity_id, property_definition_id",
            &names,
        )
        .fetch_all(&pool)
        .await?;
        assert_eq!(after, before);
        let mut connection = pool.acquire().await?;
        assert_eq!(
            targets(&mut connection, primary, definition).await?,
            vec![existing]
        );
        assert_eq!(
            targets(&mut connection, existing, inverse).await?,
            vec![primary]
        );
        drop(connection);
        let view = ViewReceipt::dangerously_assert_internal_user(
            &primary.to_string(),
            entity_access_core::models::EntityType::Document,
        );
        let mutation = service
            .apply_task_dependency_delta(
                &view,
                Some(&access),
                definition,
                TaskDependencyDelta {
                    add_ids: vec![added],
                    remove_ids: vec![existing],
                },
                None,
            )
            .await?;
        assert_eq!(
            mutation
                .affected_task_ids
                .into_iter()
                .collect::<HashSet<_>>(),
            HashSet::from([primary, existing, added])
        );
        let mut connection = pool.acquire().await?;
        assert_eq!(
            targets(&mut connection, primary, definition).await?,
            vec![added]
        );
        assert!(
            targets(&mut connection, existing, inverse)
                .await?
                .is_empty()
        );
        assert_eq!(
            targets(&mut connection, added, inverse).await?,
            vec![primary]
        );
    }
    Ok(())
}
