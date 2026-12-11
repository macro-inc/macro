use std::sync::Arc;
use std::time::Duration;

use crm_core::companies_repo::CompaniesRepository as _;
use crm_core::mailbox_removal::RemovedRecord;
use crm_core::pipeline_workflows::{EntryAddition, PipelineWorkflowService as _, RecordTarget};
use crm_core::pipelines::{
    ImportWriteLock, NamedRecords, Pipeline, PipelineLock, PipelineRecordType, PipelineRepo as _,
};
use databases_core::journal::RowChangeKind;
use databases_core::ports::DatabasesRepo as _;
use databases_outbound::pg_cell_store::PgCellStore;
use databases_outbound::pg_databases_repo::PgDatabasesRepo;
use databases_types::{DatabaseOp, RowId, RowsChange, TableVersion};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use sqlx::PgPool;
use uuid::Uuid;

use super::helpers::{insert_company, insert_company_alias, insert_contact_with_source};
use super::trash_purge::{
    TEAM, Workflows, admin, company, delete, entries, friend, pipeline, workflows,
};
use crate::companies_repo::CompaniesRepositoryImpl;
use crate::pipelines::PgPipelineRepo;

const SAM_MAILBOX: Uuid = Uuid::from_u128(0x11000000_0000_0000_0000_000000000001);
const CLEANUP_MIGRATION: i64 = 20261211063519;

fn repo(pool: &PgPool) -> PgPipelineRepo<PgCellStore<PropertiesPgRepo>> {
    PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    )
}

async fn add(workflows: &Workflows, pipeline: Uuid, record: Uuid) -> bool {
    workflows
        .add(
            &admin(),
            pipeline,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(record)),
                set: Vec::new(),
            }],
            false,
        )
        .await
        .is_ok()
}

