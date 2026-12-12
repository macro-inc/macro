//! Activity stays viewer-authorized through paging and legacy-schema upgrades.
use super::*;
use crm_core::pipelines::requirements::StageRequirement;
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

pub(super) async fn legacy(pool: &PgPool, s: &Service, a: &Access, p: &Pipeline) {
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
        None,
        StorageRowsQuery::default(),
        &count,
    )
    .await
    .unwrap();
    assert_eq!(
        count.rows.swap(0, std::sync::atomic::Ordering::Relaxed),
        500
    );
    db.storage_rows_projected(p.database_id, p.table_id, None,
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

struct UpgradeBeforeLockRepo<R> {
    inner: R,
    pool: PgPool,
    pipeline_id: Uuid,
    activity_column_id: ColumnId,
}

impl<R: crm_core::auth::CrmMemberAccess> crm_core::auth::CrmMemberAccess
    for UpgradeBeforeLockRepo<R>
{
    async fn member_has_crm_access(&self, team: Uuid, user: &str) -> Result<bool, CrmError> {
        self.inner.member_has_crm_access(team, user).await
    }
}

impl<R: PipelineRepo> PipelineRepo for UpgradeBeforeLockRepo<R> {
    type Error = R::Error;
    type Guard = R::Guard;

    async fn lock_live(&self, id: Uuid) -> Result<Option<Self::Guard>, Self::Error> {
        self.inner.lock_live(id).await
    }

    async fn table_version(
        &self,
        table: databases_core::models::TableId,
    ) -> Result<Option<databases_core::models::TableVersion>, Self::Error> {
        self.inner.table_version(table).await
    }
    async fn table_versions(
        &self,
        tables: &[databases_core::models::TableId],
    ) -> Result<
        std::collections::HashMap<
            databases_core::models::TableId,
            databases_core::models::TableVersion,
        >,
        Self::Error,
    > {
        self.inner.table_versions(tables).await
    }
    async fn lock_live_for_import(
        &self,
        id: Uuid,
    ) -> Result<crm_core::pipelines::PipelineLock<Self::Guard>, Self::Error> {
        self.inner.lock_live_for_import(id).await
    }
    async fn lock_live_many(
        &self,
        ids: &[Uuid],
    ) -> Result<(Self::Guard, Vec<Pipeline>), Self::Error> {
        self.inner.lock_live_many(ids).await
    }
    async fn lock_import_write(
        &self,
        id: Uuid,
        team: Uuid,
        records: Option<crm_core::pipelines::NamedRecords<'_>>,
    ) -> Result<ImportWriteLock<Self::Guard>, Self::Error> {
        self.inner.lock_import_write(id, team, records).await
    }
    async fn lock_write(
        &self,
        id: Uuid,
        records: Option<crm_core::pipelines::NamedRecords<'_>>,
    ) -> Result<crm_core::pipelines::PipelineLock<Self::Guard>, Self::Error> {
        if id == self.pipeline_id {
            sqlx::query!(
                "UPDATE crm_pipeline_entities SET last_activity_column_id = $2 WHERE id = $1",
                self.pipeline_id,
                self.activity_column_id.into_uuid(),
            )
            .execute(&self.pool)
            .await
            .unwrap();
        }
        self.inner.lock_write(id, records).await
    }
    async fn set_activity_column(
        &self,
        guard: &mut Self::Guard,
        id: Uuid,
        column: ColumnId,
    ) -> Result<(), Self::Error> {
        self.inner.set_activity_column(guard, id, column).await
    }
    async fn company_activity(
        &self,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, chrono::DateTime<chrono::Utc>>, Self::Error> {
        self.inner.company_activity(viewer, records).await
    }
    async fn stage_requirements(&self, id: Uuid) -> Result<Vec<StageRequirement>, Self::Error> {
        self.inner.stage_requirements(id).await
    }
    async fn set_stage_requirement(
        &self,
        id: Uuid,
        rule: &StageRequirement,
    ) -> Result<(), Self::Error> {
        self.inner.set_stage_requirement(id, rule).await
    }
    async fn rename(&self, id: Uuid, name: &str) -> Result<(), Self::Error> {
        self.inner.rename(id, name).await
    }
    async fn set_trashed(&self, id: Uuid, trashed: bool) -> Result<(), Self::Error> {
        self.inner.set_trashed(id, trashed).await
    }
    async fn crm_enabled(&self, team: Uuid) -> Result<bool, Self::Error> {
        self.inner.crm_enabled(team).await
    }
    async fn get_many(&self, ids: &[Uuid]) -> Result<Vec<Pipeline>, Self::Error> {
        self.inner.get_many(ids).await
    }
    async fn referencing_rows(
        &self,
        record_type: PipelineRecordType,
        records: &[Uuid],
        pipeline: Option<Uuid>,
    ) -> Result<Vec<PipelineReference>, Self::Error> {
        self.inner
            .referencing_rows(record_type, records, pipeline)
            .await
    }
    async fn rows_referencing(
        &self,
        kind: EntityKind,
        entity_ids: &[String],
        limit: u16,
    ) -> Result<Vec<PipelineRowMatch>, Self::Error> {
        self.inner.rows_referencing(kind, entity_ids, limit).await
    }
    async fn record_names(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<Vec<crm_core::pipelines::records::PipelineRecord>, Self::Error> {
        self.inner.record_names(record_type, viewer, records).await
    }
    async fn record_sort_ranks(
        &self,
        record_type: PipelineRecordType,
        viewer: &str,
        records: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, u64>, Self::Error> {
        self.inner
            .record_sort_ranks(record_type, viewer, records)
            .await
    }
    async fn current_member_access(&self, user_id: &str) -> Result<Option<(Uuid, bool)>, CrmError> {
        self.inner.current_member_access(user_id).await
    }
    async fn create(&self, blueprint: &PipelineBlueprint) -> Result<PipelineCreated, Self::Error> {
        self.inner.create(blueprint).await
    }
    async fn reserve_import_request(
        &self,
        request: &crm_core::import_requests::ImportRequest,
        kind: crm_core::import_requests::ImportRecordKind,
    ) -> Result<Reservation, Self::Error> {
        self.inner.reserve_import_request(request, kind).await
    }
    async fn read_import_request(
        &self,
        request: &crm_core::import_requests::ImportRequest,
    ) -> Result<Option<crm_core::import_requests::ImportReceipt>, Self::Error> {
        self.inner.read_import_request(request).await
    }
    async fn lock_import_request_in(
        &self,
        guard: &mut Self::Guard,
        request: &crm_core::import_requests::ImportRequest,
    ) -> Result<LockedImportRequest, Self::Error> {
        self.inner.lock_import_request_in(guard, request).await
    }
    async fn lock_member_in(
        &self,
        guard: &mut Self::Guard,
        user_id: &str,
    ) -> Result<LockedMember, Self::Error> {
        self.inner.lock_member_in(guard, user_id).await
    }
    async fn mark_import_in(
        &self,
        guard: &mut Self::Guard,
        mark: &crm_core::import_requests::ImportMark,
    ) -> Result<bool, Self::Error> {
        self.inner.mark_import_in(guard, mark).await
    }
    async fn commit_write(&self, guard: Self::Guard) -> Result<(), Self::Error> {
        self.inner.commit_write(guard).await
    }
    async fn share(
        &self,
        pipeline: &Pipeline,
        sharing: PipelineSharing,
    ) -> Result<(), Self::Error> {
        self.inner.share(pipeline, sharing).await
    }
    async fn channel_grants(
        &self,
        id: Uuid,
    ) -> Result<
        Vec<permissions_types::share_permission::channel_share_permission::ChannelSharePermission>,
        Self::Error,
    > {
        self.inner.channel_grants(id).await
    }
    async fn update_channel_grants(
        &self,
        id: Uuid,
        grants: &[permissions_types::share_permission::channel_share_permission::UpdateChannelSharePermission],
    ) -> Result<bool, Self::Error> {
        self.inner.update_channel_grants(id, grants).await
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn read_only_last_interaction_cannot_be_required_even_across_concurrent_upgrade(
    pool: PgPool,
) {
    let (s, db, a, team, company) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    let detail = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    let stage = detail.columns[1].column.id;
    let won = OptionId::from_uuid(detail.columns[1].definition.property_options[1].id);
    let last_interaction = p
        .last_activity_column_id
        .expect("company pipeline has Last Interaction");
    assert!(
        !detail
            .columns
            .iter()
            .find(|c| c.column.id == last_interaction)
            .unwrap()
            .writable
    );

    let rule = StageRequirement {
        stage_column_id: stage,
        stage_id: won,
        required_column_ids: vec![last_interaction],
    };
    let error = s
        .set_stage_requirement(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            rule.clone(),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            PipelineError::Invalid(
                "Choose each editable required field once, excluding the stage field"
            )
        ),
        "{error:?}"
    );
    assert!(
        s.stage_requirements(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
            .await
            .unwrap()
            .is_empty()
    );

    // Also verify lock-then-reread: if the pre-lock pipeline read observed
    // `last_activity_column_id = NULL` while a concurrent upgrade recorded the
    // column before `lock_write` acquired the row lock, `set_stage_requirement`
    // must re-read under the lock and reject the read-only column.
    sqlx::query!(
        "UPDATE crm_pipeline_entities SET last_activity_column_id = NULL WHERE id = $1",
        p.id
    )
    .execute(&pool)
    .await
    .unwrap();
    let racing_service = PipelineServiceImpl::new(
        UpgradeBeforeLockRepo {
            inner: PgPipelineRepo::new(
                pool.clone(),
                PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
            ),
            pool: pool.clone(),
            pipeline_id: p.id,
            activity_column_id: last_interaction,
        },
        db,
        a.clone(),
        Stages,
    );
    let race_error = racing_service
        .set_stage_requirement(access(&a, p.id, EntityType::CrmPipeline, OWNER).await, rule)
        .await
        .unwrap_err();
    assert!(
        matches!(
            race_error,
            PipelineError::Invalid(
                "Choose each editable required field once, excluding the stage field"
            )
        ),
        "{race_error:?}"
    );
    assert!(
        s.stage_requirements(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
            .await
            .unwrap()
            .is_empty()
    );

    let mut addition = insert(&p, company);
    if let DatabaseOp::Rows {
        change: RowsChange::Insert { rows, ids: None },
        ..
    } = &mut addition
    {
        rows[0].push(CellWrite {
            column: stage,
            value: CellValue::Options(vec![OptionRef::Id(won)]),
        });
    }
    write(&s, &a, &p, vec![addition]).await.unwrap();
}

async fn query_as(
    s: &Service,
    a: &Access,
    p: &Pipeline,
    actor: &str,
    query: serde_json::Value,
) -> StorageRows {
    s.query_rows(
        access(a, p.id, EntityType::CrmPipeline, actor).await,
        serde_json::from_value::<StorageRowsQuery>(query).unwrap(),
    )
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_column_sorts_by_resolved_name_across_views_pages_renames_and_hides_unreadable(
    pool: PgPool,
) {
    let (s, db, a, team, unnamed) = fixture(&pool).await;
    // Promote OWNER to team owner so hidden records are readable to OWNER and denied to MEMBER.
    sqlx::query!(
        "UPDATE team_user SET team_role = 'owner' WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut p = create(&s, team, PipelineRecordType::Company).await;
    s.share(
        access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
        PipelineSharing::Team,
    )
    .await
    .unwrap();
    p.sharing = PipelineSharing::Team;

    let make_company = async |custom_name: Option<&str>,
                              domain: Option<&str>,
                              dir_name: Option<&str>| {
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
             VALUES ($1, $2, $3, now(), now())",
            id,
            team,
            custom_name
        )
        .execute(&pool)
        .await
        .unwrap();
        if let Some(d) = domain {
            sqlx::query!(
                "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)",
                id,
                team,
                d
            )
            .execute(&pool)
            .await
            .unwrap();
            if let Some(dn) = dir_name {
                sqlx::query!(
                    "INSERT INTO crm_domain_directory (domain, name) VALUES ($1, $2)",
                    d,
                    dn
                )
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        id
    };

    // Deliberately create in scrambled UUIDv7 order so UUID order disagrees with alphabetical order.
    let c_zebra = make_company(Some("The Zebra"), None, None).await;
    let c_banana = make_company(Some("banana"), None, None).await;
    let c_10x = make_company(Some("10x"), None, None).await;
    let c_eclair_acc = make_company(Some("Éclair"), None, None).await;
    let c_apple_upper = make_company(Some("Apple"), None, None).await;
    let c_domain_only = make_company(None, Some("domain-only.example.com"), None).await;
    let c_dir_named = make_company(None, Some("zz-dir.example.com"), Some("Directory Delta")).await;
    let c_bang = make_company(Some("!bang"), None, None).await;
    let c_ezra = make_company(Some("ezra"), None, None).await;
    let c_2nd = make_company(Some("2nd"), None, None).await;
    let c_apple_lower = make_company(Some("apple"), None, None).await;
    let c_eclair_plain = make_company(Some("eclair"), None, None).await;

    // Records MEMBER cannot read or that have no name:
    // Give them "AAA..." names and/or lowest UUID so any leak or UUID sort puts them first!
    let c_hidden = make_company(Some("000 Hidden Secret"), Some("hidden.example.com"), None).await;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        c_hidden
    )
    .execute(&pool)
    .await
    .unwrap();

    let c_private_owner =
        make_company(Some("000 Private Secret"), Some("priv.example.com"), None).await;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        c_private_owner,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    let other_team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Other', $2)",
        other_team,
        OUTSIDER
    )
    .execute(&pool)
    .await
    .unwrap();
    let c_other_team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
         VALUES ($1, $2, '000 Other Team Secret', now(), now())",
        c_other_team,
        other_team
    )
    .execute(&pool)
    .await
    .unwrap();

    // Lowest possible UUID, representing a deleted / missing company row.
    let c_deleted = Uuid::from_u128(1);

    // Insert rows in a known manual position order.
    let mut row_of = std::collections::HashMap::new();
    for id in [
        c_zebra,
        c_hidden,
        c_banana,
        c_private_owner,
        c_10x,
        c_other_team,
        c_eclair_acc,
        c_deleted,
        c_apple_upper,
        unnamed,
        c_domain_only,
        c_dir_named,
        c_bang,
        c_ezra,
        c_2nd,
        c_apple_lower,
        c_eclair_plain,
    ] {
        // Bypass primary_references validation for synthetic deleted/cross-team rows via storage
        // when `apply_ops` would refuse an unresolvable team reference, or insert readable ones via `write`.
        let res = write(&s, &a, &p, vec![insert(&p, id)]).await;
        let row_id = match res {
            Ok(applied) => inserted(&applied),
            Err(_) => {
                use databases_core::models::Viewer;
                use databases_core::storage::DatabaseStorageService;
                let table = s
                    .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
                    .await
                    .unwrap();
                let applied = db
                    .apply_storage_ops(
                        p.database_id,
                        Viewer {
                            user_id: user(OWNER),
                            acting_bot: None,
                        },
                        vec![insert(&p, id)].into(),
                    )
                    .await
                    .unwrap();
                let _ = table;
                inserted(&applied.results)
            }
        };
        row_of.insert(id, row_id);
    }
    // Also insert one row whose Company cell is empty in storage.
    let empty_row = {
        let row_id = inserted(&write(&s, &a, &p, vec![insert(&p, c_zebra)]).await.unwrap());
        sqlx::query!(
            "DELETE FROM entity_properties WHERE entity_id = $1 AND entity_type = 'DATABASE_ROW'",
            row_id.to_string()
        )
        .execute(&pool)
        .await
        .unwrap();
        row_id
    };

    // Expected readable order under case-insensitive `COLLATE "und-x-icu"`:
    // `!bang`, `10x`, `2nd`, `Apple` then `apple` (case tie broken by row position),
    // `banana`, `Directory Delta`, `domain-only.example.com`, `eclair`, `Éclair`, `ezra`, `The Zebra`.
    let expected_readable_asc = vec![
        row_of[&c_bang],
        row_of[&c_10x],
        row_of[&c_2nd],
        row_of[&c_apple_upper],
        row_of[&c_apple_lower],
        row_of[&c_banana],
        row_of[&c_dir_named],
        row_of[&c_domain_only],
        row_of[&c_eclair_plain],
        row_of[&c_eclair_acc],
        row_of[&c_ezra],
        row_of[&c_zebra],
    ];
    // Trailing unreadable / deleted / unnamed / empty rows stay in their table position order at the end!
    let expected_trailing_member = vec![
        row_of[&c_hidden],
        row_of[&c_private_owner],
        row_of[&c_other_team],
        row_of[&c_deleted],
        row_of[&unnamed],
        empty_row,
    ];

    let asc_spec = json!({"sort":[{"column":p.primary_column_id,"direction":"ascending"}]});
    let desc_spec = json!({"sort":[{"column":p.primary_column_id,"direction":"descending"}]});

    let member_asc = query_as(&s, &a, &p, MEMBER, json!({"query":asc_spec})).await;
    assert_eq!(
        member_asc.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
        [
            expected_readable_asc.clone(),
            expected_trailing_member.clone()
        ]
        .concat(),
    );

    // Proof that neither hidden/private names nor internal sort ranks reach the response payload:
    let serialized = serde_json::to_string(&member_asc).unwrap();
    assert!(!serialized.contains("Hidden Secret"));
    assert!(!serialized.contains("Private Secret"));
    assert!(!serialized.contains("Other Team Secret"));
    assert!(!serialized.contains("__sort_"));
    let allowed_cols: std::collections::BTreeSet<ColumnId> = s
        .table(access(&a, p.id, EntityType::CrmPipeline, MEMBER).await)
        .await
        .unwrap()
        .columns
        .into_iter()
        .map(|c| c.column.id)
        .collect();
    for row in &member_asc.rows {
        assert!(row.cells.keys().all(|col| allowed_cols.contains(col)));
    }

    // Descending reverses readable names (keeping `Apple` before `apple` via row_position tiebreaker)
    // and STILL puts unreadable, deleted, unnamed, and empty rows LAST!
    let expected_readable_desc = vec![
        row_of[&c_zebra],
        row_of[&c_ezra],
        row_of[&c_eclair_acc],
        row_of[&c_eclair_plain],
        row_of[&c_domain_only],
        row_of[&c_dir_named],
        row_of[&c_banana],
        row_of[&c_apple_upper],
        row_of[&c_apple_lower],
        row_of[&c_2nd],
        row_of[&c_10x],
        row_of[&c_bang],
    ];
    let member_desc = query_as(&s, &a, &p, MEMBER, json!({"query":desc_spec})).await;
    assert_eq!(
        member_desc
            .rows
            .iter()
            .map(|r| r.row_id)
            .collect::<Vec<_>>(),
        [expected_readable_desc, expected_trailing_member.clone()].concat(),
    );

    // Team OWNER can read hidden + own private records, so both sort right after `!bang` ("000 ..."),
    // while cross-team, deleted, unnamed, and empty still sort last!
    let owner_asc = query_as(&s, &a, &p, OWNER, json!({"query":asc_spec})).await;
    assert_eq!(owner_asc.rows[0].row_id, row_of[&c_bang]);
    assert_eq!(owner_asc.rows[1].row_id, row_of[&c_hidden]);
    assert_eq!(owner_asc.rows[2].row_id, row_of[&c_private_owner]);

    // Saved Table View & Saved Board View:
    let detail = s
        .table(access(&a, p.id, EntityType::CrmPipeline, OWNER).await)
        .await
        .unwrap();
    let outcome_col = detail
        .columns
        .iter()
        .find(|c| c.name() == "Outcome")
        .unwrap()
        .column
        .id;
    let saved_table_view = ViewId::generate();
    let saved_board_view = ViewId::generate();
    write(
        &s,
        &a,
        &p,
        vec![
            serde_json::from_value(json!({
                "kind": "view",
                "table": p.table_id,
                "view": saved_table_view,
                "change": {
                    "kind": "create",
                    "view": {
                        "name": "By Company",
                        "layout": { "kind": "table", "columns": [] },
                        "query": asc_spec
                    }
                }
            }))
            .unwrap(),
            serde_json::from_value(json!({
                "kind": "view",
                "table": p.table_id,
                "view": saved_board_view,
                "change": {
                    "kind": "create",
                    "view": {
                        "name": "Board By Company",
                        "layout": {
                            "kind": "board",
                            "groupBy": outcome_col,
                            "title": p.primary_column_id,
                            "lanes": [],
                            "cardFields": [],
                            "hideEmptyLanes": false
                        },
                        "query": asc_spec
                    }
                }
            }))
            .unwrap(),
        ],
    )
    .await
    .unwrap();
    let detail = s
        .table(access(&a, p.id, EntityType::CrmPipeline, MEMBER).await)
        .await
        .unwrap();
    let stored_table = detail
        .views
        .iter()
        .find(|v| v.id == saved_table_view)
        .unwrap();
    let saved_rows = s
        .query_rows(
            access(&a, p.id, EntityType::CrmPipeline, MEMBER).await,
            StorageRowsQuery {
                after: None,
                query: stored_table.query.clone(),
                row_ids: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        saved_rows.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
        [
            expected_readable_asc.clone(),
            expected_trailing_member.clone()
        ]
        .concat(),
    );

    // Verify saved Board view (`ViewLayout::Board`) returns the exact sorted row order for its lanes:
    let stored_board = detail
        .views
        .iter()
        .find(|v| v.id == saved_board_view)
        .unwrap();
    let board_rows = s
        .query_rows(
            access(&a, p.id, EntityType::CrmPipeline, MEMBER).await,
            StorageRowsQuery {
                after: None,
                query: stored_board.query.clone(),
                row_ids: None,
            },
        )
        .await
        .unwrap();
    let board_cards: Vec<RowId> = board_rows.rows.iter().map(|r| r.row_id).collect();
    assert_eq!(
        board_cards,
        [expected_readable_asc, expected_trailing_member.clone()].concat(),
    );

    // Filter + sort on Company simultaneously:
    let filtered = query_as(
        &s,
        &a,
        &p,
        MEMBER,
        json!({
            "query": {
                "filter": {
                    "conjunction": "and",
                    "conditions": [{
                        "kind": "condition",
                        "column": p.primary_column_id,
                        "test": {
                            "kind": "entities",
                            "operator": "isAnyOf",
                            "entities": [c_zebra.to_string(), c_banana.to_string(), c_eclair_acc.to_string()]
                        }
                    }]
                },
                "sort": [{ "column": p.primary_column_id, "direction": "ascending" }]
            }
        }),
    )
    .await;
    assert_eq!(
        filtered.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
        vec![row_of[&c_banana], row_of[&c_eclair_acc], row_of[&c_zebra]],
    );

    // Rename company ("banana" -> "zzz-renamed-banana") and verify live reorder without row edits:
    sqlx::query!(
        "UPDATE crm_companies SET custom_name = 'zzz-renamed-banana' WHERE id = $1",
        c_banana
    )
    .execute(&pool)
    .await
    .unwrap();
    let after_rename = query_as(&s, &a, &p, MEMBER, json!({"query":asc_spec})).await;
    let renamed_ids: Vec<RowId> = after_rename.rows.iter().map(|r| r.row_id).collect();
    let zebra_pos = renamed_ids
        .iter()
        .position(|id| *id == row_of[&c_zebra])
        .unwrap();
    let banana_pos = renamed_ids
        .iter()
        .position(|id| *id == row_of[&c_banana])
        .unwrap();
    let first_trailing_pos = renamed_ids
        .iter()
        .position(|id| *id == expected_trailing_member[0])
        .unwrap();
    assert_eq!(banana_pos, zebra_pos + 1);
    assert_eq!(first_trailing_pos, banana_pos + 1);

    // Paging across 500-row cursor pages (`PAGE_SIZE = 500`), with ties spanning the page boundary
    // and a top-sorting row inserted past row 500:
    let filler: Vec<_> = (0..490).map(|_| insert(&p, c_ezra)).collect();
    write(&s, &a, &p, filler).await.unwrap();
    let c_aaa_late = make_company(Some("!!!-after-500"), None, None).await;
    let late_top_row = inserted(
        &write(&s, &a, &p, vec![insert(&p, c_aaa_late)])
            .await
            .unwrap(),
    );

    let page1 = query_as(&s, &a, &p, MEMBER, json!({"query":asc_spec})).await;
    assert_eq!(page1.rows.len(), 500);
    assert!(page1.next.is_some());
    assert_eq!(page1.rows[0].row_id, late_top_row);

    let page2 = query_as(
        &s,
        &a,
        &p,
        MEMBER,
        json!({"after": page1.next.unwrap(), "query": asc_spec}),
    )
    .await;
    assert_eq!(page2.rows.len(), 9);
    assert!(page2.next.is_none());
    let all_paged: Vec<RowId> = page1
        .rows
        .iter()
        .chain(page2.rows.iter())
        .map(|r| r.row_id)
        .collect();
    let unique_paged: std::collections::HashSet<RowId> = all_paged.iter().copied().collect();
    assert_eq!(all_paged.len(), 509);
    assert_eq!(unique_paged.len(), 509);
    // The last 6 rows on page 2 are the exact unreadable/deleted/unnamed/empty rows in position order.
    assert_eq!(&all_paged[503..], expected_trailing_member.as_slice());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contact_column_sorts_by_name_then_email_and_sorts_unreadable_last(pool: PgPool) {
    let (s, _, a, team, parent_company) = fixture(&pool).await;
    sqlx::query!(
        "UPDATE team_user SET team_role = 'owner' WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();
    let hidden_company = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, hidden, first_interaction, last_interaction)
         VALUES ($1, $2, 'Archived Parent', true, now(), now())",
        hidden_company,
        team
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut p = create(&s, team, PipelineRecordType::Contact).await;
    s.share(
        access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
        PipelineSharing::Team,
    )
    .await
    .unwrap();
    p.sharing = PipelineSharing::Team;

    let make_contact = async |name: Option<&str>,
                              email: Option<&str>,
                              company_id: Option<Uuid>,
                              hidden: bool,
                              private_owner: Option<&str>| {
        let id = Uuid::now_v7();
        let (vis, uid) = match private_owner {
            Some(u) => ("private", Some(u)),
            None => ("team", None),
        };
        sqlx::query!(
            "INSERT INTO crm_contacts (id, team_id, company_id, name, email, hidden, visibility, user_id, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now(), now())",
            id,
            team,
            company_id,
            name,
            email,
            hidden,
            vis,
            uid
        )
        .execute(&pool)
        .await
        .unwrap();
        id
    };

    // Scrambled UUIDv7 creation order:
    let ct_zoe = make_contact(
        Some("Zoe Adams"),
        Some("zoe@example.com"),
        Some(parent_company),
        false,
        None,
    )
    .await;
    let ct_elodie = make_contact(
        Some(" Élodie "),
        Some("elodie@example.com"),
        Some(parent_company),
        false,
        None,
    )
    .await;
    let ct_hidden = make_contact(
        Some("000 Hidden Contact"),
        Some("hidden@example.com"),
        Some(parent_company),
        true,
        None,
    )
    .await;
    let ct_email_fallback =
        make_contact(Some("   "), Some("charlie@example.com"), None, false, None).await;
    let ct_hidden_parent = make_contact(
        Some("000 Child Of Hidden"),
        Some("child@example.com"),
        Some(hidden_company),
        false,
        None,
    )
    .await;
    let ct_ezra = make_contact(Some("ezra"), Some("ezra@example.com"), None, false, None).await;
    let ct_private = make_contact(
        Some("000 Owner Private"),
        Some("priv@example.com"),
        None,
        false,
        Some(OWNER),
    )
    .await;
    let ct_eli = make_contact(Some("eli"), Some("eli@example.com"), None, false, None).await;
    let ct_unnamed = make_contact(None, None, None, false, None).await;

    let mut row_of = std::collections::HashMap::new();
    for id in [
        ct_zoe,
        ct_elodie,
        ct_hidden,
        ct_email_fallback,
        ct_hidden_parent,
        ct_ezra,
        ct_private,
        ct_eli,
        ct_unnamed,
    ] {
        let row_id = inserted(&write(&s, &a, &p, vec![insert(&p, id)]).await.unwrap());
        row_of.insert(id, row_id);
    }

    let asc = query_as(
        &s,
        &a,
        &p,
        MEMBER,
        json!({"query":{"sort":[{"column":p.primary_column_id,"direction":"ascending"}]}}),
    )
    .await;
    assert_eq!(
        asc.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
        vec![
            row_of[&ct_email_fallback], // "charlie@example.com"
            row_of[&ct_eli],            // "eli"
            row_of[&ct_elodie],         // "Élodie"
            row_of[&ct_ezra],           // "ezra"
            row_of[&ct_zoe],            // "Zoe Adams"
            // Unreadable & unnamed sort last in table position order:
            row_of[&ct_hidden],
            row_of[&ct_hidden_parent],
            row_of[&ct_private],
            row_of[&ct_unnamed],
        ]
    );

    let desc = query_as(
        &s,
        &a,
        &p,
        MEMBER,
        json!({"query":{"sort":[{"column":p.primary_column_id,"direction":"descending"}]}}),
    )
    .await;
    assert_eq!(
        desc.rows.iter().map(|r| r.row_id).collect::<Vec<_>>(),
        vec![
            row_of[&ct_zoe],
            row_of[&ct_ezra],
            row_of[&ct_elodie],
            row_of[&ct_eli],
            row_of[&ct_email_fallback],
            row_of[&ct_hidden],
            row_of[&ct_hidden_parent],
            row_of[&ct_private],
            row_of[&ct_unnamed],
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_column_sorts_every_record_beyond_five_thousand_distinct_entries(pool: PgPool) {
    let (s, _, a, team, _) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;

    let mut company_ids = Vec::with_capacity(5_005);
    let mut company_names = Vec::with_capacity(5_005);
    for index in 1..=5_000 {
        company_ids.push(Uuid::now_v7());
        company_names.push(format!("Zeta {index:04}"));
    }
    for index in 1..=5 {
        company_ids.push(Uuid::now_v7());
        company_names.push(format!("Alpha {index:04}"));
    }

    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
         SELECT id, $1, name, now(), now()
         FROM UNNEST($2::uuid[], $3::text[]) AS seeded(id, name)",
        team,
        &company_ids,
        &company_names,
    )
    .execute(&pool)
    .await
    .unwrap();

    let explicit_row_ids: Vec<RowId> = (1..=5_005_u128)
        .map(|index| {
            RowId::from_uuid(Uuid::from_u128(
                0x0190_0000_0000_7000_8000_0000_0000_0000 + index,
            ))
        })
        .collect();
    let rows: Vec<Vec<CellWrite>> = company_ids
        .iter()
        .map(|company_id| {
            vec![CellWrite {
                column: p.primary_column_id,
                value: CellValue::Entities(vec![EntityRef {
                    entity_type: EntityKind::Company,
                    entity_id: company_id.to_string(),
                }]),
            }]
        })
        .collect();
    let results = write(
        &s,
        &a,
        &p,
        vec![DatabaseOp::Rows {
            table: p.table_id,
            change: RowsChange::Insert {
                rows,
                ids: Some(explicit_row_ids.clone()),
            },
        }],
    )
    .await
    .unwrap();
    let inserted_rows: Vec<RowId> = match &results[0] {
        OpResult::Rows {
            change: RowsResult::Inserted { rows },
            ..
        } => rows.clone(),
        other => panic!("expected inserted rows, got {other:?}"),
    };
    assert_eq!(inserted_rows, explicit_row_ids);
    let zeta_rows = &inserted_rows[..5_000];
    let alpha_rows = &inserted_rows[5_000..];
    assert!(
        alpha_rows[0] > *zeta_rows.iter().max().unwrap(),
        "every Alpha row ID is greater than every Zeta row ID"
    );

    let asc_query = json!({"sort":[{"column":p.primary_column_id,"direction":"ascending"}]});
    let asc_first_page = query(&s, &a, &p, json!({"query": asc_query})).await;
    assert_eq!(asc_first_page.rows.len(), 500);
    let expected_first_page: Vec<RowId> = alpha_rows
        .iter()
        .chain(zeta_rows[..495].iter())
        .copied()
        .collect();
    assert_eq!(
        asc_first_page
            .rows
            .iter()
            .map(|row| row.row_id)
            .collect::<Vec<_>>(),
        expected_first_page
    );

    let asc_tail = query(
        &s,
        &a,
        &p,
        json!({"after": zeta_rows[4_994], "query": asc_query}),
    )
    .await;
    assert_eq!(
        asc_tail
            .rows
            .iter()
            .map(|row| row.row_id)
            .collect::<Vec<_>>(),
        zeta_rows[4_995..].to_vec()
    );
    assert_eq!(asc_tail.next, None);

    let desc_query = json!({"sort":[{"column":p.primary_column_id,"direction":"descending"}]});
    let desc_first_page = query(&s, &a, &p, json!({"query": desc_query})).await;
    assert_eq!(desc_first_page.rows.len(), 500);
    let expected_desc_first: Vec<RowId> = zeta_rows[4_500..].iter().rev().copied().collect();
    assert_eq!(
        desc_first_page
            .rows
            .iter()
            .map(|row| row.row_id)
            .collect::<Vec<_>>(),
        expected_desc_first
    );

    let desc_tail = query(
        &s,
        &a,
        &p,
        json!({"after": zeta_rows[0], "query": desc_query}),
    )
    .await;
    let expected_desc_tail: Vec<RowId> = alpha_rows.iter().rev().copied().collect();
    assert_eq!(
        desc_tail
            .rows
            .iter()
            .map(|row| row.row_id)
            .collect::<Vec<_>>(),
        expected_desc_tail
    );
    assert_eq!(desc_tail.next, None);

    let all_stored = s
        .read_stored_rows(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &inserted_rows,
        )
        .await
        .unwrap();
    let stored_refs: Vec<_> = all_stored.iter().collect();
    let ranked = s
        .ranked_row_records(
            access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
            &stored_refs,
        )
        .await
        .unwrap();
    assert_eq!(ranked.records.len(), 5_005);
    assert_eq!(ranked.ranks.len(), 5_005);
    assert_eq!(ranked.ranks.get(&company_ids[5_000]), Some(&1));
    assert_eq!(ranked.ranks.get(&company_ids[4_999]), Some(&5_005));
}
