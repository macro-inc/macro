use std::sync::Arc;

use databases_core::models::Viewer;
use entity_access_outbound::PgAccessRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker_core::NoopMacroEventBroker;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;
use {
    databases_outbound::gateway_event_publisher::NoOpTableEventPublisher,
    databases_outbound::pg_cell_store::PgCellStore,
};
use {databases_outbound::wiring::PgDatabasesService, databases_outbound::wiring::build_service};
use {
    entity_access_core::models::MemberTeamRole,
    entity_access_core::service::EntityAccessServiceImpl,
};

use super::helpers::{enable_crm_for_team, purge_trash, purge_trash_until};
use crate::companies_repo::CompaniesRepositoryImpl;
use crate::no_op_resolver::NoOpCompanyMetadataResolver;
use crate::pipelines::PgPipelineRepo;
use crm_core::auth::CrmTeamReceipt;
use crm_core::mailbox_removal::{
    RemovalScope, RemovedRecord, deletion::DeletionCommand, service::MailboxRemovalRepository,
};
use crm_core::model::{CrmError, TeamStage};
use crm_core::pipeline_workflows::*;
use crm_core::pipelines::{Pipeline, PipelineRecordType, PipelineServiceImpl, PipelineSharing};
use crm_core::service::CrmServiceImpl;
use crm_core::stages::DefaultStageStore;

pub(super) const TEAM: Uuid = Uuid::from_u128(0x7e000000_0000_0000_0000_000000000001);
const ADMIN: &str = "macro|admin@removal.example";

type Access = EntityAccessServiceImpl<PgAccessRepository>;
type Databases = PgDatabasesService<NoOpTableEventPublisher, NoopMacroEventBroker, Access>;
type Pipelines =
    PipelineServiceImpl<PgPipelineRepo<PgCellStore<PropertiesPgRepo>>, Databases, Access, Stages>;
pub(super) type Workflows = PipelineWorkflowServiceImpl<
    Pipelines,
    CrmServiceImpl<CompaniesRepositoryImpl, NoOpCompanyMetadataResolver>,
    Access,
>;

pub(super) struct Stages;

impl DefaultStageStore for Stages {
    async fn default_stages(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Option<Vec<TeamStage>>, CrmError> {
        Ok(Some(vec![TeamStage {
            id: Uuid::nil(),
            label: "Lead".into(),
        }]))
    }
}

pub(super) fn company(n: u128) -> Uuid {
    Uuid::from_u128(0xc0000000_0000_0000_0000_000000000000 | n)
}

fn person(company: u128, m: u128) -> Uuid {
    Uuid::from_u128(((0xa0000000 | company) << 96) | m)
}

pub(super) fn friend(n: u128) -> Uuid {
    Uuid::from_u128(0xf0000000_0000_0000_0000_000000000000 | n)
}

pub(super) fn admin() -> Viewer {
    Viewer {
        user_id: MacroUserIdStr::parse_from_str(ADMIN).unwrap().into_owned(),
        acting_bot: None,
    }
}

fn scope() -> RemovalScope {
    RemovalScope {
        team_id: TEAM,
        actor: ADMIN.into(),
        admin: true,
    }
}

pub(super) async fn workflows(pool: &PgPool) -> Workflows {
    enable_crm_for_team(pool, TEAM).await.unwrap();
    let access = Arc::new(Access::new(PgAccessRepository::new(pool.clone())));
    let databases = Arc::new(build_service(
        pool.clone(),
        access.clone(),
        NoOpTableEventPublisher,
        NoopMacroEventBroker,
    ));
    let pipelines = Arc::new(Pipelines::new(
        PgPipelineRepo::new(
            pool.clone(),
            PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
        ),
        databases,
        access.clone(),
        Stages,
    ));
    let crm = Arc::new(CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    ));
    Workflows::new(pipelines, crm, access)
}

/// A team pipeline of `record_type` holding an entry for each of `records`.
pub(super) async fn pipeline(
    workflows: &Workflows,
    record_type: PipelineRecordType,
    records: &[Uuid],
) -> Pipeline {
    let pipeline = workflows
        .create(
            &admin(),
            NewPipeline {
                name: "Deals".into(),
                record_type: Some(record_type),
                sharing: PipelineSharing::Team,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline;
    for record in records {
        workflows
            .add(
                &admin(),
                pipeline.id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(*record)),
                    set: Vec::new(),
                }],
                false,
            )
            .await
            .unwrap();
    }
    pipeline
}

