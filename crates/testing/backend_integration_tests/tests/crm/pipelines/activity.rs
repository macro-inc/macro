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
    ) -> Result<ImportWriteLock<Self::Guard>, Self::Error> {
        self.inner.lock_import_write(id, team).await
    }
    async fn lock_write(
        &self,
        id: Uuid,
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
        self.inner.lock_write(id).await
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