/// Delete a company or person outright, with no Trash copy.
async fn hard_delete(pool: &PgPool, id: Uuid) {
    sqlx::query(
        "WITH company AS (DELETE FROM crm_companies WHERE id = $1) DELETE FROM crm_contacts WHERE id = $1",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

/// Whether another transaction can take a record's row for deletion right now.
async fn deletable(pool: &PgPool, record_type: PipelineRecordType, id: Uuid) -> bool {
    let sql = match record_type {
        PipelineRecordType::Company => {
            "SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE NOWAIT"
        }
        PipelineRecordType::Contact => {
            "SELECT id FROM crm_contacts WHERE id = $1 FOR UPDATE NOWAIT"
        }
    };
    match sqlx::query(sql).bind(id).fetch_optional(pool).await {
        Ok(_) => true,
        Err(error) => {
            assert_eq!(
                error.as_database_error().and_then(|e| e.code()).as_deref(),
                Some("55P03"),
                "{error}"
            );
            false
        }
    }
}

async fn row_ids(pool: &PgPool, pipeline: &Pipeline) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM database_rows WHERE table_id = $1 ORDER BY position")
        .bind(pipeline.table_id.into_uuid())
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn version(pool: &PgPool, pipeline: &Pipeline) -> i64 {
    sqlx::query_scalar("SELECT version FROM database_tables WHERE id = $1")
        .bind(pipeline.table_id.into_uuid())
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn run_cleanup_migration(pool: &PgPool) {
    let migration = MACRO_DB_MIGRATIONS
        .iter()
        .find(|migration| migration.version == CLEANUP_MIGRATION)
        .unwrap();
    sqlx::raw_sql(&migration.sql).execute(pool).await.unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_row_write_holds_the_records_it_names_and_is_refused_once_one_is_gone(pool: PgPool) {
    let workflows = workflows(&pool).await;
    let repo = repo(&pool);
    let deals = pipeline(&workflows, PipelineRecordType::Company, &[]).await;
    let people = pipeline(&workflows, PipelineRecordType::Contact, &[]).await;
    let companies = [company(2), company(3)];
    let contacts = [friend(1)];
    let named = |record_type, ids| Some(NamedRecords { record_type, ids });

    let PipelineLock::Locked(writing) = repo
        .lock_write(deals.id, named(PipelineRecordType::Company, &companies))
        .await
        .unwrap()
    else {
        panic!("the deals pipeline must lock");
    };
    assert!(!deletable(&pool, PipelineRecordType::Company, company(2)).await);
    assert!(!deletable(&pool, PipelineRecordType::Company, company(3)).await);
    assert!(deletable(&pool, PipelineRecordType::Company, company(4)).await);
    writing.rollback().await.unwrap();
    let ImportWriteLock::Locked(importing) = repo
        .lock_import_write(
            people.id,
            TEAM,
            named(PipelineRecordType::Contact, &contacts),
        )
        .await
        .unwrap()
    else {
        panic!("the people pipeline must lock");
    };
    assert!(!deletable(&pool, PipelineRecordType::Contact, friend(1)).await);
    importing.rollback().await.unwrap();

    hard_delete(&pool, company(3)).await;
    hard_delete(&pool, friend(1)).await;
    assert!(matches!(
        repo.lock_write(deals.id, named(PipelineRecordType::Company, &companies))
            .await
            .unwrap(),
        PipelineLock::RecordGone
    ));
    assert!(matches!(
        repo.lock_import_write(
            people.id,
            TEAM,
            named(PipelineRecordType::Contact, &contacts)
        )
        .await
        .unwrap(),
        ImportWriteLock::RecordGone
    ));
    assert!(matches!(
        repo.lock_write(deals.id, None).await.unwrap(),
        PipelineLock::Locked(_)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn an_entry_added_while_a_cleanup_deletes_its_company_never_outlives_it(pool: PgPool) {
    let workflows = Arc::new(workflows(&pool).await);
    let deals = pipeline(&workflows, PipelineRecordType::Company, &[]).await;
    let solo = insert_company(&pool, TEAM, true, &["solo.example"])
        .await
        .unwrap();
    insert_contact_with_source(&pool, solo, "person@solo.example", SAM_MAILBOX)
        .await
        .unwrap();
    let gate = Arc::new(super::ContactWriteGate::default());
    let mut cleaning = CompaniesRepositoryImpl::new(pool.clone());
    cleaning.after_depopulate_source = Some(gate.clone());
    let cleanup = tokio::spawn(async move {
        cleaning
            .depopulate_contact(&TEAM, &SAM_MAILBOX, "solo.example", "person@solo.example")
            .await
    });
    gate.entered.notified().await;
    // The cleanup has decided the company goes. An entry write that takes no
    // lock on the company finishes here, before the cleanup deletes it.
    let mut adding = tokio::spawn({
        let workflows = workflows.clone();
        let deals = deals.id;
        async move { add(&workflows, deals, solo).await }
    });
    let early = tokio::time::timeout(Duration::from_secs(1), &mut adding).await;
    gate.resume.notify_one();
    let outcome = cleanup.await.unwrap().unwrap();
    let finished_early = early.is_ok();
    let added = match early {
        Ok(added) => added.unwrap(),
        Err(_) => adding.await.unwrap(),
    };

    assert!(outcome.company_deleted);
    assert!(!finished_early, "the write waits for the cleanup");
    assert!(!added, "and is refused once the company is gone");
    assert_eq!(entries(&pool, &deals).await, Vec::<String>::new());
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn the_cleanup_migration_removes_only_entries_whose_record_is_gone_for_good(pool: PgPool) {
    let companies = CompaniesRepositoryImpl::new(pool.clone());
    let workflows = workflows(&pool).await;
    let merged = insert_company(&pool, TEAM, true, &["merged.example"])
        .await
        .unwrap();
    let deals = pipeline(
        &workflows,
        PipelineRecordType::Company,
        &[company(3), company(2), company(0xa), merged, company(4)],
    )
    .await;
    let people = pipeline(
        &workflows,
        PipelineRecordType::Contact,
        &[friend(6), friend(1)],
    )
    .await;
    let deal_rows = row_ids(&pool, &deals).await;
    let people_rows = row_ids(&pool, &people).await;
    let gone = [deal_rows[0], deal_rows[4], people_rows[0]];
    let (deals_version, people_version) =
        (version(&pool, &deals).await, version(&pool, &people).await);

    // In the Trash, waiting for a restore or the purge.
    delete(
        &companies,
        vec![RemovedRecord::Company { id: company(0xa) }],
    )
    .await;
    // Merged away: its id answers for the survivor.
    insert_company_alias(&pool, merged, company(2)).await;
    hard_delete(&pool, merged).await;
    // Deleted outright, as mailbox cleanups did before they kept records a
    // pipeline names.
    hard_delete(&pool, company(3)).await;
    hard_delete(&pool, company(4)).await;
    hard_delete(&pool, friend(6)).await;

    run_cleanup_migration(&pool).await;

    assert_eq!(
        entries(&pool, &deals).await,
        [company(2), company(0xa), merged].map(|id| id.to_string())
    );
    assert_eq!(entries(&pool, &people).await, [friend(1).to_string()]);
    let gone_text: Vec<String> = gone.iter().map(Uuid::to_string).collect();
    let (cells, positions): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM entity_properties WHERE entity_type = 'DATABASE_ROW' AND entity_id = ANY($1)),
                (SELECT count(*) FROM database_view_positions WHERE row_id = ANY($2))",
    )
    .bind(&gone_text)
    .bind(&gone[..])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((cells, positions), (0, 0));

    let journal = PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()));
    for (pipeline, before, removed) in [
        (&deals, deals_version, vec![deal_rows[0], deal_rows[4]]),
        (&people, people_version, vec![people_rows[0]]),
    ] {
        assert_eq!(version(&pool, pipeline).await, before + 1);
        let changes = journal
            .changes_after(pipeline.table_id, TableVersion(before))
            .await
            .unwrap();
        let [change] = &changes[..] else {
            panic!("one journaled change per pipeline, got {}", changes.len());
        };
        let mut removed: Vec<RowId> = removed.into_iter().map(RowId::from_uuid).collect();
        removed.sort_unstable();
        assert_eq!(
            change.change.ops,
            [DatabaseOp::Rows {
                table: pipeline.table_id,
                change: RowsChange::Delete {
                    rows: removed.clone()
                },
            }]
        );
        assert!(change.change.inverse.incomplete);
        let mut touched: Vec<RowId> = change
            .rows
            .iter()
            .inspect(|touch| assert_eq!(touch.kind, RowChangeKind::Delete))
            .map(|touch| touch.row)
            .collect();
        touched.sort_unstable();
        assert_eq!(touched, removed);
    }

    run_cleanup_migration(&pool).await;
    assert_eq!(
        (version(&pool, &deals).await, version(&pool, &people).await),
        (deals_version + 1, people_version + 1),
        "a rerun finds nothing left to remove"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn the_cleanup_migration_skips_a_pipeline_written_past_its_retries(pool: PgPool) {
    let workflows = workflows(&pool).await;
    let busy = pipeline(&workflows, PipelineRecordType::Company, &[company(3)]).await;
    let free = pipeline(&workflows, PipelineRecordType::Company, &[company(3)]).await;
    hard_delete(&pool, company(3)).await;
    let PipelineLock::Locked(writing) = repo(&pool).lock_write(busy.id, None).await.unwrap() else {
        panic!("the busy pipeline must lock");
    };

    run_cleanup_migration(&pool).await;

    assert_eq!(entries(&pool, &busy).await, [company(3).to_string()]);
    assert_eq!(entries(&pool, &free).await, Vec::<String>::new());
    writing.rollback().await.unwrap();
    run_cleanup_migration(&pool).await;
    assert_eq!(entries(&pool, &busy).await, Vec::<String>::new());
}