/// The record each of the pipeline's rows names, in row order.
pub(super) async fn entries(pool: &PgPool, pipeline: &Pipeline) -> Vec<String> {
    let cells: Vec<Value> = sqlx::query_scalar(
        "SELECT ep.values FROM entity_properties ep JOIN database_rows r ON r.id::text = ep.entity_id
         JOIN database_columns c ON c.table_id = r.table_id AND c.property_definition_id = ep.property_definition_id
         WHERE r.table_id = $1 AND c.id = $2 ORDER BY r.position",
    )
    .bind(pipeline.table_id.into_uuid())
    .bind(pipeline.primary_column_id.into_uuid())
    .fetch_all(pool)
    .await
    .unwrap();
    cells
        .iter()
        .flat_map(|cell| {
            cell["value"]
                .as_array()
                .unwrap()
                .iter()
                .map(|reference| reference["entity_id"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// What is still filed under each of `ids`: (entity id, table) pairs for
/// their own property values, favorites and notifications.
async fn filed_under(pool: &PgPool, ids: &[Uuid]) -> Vec<(String, String)> {
    let ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    sqlx::query_as(
        "SELECT entity_id, 'value' FROM entity_properties
             WHERE entity_type IN ('COMPANY', 'CONTACT') AND entity_id = ANY($1)
         UNION ALL SELECT entity_id, 'favorite' FROM favorite WHERE entity_id = ANY($1)
         UNION ALL SELECT event_item_id, 'notification' FROM notification WHERE event_item_id = ANY($1)
         ORDER BY 1, 2",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The ids other items' reference values name.
async fn referenced(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT reference->>'entity_id' FROM entity_properties ep,
             jsonb_array_elements(ep.values->'value') reference
         WHERE ep.entity_type = 'TASK' AND ep.values->>'type' = 'EntityReference'
         ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn notify(pool: &PgPool, entity_type: &str, entity_id: Uuid) {
    sqlx::query(
        "INSERT INTO notification (id, notification_event_type, event_item_id, event_item_type, service_sender)
         VALUES ($1, 'crm_discussion', $2, $3, 'test')",
    )
    .bind(Uuid::now_v7())
    .bind(entity_id.to_string())
    .bind(entity_type)
    .execute(pool)
    .await
    .unwrap();
}

pub(super) async fn delete(repo: &CompaniesRepositoryImpl, records: Vec<RemovedRecord>) -> Uuid {
    let set = repo.deletion_set(&scope(), &records).await.unwrap();
    repo.delete_records(
        &scope(),
        &DeletionCommand {
            records,
            revision: set.revision(),
            request_key: Uuid::now_v7(),
            block_domains: false,
        },
    )
    .await
    .unwrap()
    .outcome
    .removal_id
}

fn later() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now() + chrono::Duration::days(31)
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_purge_takes_what_was_filed_under_its_records_and_leaves_references_to_them(
    pool: PgPool,
) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let workflows = workflows(&pool).await;
    let deals = pipeline(
        &workflows,
        PipelineRecordType::Company,
        &[company(3), company(2)],
    )
    .await;
    let people = pipeline(
        &workflows,
        PipelineRecordType::Contact,
        &[friend(6), person(3, 1), friend(1)],
    )
    .await;
    notify(&pool, "crm_company", company(3)).await;
    notify(&pool, "crm_company", company(2)).await;
    let gone = [
        company(3),
        company(0xa),
        company(0x11),
        person(3, 1),
        friend(2),
        friend(6),
        friend(8),
    ];
    let before = referenced(&pool).await;
    assert!(!filed_under(&pool, &gone).await.is_empty());

    delete(
        &repo,
        vec![
            RemovedRecord::Company { id: company(3) },
            RemovedRecord::Company { id: company(0xa) },
            RemovedRecord::Company { id: company(0x11) },
            RemovedRecord::Contact { id: friend(2) },
            RemovedRecord::Contact { id: friend(6) },
            RemovedRecord::Contact { id: friend(8) },
        ],
    )
    .await;
    // While in the Trash, everything waits for a restore.
    assert_eq!(
        entries(&pool, &deals).await,
        [company(3).to_string(), company(2).to_string()]
    );

    let report = purge_trash(&pool, later()).await;

    assert_eq!((report.purged, report.failed), (1, Vec::new()));
    assert_eq!(entries(&pool, &deals).await, [company(2).to_string()]);
    assert_eq!(entries(&pool, &people).await, [friend(1).to_string()]);
    assert_eq!(filed_under(&pool, &gone).await, []);
    assert_eq!(
        filed_under(&pool, &[company(2)]).await,
        [(company(2).to_string(), "notification".to_owned())]
    );
    // A task's Companies and Contacts keep naming the records they named.
    assert_eq!(referenced(&pool).await, before);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_purge_after_a_full_restore_takes_only_the_deletion(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let workflows = workflows(&pool).await;
    let deals = pipeline(&workflows, PipelineRecordType::Company, &[company(3)]).await;
    let removal = delete(&repo, vec![RemovedRecord::Company { id: company(3) }]).await;
    repo.restore(&scope(), removal, None).await.unwrap();

    let report = purge_trash(&pool, later()).await;

    assert_eq!((report.purged, report.failed), (1, Vec::new()));
    assert_eq!(entries(&pool, &deals).await, [company(3).to_string()]);
    assert_eq!(
        filed_under(&pool, &[company(3)]).await,
        [(company(3).to_string(), "value".to_owned())]
    );
    let removals: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_record_removals WHERE id = $1")
            .bind(removal)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(removals, 0);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_removal_that_cannot_be_purged_waits_without_holding_up_the_next(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let stuck = delete(&repo, vec![RemovedRecord::Company { id: company(3) }]).await;
    let next = delete(&repo, vec![RemovedRecord::Company { id: company(2) }]).await;
    sqlx::query("UPDATE crm_record_removals SET removed_by = 'nobody' WHERE id = $1")
        .bind(stuck)
        .execute(&pool)
        .await
        .unwrap();

    let report = purge_trash(&pool, later()).await;

    assert_eq!((report.purged, report.failed), (1, vec![stuck]));
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM crm_record_removals ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(left.contains(&stuck) && !left.contains(&next));
}

async fn removal_left(pool: &PgPool, removal: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM crm_record_removals WHERE id = $1)")
        .bind(removal)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_purge_past_its_deadline_starts_no_removal(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let removal = delete(&repo, vec![RemovedRecord::Company { id: company(3) }]).await;

    let report = purge_trash_until(&pool, later(), std::time::Instant::now()).await;

    assert_eq!(
        (report.purged, report.failed, report.deadline_reached),
        (0, Vec::new(), true)
    );
    assert!(removal_left(&pool, removal).await);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/mailbox_removal.sql")
)]
async fn a_removal_still_purging_at_the_deadline_is_left_for_the_next_run(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let workflows = workflows(&pool).await;
    let deals = pipeline(&workflows, PipelineRecordType::Company, &[company(3)]).await;
    let removal = delete(&repo, vec![RemovedRecord::Company { id: company(3) }]).await;
    // An edit holds the entry, so the purge waits on it after locking the
    // pipeline and its table; without the deadline it would wait out its
    // 5 s lock timeout and fail.
    let entry: Uuid = sqlx::query_scalar("SELECT id FROM database_rows WHERE table_id = $1")
        .bind(deals.table_id.into_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    let mut edit = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM database_rows WHERE id = $1 FOR UPDATE")
        .bind(entry)
        .execute(&mut *edit)
        .await
        .unwrap();

    let report = purge_trash_until(
        &pool,
        later(),
        std::time::Instant::now() + std::time::Duration::from_secs(1),
    )
    .await;

    // The edit is still held, so only a rollback the purge waited for can
    // have let go of the pipeline and its table by now.
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR UPDATE NOWAIT")
        .bind(deals.id)
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM database_tables WHERE id = $1 FOR UPDATE NOWAIT")
        .bind(deals.table_id.into_uuid())
        .execute(&mut *writer)
        .await
        .unwrap();
    writer.rollback().await.unwrap();
    edit.rollback().await.unwrap();
    assert_eq!(
        (report.purged, report.failed, report.deadline_reached),
        (0, Vec::new(), true)
    );
    assert!(removal_left(&pool, removal).await);
    assert_eq!(entries(&pool, &deals).await, [company(3).to_string()]);
    assert_eq!(
        filed_under(&pool, &[company(3)]).await,
        [(company(3).to_string(), "value".to_owned())]
    );
}
