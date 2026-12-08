//! Activity stays viewer-authorized through paging and legacy-schema upgrades.
use super::*;
use databases_core::storage::{StorageRows, StorageRowsQuery};
use properties_types::service::property_value::PropertyValue;

async fn query(s: &Service, a: &Access, p: &Pipeline, query: serde_json::Value) -> StorageRows {
    s.query_rows(
        access(a, p.id, EntityType::CrmPipeline, OWNER).await,
        serde_json::from_value::<StorageRowsQuery>(query).unwrap(),
    )
    .await
    .unwrap()
}

async fn legacy(pool: &PgPool, s: &Service, a: &Access, p: &Pipeline) {
    write(
        s,
        a,
        p,
        vec![DatabaseOp::Column {
            table: p.table_id,
            column: p.last_activity_column_id.unwrap(),
            change: ColumnChange::Delete,
        }],
    )
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE crm_pipeline_entities SET last_activity_column_id = NULL WHERE id = $1",
        p.id
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn activity_orders_and_filters_the_whole_relation_before_paging(pool: PgPool) {
    let (s, db, a, team, old) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    let activity = p
        .last_activity_column_id
        .expect("company pipelines have activity");
    let recent = Uuid::now_v7();
    sqlx::query!("INSERT INTO crm_companies (id,team_id,first_interaction,last_interaction) VALUES ($1,$2,now(),now() + interval '1 day')", recent, team)
        .execute(&pool).await.unwrap();
    // The newest company is after the storage reader's first 500 rows.
    let inserts: Vec<_> = (0..500).map(|_| insert(&p, old)).collect();
    write(&s, &a, &p, inserts).await.unwrap();
    let newest = inserted(&write(&s, &a, &p, vec![insert(&p, recent)]).await.unwrap());
    // A display-only projection must not look up rows outside this page, and
    // retained-row reads must ignore the active view before projecting cells.
    use databases_core::storage::{DatabaseStorageService, StorageRow, StorageRowProjection};
    struct CountRows {
        columns: [databases_types::ColumnId; 1],
        rows: std::sync::atomic::AtomicUsize,
    }
    impl StorageRowProjection for CountRows {
        fn check_budget(&self) -> Result<(), databases_core::models::DatabaseError> {
            Ok(())
        }
        fn columns(&self) -> &[databases_types::ColumnId] {
            &self.columns
        }
        async fn project(
            &self,
            _: &[databases_types::ColumnId],
            rows: &mut [StorageRow],
        ) -> Result<(), databases_core::models::DatabaseError> {
            self.rows
                .fetch_add(rows.len(), std::sync::atomic::Ordering::Relaxed);
            Ok(())
        }
    }
    let count = CountRows {
        columns: [activity],
        rows: std::sync::atomic::AtomicUsize::new(0),
    };
    db.storage_rows_projected(
        p.database_id,
        p.table_id,
        StorageRowsQuery::default(),
        &count,
    )
    .await
    .unwrap();
    assert_eq!(
        count.rows.swap(0, std::sync::atomic::Ordering::Relaxed),
        500
    );
    db.storage_rows_projected(p.database_id, p.table_id,
        serde_json::from_value(json!({"rowIds":[newest], "query":{"sort":[{"column":activity,"direction":"descending"}]}})).unwrap(), &count).await.unwrap();
    assert_eq!(count.rows.load(std::sync::atomic::Ordering::Relaxed), 1);
    let ordered = json!({"sort":[{"column":activity,"direction":"descending"}]});
    let page = query(&s, &a, &p, json!({"query":ordered})).await;
    assert_eq!(page.rows.len(), 500);
    assert_eq!(page.rows[0].row_id, newest);
    assert!(matches!(
        page.rows[0].cells.get(&activity),
        Some(PropertyValue::Date(_))
    ));
    let last = query(
        &s,
        &a,
        &p,
        json!({"after":page.next.unwrap(),"query":ordered}),
    )
    .await;
    assert_eq!(last.rows.len(), 1);
    assert_ne!(last.rows[0].row_id, newest);
    let filter = json!({"filter":{"conjunction":"and","conditions":[{"kind":"condition","column":activity,
        "test":{"kind":"date","operator":"after","value":chrono::Utc::now()}}]}});
    let filtered = query(&s, &a, &p, json!({"query":filter})).await;
    assert_eq!(filtered.rows.len(), 1);
    assert_eq!(filtered.rows[0].row_id, newest);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn activity_denial_hides_values_ordering_and_filter_matches(pool: PgPool) {
    let (s, _, a, team, company) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    let column = p.last_activity_column_id.unwrap();
    let private = Uuid::now_v7();
    let hidden = Uuid::now_v7();
    for id in [private, hidden] {
        sqlx::query!("INSERT INTO crm_companies (id,team_id,first_interaction,last_interaction) VALUES ($1,$2,now(),now() + interval '2 days')",id,team)
            .execute(&pool).await.unwrap();
    }
    let mut row_ids = vec![];
    for id in [private, company, hidden] {
        row_ids.push(inserted(
            &write(&s, &a, &p, vec![insert(&p, id)]).await.unwrap(),
        ));
    }
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        private,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        hidden
    )
    .execute(&pool)
    .await
    .unwrap();
    let nonempty = json!({"filter":{"conjunction":"and","conditions":[{"kind":"condition","column":column,
        "test":{"kind":"presence","operator":"isNotEmpty"}}]}});
    let visible = query(&s, &a, &p, json!({"query":nonempty})).await;
    assert_eq!(
        visible.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
        vec![row_ids[1]]
    );
    // A pipeline grant remains, but full record-read permission is withdrawn.
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();
    for direction in ["ascending", "descending"] {
        let result = query(
            &s,
            &a,
            &p,
            json!({"query":{"sort":[{"column":column,"direction":direction}]}}),
        )
        .await;
        assert_eq!(
            result.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
            row_ids
        );
        assert!(
            result
                .rows
                .iter()
                .all(|row| !row.cells.contains_key(&column))
        );
    }
    assert!(
        query(&s, &a, &p, json!({"query":nonempty}))
            .await
            .rows
            .is_empty()
    );
    let cells = s
        .read_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &row_ids,
        )
        .await
        .unwrap();
    assert!(cells.iter().all(|row| !row.cells.contains_key(&column)));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn activity_backfill_is_concurrent_idempotent_and_respects_deletion(pool: PgPool) {
    let (s, _, a, team, _) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    legacy(&pool, &s, &a, &p).await;
    let first = access(&a, p.id, EntityType::CrmPipeline, OWNER).await;
    let second = access(&a, p.id, EntityType::CrmPipeline, OWNER).await;
    let (one, two) = tokio::join!(s.table(first), s.table(second));
    let one = one.unwrap();
    let two = two.unwrap();
    let columns: Vec<_> = one
        .columns
        .iter()
        .filter(|c| c.name() == "Last Interaction")
        .collect();
    assert_eq!(columns.len(), 1);
    let column = columns[0].column.id;
    assert!(!columns[0].writable);
    assert_eq!(two.columns.last().unwrap().column.id, column);
    assert!(!two.columns.last().unwrap().writable);
    let rename = DatabaseOp::Column {
        table: p.table_id,
        column,
        change: ColumnChange::Rename {
            name: "Recent email".into(),
            previous_name: None,
        },
    };
    write(&s, &a, &p, vec![rename]).await.unwrap();
    let row_write = serde_json::from_value(
        json!({"kind":"rows","table":p.table_id,"change":{"kind":"insert","rows":[[
            {"column":column,"value":{"type":"date","value":"2026-01-01T00:00:00Z"}}
        ]]}}),
    )
    .unwrap();
    assert!(matches!(
        write(&s, &a, &p, vec![row_write]).await,
        Err(PipelineError::Invalid("Last Interaction is read-only"))
    ));
    write(
        &s,
        &a,
        &p,
        vec![DatabaseOp::Column {
            table: p.table_id,
            column,
            change: ColumnChange::Delete,
        }],
    )
    .await
    .unwrap();
    let reread = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    assert!(!reread.columns.iter().any(|c| c.column.id == column));
    let saved = sqlx::query_scalar!(
        "SELECT last_activity_column_id FROM crm_pipeline_entities WHERE id = $1",
        p.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(saved, Some(column.into_uuid()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn activity_backfill_failure_keeps_the_pipeline_readable(pool: PgPool) {
    let (s, _, a, team, company) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    let row = inserted(&write(&s, &a, &p, vec![insert(&p, company)]).await.unwrap());
    legacy(&pool, &s, &a, &p).await;
    sqlx::raw_sql("CREATE FUNCTION refuse_activity_column() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected column failure'; END $$; CREATE TRIGGER refuse_activity_column BEFORE INSERT ON database_columns FOR EACH ROW EXECUTE FUNCTION refuse_activity_column();")
        .execute(&pool).await.unwrap();
    let table = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    assert!(!table.columns.iter().any(|c| c.name() == "Last Interaction"));
    assert_eq!(query(&s, &a, &p, json!({})).await.rows[0].row_id, row);
    sqlx::raw_sql("DROP TRIGGER refuse_activity_column ON database_columns; DROP FUNCTION refuse_activity_column();")
        .execute(&pool).await.unwrap();
    // Reject the marker update after the storage write succeeds to verify atomic rollback.
    sqlx::raw_sql("CREATE FUNCTION refuse_activity_marker() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF NEW.last_activity_column_id IS NOT NULL THEN RAISE EXCEPTION 'injected marker failure'; END IF; RETURN NEW; END $$; CREATE TRIGGER refuse_activity_marker BEFORE UPDATE ON crm_pipeline_entities FOR EACH ROW EXECUTE FUNCTION refuse_activity_marker();")
        .execute(&pool).await.unwrap();
    let after_marker_fail = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    assert!(
        !after_marker_fail
            .columns
            .iter()
            .any(|c| c.name() == "Last Interaction")
    );
    let saved = sqlx::query_scalar!(
        "SELECT last_activity_column_id FROM crm_pipeline_entities WHERE id = $1",
        p.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(saved, None);
    assert_eq!(query(&s, &a, &p, json!({})).await.rows[0].row_id, row);
    sqlx::raw_sql("DROP TRIGGER refuse_activity_marker ON crm_pipeline_entities; DROP FUNCTION refuse_activity_marker();")
        .execute(&pool).await.unwrap();
    let retry = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    assert_eq!(
        retry
            .columns
            .iter()
            .filter(|c| c.name() == "Last Interaction")
            .count(),
        1
    );
    let saved = sqlx::query_scalar!(
        "SELECT last_activity_column_id FROM crm_pipeline_entities WHERE id = $1",
        p.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(saved.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn activity_backfill_preserves_a_custom_field_with_the_same_name(pool: PgPool) {
    let (s, _, a, team, company) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    legacy(&pool, &s, &a, &p).await;
    let custom = ColumnId::generate();
    write(
        &s,
        &a,
        &p,
        vec![DatabaseOp::Column {
            table: p.table_id,
            column: custom,
            change: ColumnChange::Create {
                definition: NewColumn::New {
                    name: "Last Interaction".into(),
                    kind: ColumnKind::Number,
                    options: vec![],
                    infer_type: false,
                },
                after: None,
            },
        }],
    )
    .await
    .unwrap();
    let row = inserted(&write(&s, &a, &p, vec![insert(&p, company)]).await.unwrap());
    let set_custom=serde_json::from_value(json!({"kind":"rows","table":p.table_id,"change":{"kind":"update","changes":{"kind":"uniform","rows":[row],"cells":[{"column":custom,"value":{"type":"number","value":42}}]}}})).unwrap();
    write(&s, &a, &p, vec![set_custom]).await.unwrap();
    let table = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    let custom_field = table
        .columns
        .iter()
        .find(|c| c.column.id == custom)
        .unwrap();
    assert_eq!(custom_field.name(), "Last Interaction");
    assert!(custom_field.writable);
    let computed = table.columns.last().unwrap();
    assert_eq!(computed.name(), "Last Interaction (2)");
    assert!(!computed.writable);
    let rows = s
        .read_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &[row],
        )
        .await
        .unwrap();
    assert!(matches!(
        rows[0].cells.get(&custom),
        Some(PropertyValue::Num(42.0))
    ));
    assert!(matches!(
        rows[0].cells.get(&computed.column.id),
        Some(PropertyValue::Date(_))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn derived_activity_is_projected_for_queries_and_direct_reads_without_persisting(
    pool: PgPool,
) {
    use databases_core::storage::DatabaseStorageService;
    use databases_types::Formula;
    let (s, db, a, team, company) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    let activity = p.last_activity_column_id.unwrap();
    let row = inserted(&write(&s, &a, &p, vec![insert(&p, company)]).await.unwrap());
    let derived = ColumnId::generate();
    let nested = ColumnId::generate();
    write(
        &s,
        &a,
        &p,
        vec![
            DatabaseOp::Column {
                table: p.table_id,
                column: derived,
                change: ColumnChange::Create {
                    definition: NewColumn::Derived {
                        name: "Email date".into(),
                        formula: Formula::Column { column: activity },
                    },
                    after: None,
                },
            },
            DatabaseOp::Column {
                table: p.table_id,
                column: nested,
                change: ColumnChange::Create {
                    definition: NewColumn::Derived {
                        name: "Nested date".into(),
                        formula: Formula::Column { column: derived },
                    },
                    after: None,
                },
            },
        ],
    )
    .await
    .unwrap();
    let nonempty = json!({"filter":{"conjunction":"and","conditions":[{"kind":"condition","column":nested,
        "test":{"kind":"presence","operator":"isNotEmpty"}}]},"sort":[{"column":derived,"direction":"descending"}]});
    for request in [
        json!({}),
        json!({"rowIds":[row]}),
        json!({"query":nonempty}),
    ] {
        let result = query(&s, &a, &p, request).await;
        assert_eq!(result.rows.len(), 1);
        for column in [derived, nested] {
            let (Some(PropertyValue::Date(actual)), Some(PropertyValue::Date(source))) = (
                result.rows[0].cells.get(&column),
                result.rows[0].cells.get(&activity),
            ) else {
                panic!("projected dates missing")
            };
            assert_eq!(actual.at(), source.at());
            assert!(matches!(
                result.rows[0].cells.get(&column),
                Some(PropertyValue::Date(_))
            ));
        }
    }
    let direct = s
        .read_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &[row],
        )
        .await
        .unwrap();
    let (Some(PropertyValue::Date(actual)), Some(PropertyValue::Date(source))) =
        (direct[0].cells.get(&nested), direct[0].cells.get(&activity))
    else {
        panic!("projected dates missing")
    };
    assert_eq!(actual.at(), source.at());
    let persisted = s
        .read_stored_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &[row],
        )
        .await
        .unwrap();
    for column in [activity, derived, nested] {
        assert!(!persisted[0].cells.contains_key(&column));
    }
    // Shared cells remain empty even after authorized reads compute the formulas.
    let stored = db
        .storage_row_cells(p.database_id, p.table_id, &[row])
        .await
        .unwrap();
    for column in [activity, derived, nested] {
        assert!(!stored[0].cells.contains_key(&column));
    }
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        query(&s, &a, &p, json!({"query":nonempty}))
            .await
            .rows
            .is_empty()
    );
    let denied = query(&s, &a, &p, json!({})).await;
    let denied_direct = s
        .read_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &[row],
        )
        .await
        .unwrap();
    for rows in [denied.rows, denied_direct] {
        assert_eq!(rows.len(), 1);
        for column in [activity, derived, nested] {
            assert!(!rows[0].cells.contains_key(&column));
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stored_replay_reads_do_not_depend_on_company_activity(pool: PgPool) {
    let (service, _, access_service, team, company) = fixture(&pool).await;
    let pipeline = create(&service, team, PipelineRecordType::Company).await;
    let row = inserted(
        &write(
            &service,
            &access_service,
            &pipeline,
            vec![insert(&pipeline, company)],
        )
        .await
        .unwrap(),
    );
    let receipt = access(&access_service, pipeline.id, EntityType::CrmPipeline, OWNER).await;
    // Inject an activity lookup failure without changing the committed row or receipt.
    sqlx::raw_sql(
        "ALTER TABLE crm_companies RENAME COLUMN last_interaction TO unavailable_activity",
    )
    .execute(&pool)
    .await
    .unwrap();
    let rows = service
        .read_stored_rows(receipt.clone(), &[row])
        .await
        .expect("stored replay must not query activity");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].row_id, row);
    assert!(rows[0].cells.contains_key(&pipeline.primary_column_id));
    assert!(
        !rows[0]
            .cells
            .contains_key(&pipeline.last_activity_column_id.unwrap())
    );
    assert!(service.read_rows(receipt, &[row]).await.is_err());
}
