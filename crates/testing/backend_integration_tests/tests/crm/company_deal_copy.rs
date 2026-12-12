//! The copy of companies' own Stage, Owner and Revenue into pipelines
//! (migrations 20261203164425 to 20261203180632), over real property values,
//! pipelines made by the legacy Sales copy, and access, and the deal owners a
//! company's discussion reaches afterwards.

use databases_core::storage::DatabaseStorageService;
use databases_outbound::{gateway_event_publisher::NoOpTableEventPublisher, wiring::build_service};
use databases_types::{DatabaseId, position::Position};
use entity_access_core::{
    models::{EntityType as AccessEntityType, MemberTeamRole, ViewAccessLevel},
    ports::EntityAccessService,
    service::EntityAccessServiceImpl,
};
use entity_access_outbound::PgAccessRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker_core::NoopMacroEventBroker;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_core::{
    PropertiesService, PropertiesServiceImpl, TagColor, database_cell_writer::DatabaseCellWriter,
};
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use properties_types::{EntityReference, EntityType, service::property_value::PropertyValue};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::{collections::HashMap, sync::Arc};
use system_properties_core::model::{StageOption, SystemPropertyKey};
use uuid::Uuid;

const OWNER: &str = "macro|deal-copy-owner@example.com";
const MEMBER: &str = "macro|deal-copy-member@example.com";
const OUTSIDER: &str = "macro|deal-copy-outsider@example.com";
const LEGACY_SALES_COPY: i64 = 20261007172435;
const DEAL_COPY: i64 = 20261203164425;
const COPY_FIELDS: i64 = 20261203180632;
const COLUMNS: [&str; 6] = [
    "Company",
    "Stage",
    "Outcome",
    "Owner",
    "Revenue",
    "Revenue currency",
];
const DEFAULT_STAGES: [&str; 7] = [
    "Lead",
    "Qualified",
    "Demo",
    "Trial",
    "Negotiation",
    "Customer",
    "Churned",
];

const RETRY_BEFORE_CLEANUP: i64 = 20261207220315;
const CLEANUP_DEAL_VALUES: i64 = 20261207220738;

async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    // These historical-copy tests intentionally stop before source deletion so
    // lock tests do not contend with later unrelated DDL migrations.
    sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < RETRY_BEFORE_CLEANUP)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    }
    .run(pool)
    .await
}

/// Applies the full current schema except the retry and source-deletion calls
/// so tests that exercise current repositories (such as restore) see current
/// columns while keeping uncopied source rows observable.
async fn migrate_past_cleanup(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| {
                    !matches!(
                        migration.version,
                        RETRY_BEFORE_CLEANUP | CLEANUP_DEAL_VALUES
                    )
                })
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    }
    .run(pool)
    .await
}

async fn migrate_below(pool: &PgPool, version: i64) {
    sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < version)
                .cloned()
                .collect(),
        ),
        ..sqlx::migrate::Migrator::DEFAULT
    }
    .run(pool)
    .await
    .unwrap();
}

/// Run the copy again, as the release that deletes the company values does first.
async fn rerun(pool: &PgPool) {
    sqlx::query!(
        "DELETE FROM _sqlx_migrations WHERE version = $1",
        COPY_FIELDS
    )
    .execute(pool)
    .await
    .unwrap();
    migrate(pool).await.unwrap();
}

/// A team of OWNER and MEMBER with CRM on, on the schema before `version`.
async fn fixture(pool: &PgPool, version: i64) -> Uuid {
    // sqlx::test owns this disposable database; templates may already be migrated.
    sqlx::raw_sql("DROP SCHEMA public CASCADE; CREATE SCHEMA public;")
        .execute(pool)
        .await
        .unwrap();
    migrate_below(pool, version).await;
    for id in [OWNER, MEMBER, OUTSIDER] {
        let uid = macro_uuid::generate_uuid_v7();
        sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)", uid, id).execute(pool).await.unwrap();
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
            id,
            uid
        )
        .execute(pool)
        .await
        .unwrap();
    }
    let team = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Deal team', $2)",
        team,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();
    for id in [OWNER, MEMBER] {
        sqlx::query!(
            "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
            team,
            id
        )
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query!(
        "INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, true)",
        team
    )
    .execute(pool)
    .await
    .unwrap();
    team
}

async fn company(pool: &PgPool, team: Uuid, hidden: bool) -> Uuid {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO crm_companies (id, team_id, hidden, first_interaction, last_interaction) VALUES ($1, $2, $3, now(), now())", id, team, hidden).execute(pool).await.unwrap();
    id
}

async fn value(pool: &PgPool, company: Uuid, definition: Uuid, value: PropertyValue) {
    let mut tx = pool.begin().await.unwrap();
    PropertiesPgRepo::new(pool.clone())
        .upsert_entity_property_in(
            &mut tx,
            &EntityReference {
                entity_type: EntityType::Company,
                entity_id: company.to_string(),
                specific_message_id: None,
            },
            definition,
            Some(value),
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// Stores JSON that no current writer produces.
async fn corrupt(pool: &PgPool, company: Uuid, definition: Uuid, values: Value) {
    let updated = sqlx::query!(
        "UPDATE entity_properties SET values = $3 \
         WHERE entity_type = 'COMPANY' AND entity_id = $1 AND property_definition_id = $2",
        company.to_string(),
        definition,
        values,
    )
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(updated.rows_affected(), 1);
}

async fn stage(pool: &PgPool, company: Uuid, option: StageOption) {
    value(
        pool,
        company,
        SystemPropertyKey::Stage.uuid(),
        PropertyValue::SelectOption(vec![option.uuid()]),
    )
    .await;
}

fn user(id: &str) -> PropertyValue {
    PropertyValue::EntityRef(vec![EntityReference {
        entity_type: EntityType::User,
        entity_id: id.into(),
        specific_message_id: None,
    }])
}

async fn owner(pool: &PgPool, company: Uuid, id: &str) {
    value(
        pool,
        company,
        SystemPropertyKey::CompanyOwner.uuid(),
        user(id),
    )
    .await;
}

async fn revenue(pool: &PgPool, company: Uuid, amount: f64) {
    value(
        pool,
        company,
        SystemPropertyKey::Revenue.uuid(),
        PropertyValue::Num(amount),
    )
    .await;
}

struct Copy {
    pipeline: Uuid,
    row: Uuid,
    copied: bool,
    source_values: Value,
    stage_label: Option<String>,
}

async fn copy(pool: &PgPool, company: Uuid) -> Option<Copy> {
    sqlx::query_as!(
        Copy,
        "SELECT pipeline_id AS pipeline, row_id AS row, copied, source_values, stage_label FROM crm_company_deal_copies WHERE company_id = $1",
        company
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

macro_rules! count {
    ($pool:expr, $sql:literal) => {
        sqlx::query_scalar!($sql)
            .fetch_one($pool)
            .await
            .unwrap()
            .unwrap_or_default()
    };
}

/// The pipelines named "Company deals", oldest first: (id, database, table).
async fn deal_pipelines(pool: &PgPool, team: Uuid) -> Vec<(Uuid, Uuid, Uuid)> {
    sqlx::query!(
        "SELECT id, database_id, table_id FROM crm_pipeline_entities WHERE team_id = $1 AND name = 'Company deals' ORDER BY created_at, id",
        team
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.id, row.database_id, row.table_id))
    .collect()
}

/// A row's cells by field name; select values as their labels.
async fn cells(pool: &PgPool, row: Uuid) -> HashMap<String, Value> {
    sqlx::query!(
        r#"SELECT d.display_name AS "name!", ep.values AS "values!",
               (SELECT o.string_value FROM property_options o
                WHERE o.id::text = ep.values -> 'value' ->> 0) AS label
           FROM entity_properties ep JOIN property_definitions d ON d.id = ep.property_definition_id
           WHERE ep.entity_type = 'DATABASE_ROW' AND ep.entity_id = $1"#,
        row.to_string()
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|cell| {
        let value = if cell.values["type"] == "SelectOption" {
            json!(cell.label)
        } else {
            cell.values
        };
        (cell.name, value)
    })
    .collect()
}

/// A pipeline field's options: (label, color), in order.
async fn options(pool: &PgPool, table: Uuid, field: &str) -> Vec<(String, Option<String>)> {
    sqlx::query!(
        r#"SELECT o.string_value AS "label!", o.color FROM database_columns c
           JOIN property_definitions d ON d.id = c.property_definition_id
           JOIN property_options o ON o.property_definition_id = d.id
           WHERE c.table_id = $1 AND d.display_name = $2 ORDER BY o.display_order"#,
        table,
        field
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|option| (option.label, option.color))
    .collect()
}

fn colored(labels: &[&str]) -> Vec<(String, Option<String>)> {
    labels
        .iter()
        .enumerate()
        .map(|(position, label)| {
            (
                label.to_string(),
                Some(TagColor::for_position(position).hex().to_owned()),
            )
        })
        .collect()
}

#[sqlx::test(migrations = false)]
async fn copies_company_values_into_one_company_deals_pipeline(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let full = company(&pool, team, false).await;
    stage(&pool, full, StageOption::Demo).await;
    owner(&pool, full, MEMBER).await;
    revenue(&pool, full, 1250.75).await;
    let staged = company(&pool, team, false).await;
    stage(&pool, staged, StageOption::Customer).await;
    let owned = company(&pool, team, false).await;
    owner(&pool, owned, OWNER).await;
    let earning = company(&pool, team, false).await;
    revenue(&pool, earning, 42.0).await;
    let bare = company(&pool, team, false).await;
    let cleared = company(&pool, team, false).await;
    value(
        &pool,
        cleared,
        SystemPropertyKey::Stage.uuid(),
        PropertyValue::SelectOption(vec![]),
    )
    .await;
    let hidden = company(&pool, team, true).await;
    stage(&pool, hidden, StageOption::Lead).await;
    let company_values = count!(
        &pool,
        "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
    );

    migrate(&pool).await.unwrap();

    let [(pipeline, database, table)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    let made = sqlx::query!(
        "SELECT record_type, user_id, commercial_fields FROM crm_pipeline_entities WHERE id = $1",
        pipeline
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(made.record_type.as_deref(), Some("company"));
    assert_eq!(made.user_id, OWNER);
    let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let tables = build_service(
        pool.clone(),
        access.clone(),
        NoOpTableEventPublisher,
        NoopMacroEventBroker,
    )
    .storage_tables(DatabaseId::from_uuid(database), None)
    .await
    .unwrap();
    assert_eq!(tables.len(), 1);
    let columns = &tables[0].columns;
    assert_eq!(
        columns
            .iter()
            .map(|column| column.definition.definition.display_name.as_str())
            .collect::<Vec<_>>(),
        COLUMNS
    );
    let positions = sqlx::query_scalar!(
        r#"SELECT position AS "position!" FROM database_columns WHERE table_id = $1 ORDER BY position COLLATE "C""#,
        table
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let blueprint = databases_types::position::keys_between(None, None, COLUMNS.len())
        .unwrap()
        .iter()
        .map(Position::to_string)
        .collect::<Vec<_>>();
    assert_eq!(positions, blueprint);
    let id_of = |name: &str| {
        columns
            .iter()
            .find(|column| column.definition.definition.display_name == name)
            .unwrap()
            .column
            .id
            .to_string()
    };
    assert_eq!(
        made.commercial_fields,
        json!({"outcome": id_of("Outcome"), "money": [{"amount": id_of("Revenue"), "currency": id_of("Revenue currency")}]})
    );
    assert_eq!(
        options(&pool, table, "Stage").await,
        colored(&DEFAULT_STAGES)
    );
    assert_eq!(
        options(&pool, table, "Outcome").await,
        colored(&["Open", "Won", "Lost", "Declined"])
    );

    let full_copy = copy(&pool, full).await.unwrap();
    assert!(full_copy.copied);
    assert_eq!(full_copy.pipeline, pipeline);
    assert_eq!(
        full_copy.source_values,
        json!({
            SystemPropertyKey::Stage.uuid().to_string(): {"type": "SelectOption", "value": [StageOption::Demo.uuid()]},
            SystemPropertyKey::CompanyOwner.uuid().to_string(): user(MEMBER),
            SystemPropertyKey::Revenue.uuid().to_string(): {"type": "Number", "value": 1250.75},
        })
    );
    let full_cells = cells(&pool, full_copy.row).await;
    assert_eq!(
        full_cells["Company"],
        json!({"type": "EntityReference", "value": [{"entity_type": "COMPANY", "entity_id": full.to_string(), "specific_message_id": null}]})
    );
    assert_eq!(full_cells["Stage"], json!("Demo"));
    assert_eq!(
        full_cells["Owner"],
        serde_json::to_value(user(MEMBER)).unwrap()
    );
    assert_eq!(
        full_cells["Revenue"],
        json!({"type": "Number", "value": 1250.75})
    );
    assert_eq!(full_cells["Outcome"], json!("Open"));
    assert_eq!(full_cells["Revenue currency"], json!("USD"));
    let owned_cells = cells(&pool, copy(&pool, owned).await.unwrap().row).await;
    assert_eq!(
        owned_cells
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>(),
        ["Company", "Outcome", "Owner", "Revenue currency"].into()
    );
    assert_eq!(
        cells(&pool, copy(&pool, staged).await.unwrap().row).await["Stage"],
        json!("Customer")
    );
    assert!(copy(&pool, earning).await.unwrap().copied);
    for untouched in [bare, cleared, hidden] {
        assert!(copy(&pool, untouched).await.is_none());
    }
    assert_eq!(
        count!(&pool, "SELECT count(*) FROM crm_company_deal_copies"),
        4
    );

    let mut companies = vec![full, staged, owned, earning];
    companies.sort();
    let rows = sqlx::query!(
        r#"SELECT r.id, r.position, r.created_by, l.company_id FROM database_rows r
           JOIN crm_company_deal_copies l ON l.row_id = r.id
           WHERE r.table_id = $1 ORDER BY r.position COLLATE "C""#,
        table
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        rows.iter().map(|row| row.company_id).collect::<Vec<_>>(),
        companies
    );
    for row in rows {
        assert_eq!(row.id.get_version_num(), 7);
        assert_eq!(row.created_by.as_deref(), Some(OWNER));
        row.position.parse::<Position>().unwrap();
    }
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        company_values
    );

    for actor in [OWNER, MEMBER, OUTSIDER] {
        let user = MacroUserIdStr::parse_from_str(actor).unwrap().into_owned();
        let result = access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                &user,
                None,
                &pipeline.to_string(),
                AccessEntityType::CrmPipeline,
            )
            .await;
        assert_eq!(result.is_ok(), actor != OUTSIDER);
        let result = access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                &user,
                None,
                &database.to_string(),
                AccessEntityType::Database,
            )
            .await;
        assert!(
            result.is_err(),
            "core storage must not grant database app access"
        );
    }
}

/// (pipeline, its Stage field's definition) of the legacy Sales copy.
async fn sales(pool: &PgPool, team: Uuid) -> (Uuid, Uuid) {
    let row = sqlx::query!(
        r#"SELECT p.id, d.id AS definition FROM crm_pipeline_entities p
           JOIN database_columns c ON c.table_id = p.table_id
           JOIN property_definitions d ON d.id = c.property_definition_id AND d.display_name = 'Stage'
           WHERE p.team_id = $1 AND p.name = 'Sales'"#,
        team
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (row.id, row.definition)
}

async fn sales_row(pool: &PgPool, pipeline: Uuid, company: Uuid) -> Uuid {
    sqlx::query_scalar!(
        r#"SELECT r.id FROM crm_pipeline_entities p
           JOIN database_columns c ON c.id = p.primary_column_id
           JOIN entity_properties ep ON ep.property_definition_id = c.property_definition_id
             AND ep.entity_type = 'DATABASE_ROW'
           JOIN database_rows r ON r.id::text = ep.entity_id
           WHERE p.id = $1 AND ep.values -> 'value' -> 0 ->> 'entity_id' = $2"#,
        pipeline,
        company.to_string()
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn entries_that_already_hold_the_values_are_recorded_not_copied(pool: PgPool) {
    let team = fixture(&pool, LEGACY_SALES_COPY).await;
    let same = company(&pool, team, false).await;
    stage(&pool, same, StageOption::Demo).await;
    owner(&pool, same, MEMBER).await;
    let moved = company(&pool, team, false).await;
    stage(&pool, moved, StageOption::Lead).await;
    let reassigned = company(&pool, team, false).await;
    stage(&pool, reassigned, StageOption::Trial).await;
    migrate_below(&pool, DEAL_COPY).await;
    let (sales, sales_stage) = sales(&pool, team).await;
    // The entry's label differs only in case and spacing: it still agrees.
    sqlx::query!(
        "UPDATE property_options SET string_value = ' demo ' WHERE property_definition_id = $1 AND string_value = 'Demo'",
        sales_stage
    )
    .execute(&pool)
    .await
    .unwrap();
    stage(&pool, moved, StageOption::Negotiation).await;
    owner(&pool, reassigned, OWNER).await;
    let newcomer = company(&pool, team, false).await;
    revenue(&pool, newcomer, 10.0).await;
    let sales_rows = count!(&pool, "SELECT count(*) FROM database_rows");

    migrate(&pool).await.unwrap();

    let present = copy(&pool, same).await.unwrap();
    assert!(!present.copied);
    assert_eq!(
        present.source_values,
        json!({
            SystemPropertyKey::Stage.uuid().to_string(): {"type": "SelectOption", "value": [StageOption::Demo.uuid()]},
            SystemPropertyKey::CompanyOwner.uuid().to_string(): user(MEMBER),
        })
    );
    assert_eq!(present.stage_label.as_deref(), Some("Demo"));
    assert_eq!(present.pipeline, sales);
    assert_eq!(present.row, sales_row(&pool, sales, same).await);
    let [(deals, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    for copied in [moved, reassigned, newcomer] {
        let copied = copy(&pool, copied).await.unwrap();
        assert!(copied.copied);
        assert_eq!(copied.pipeline, deals);
    }
    let moved_copy = copy(&pool, moved).await.unwrap();
    assert_eq!(moved_copy.stage_label.as_deref(), Some("Negotiation"));
    assert_eq!(
        cells(&pool, moved_copy.row).await["Stage"],
        json!("Negotiation")
    );
    let reassigned_cells = cells(&pool, copy(&pool, reassigned).await.unwrap().row).await;
    assert_eq!(reassigned_cells["Stage"], json!("Trial"));
    assert_eq!(
        reassigned_cells["Owner"],
        serde_json::to_value(user(OWNER)).unwrap()
    );
    assert_eq!(
        cells(&pool, sales_row(&pool, sales, moved).await).await["Stage"],
        json!("Lead")
    );
    assert_eq!(
        count!(&pool, "SELECT count(*) FROM database_rows"),
        sales_rows + 3
    );
    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        0
    );
    assert_eq!(copy(&pool, same).await.unwrap().row, present.row);
}

#[sqlx::test(migrations = false)]
async fn a_team_whose_values_all_sit_in_pipelines_gets_none(pool: PgPool) {
    let team = fixture(&pool, LEGACY_SALES_COPY).await;
    let held = company(&pool, team, false).await;
    stage(&pool, held, StageOption::Demo).await;
    revenue(&pool, held, 5.0).await;
    migrate_below(&pool, DEAL_COPY).await;

    migrate(&pool).await.unwrap();

    assert!(deal_pipelines(&pool, team).await.is_empty());
    assert!(!copy(&pool, held).await.unwrap().copied);
}

#[sqlx::test(migrations = false)]
async fn an_amount_in_another_currency_is_not_the_companys_revenue(pool: PgPool) {
    let team = fixture(&pool, LEGACY_SALES_COPY).await;
    let euros = company(&pool, team, false).await;
    revenue(&pool, euros, 100.0).await;
    migrate_below(&pool, DEAL_COPY).await;
    let (sales, _) = sales(&pool, team).await;
    let row = sales_row(&pool, sales, euros).await;
    let changed = sqlx::query!(
        r#"UPDATE entity_properties cell
           SET values = jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array(o.id))
           FROM crm_pipeline_entities p
           CROSS JOIN LATERAL jsonb_array_elements(p.commercial_fields -> 'money') pair
           JOIN database_columns cc ON cc.id::text = pair ->> 'currency'
           JOIN property_options o ON o.property_definition_id = cc.property_definition_id
             AND o.string_value = 'EUR'
           WHERE p.id = $1 AND cell.entity_type = 'DATABASE_ROW' AND cell.entity_id = $2
             AND cell.property_definition_id = cc.property_definition_id"#,
        sales,
        row.to_string()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(changed.rows_affected(), 1);

    migrate(&pool).await.unwrap();

    let copied = copy(&pool, euros).await.unwrap();
    assert!(copied.copied);
    assert_ne!(copied.pipeline, sales);
    let cells = cells(&pool, copied.row).await;
    assert_eq!(cells["Revenue"], json!({"type": "Number", "value": 100.0}));
    assert_eq!(cells["Revenue currency"], json!("USD"));
}

#[sqlx::test(migrations = false)]
async fn entries_in_trashed_pipelines_do_not_count(pool: PgPool) {
    let team = fixture(&pool, LEGACY_SALES_COPY).await;
    let held = company(&pool, team, false).await;
    stage(&pool, held, StageOption::Demo).await;
    migrate_below(&pool, DEAL_COPY).await;
    let (sales, _) = sales(&pool, team).await;
    sqlx::query!(
        "UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1",
        sales
    )
    .execute(&pool)
    .await
    .unwrap();

    migrate(&pool).await.unwrap();

    let copied = copy(&pool, held).await.unwrap();
    assert!(copied.copied);
    assert_ne!(copied.pipeline, sales);
}

/// Take away the team's grant on a pipeline, leaving it to its owner alone.
async fn unshare(pool: &PgPool, pipeline: Uuid) {
    let removed = sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND entity_type = 'crm_pipeline' AND source_type = 'team'",
        pipeline
    )
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(removed.rows_affected(), 1);
}

#[sqlx::test(migrations = false)]
async fn entries_in_pipelines_the_team_cannot_see_do_not_count(pool: PgPool) {
    let team = fixture(&pool, LEGACY_SALES_COPY).await;
    let held = company(&pool, team, false).await;
    stage(&pool, held, StageOption::Demo).await;
    migrate_below(&pool, DEAL_COPY).await;
    let (sales, _) = sales(&pool, team).await;
    unshare(&pool, sales).await;

    migrate(&pool).await.unwrap();

    let copied = copy(&pool, held).await.unwrap();
    assert!(copied.copied);
    assert_ne!(copied.pipeline, sales);
}

/// Another team with CRM on, of `owner` alone.
async fn another_team(pool: &PgPool, owner: &str) -> Uuid {
    let team = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Other deal team', $2)",
        team,
        owner
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        team,
        owner
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, true)",
        team
    )
    .execute(pool)
    .await
    .unwrap();
    team
}

#[sqlx::test(migrations = false)]
async fn a_team_whose_entries_stay_busy_has_its_companies_copied_alone(pool: PgPool) {
    let busy_team = fixture(&pool, LEGACY_SALES_COPY).await;
    let busy = company(&pool, busy_team, false).await;
    stage(&pool, busy, StageOption::Demo).await;
    let calm_team = another_team(&pool, OUTSIDER).await;
    let calm = company(&pool, calm_team, false).await;
    stage(&pool, calm, StageOption::Demo).await;
    migrate_below(&pool, DEAL_COPY).await;
    let (busy_sales, _) = sales(&pool, busy_team).await;
    let busy_row = sales_row(&pool, busy_sales, busy).await;
    let (calm_sales, _) = sales(&pool, calm_team).await;
    let mut writer = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM entity_properties WHERE entity_type = 'DATABASE_ROW' AND entity_id = $1 LIMIT 1 FOR UPDATE",
        busy_row.to_string()
    )
    .fetch_one(&mut *writer)
    .await
    .unwrap();

    // Keep the deliberately held property lock within the original copy:
    // later, unrelated property DDL must not run under this test's writer.
    migrate_below(&pool, COPY_FIELDS + 1).await;

    let copied = copy(&pool, busy).await.unwrap();
    assert!(copied.copied);
    assert_ne!(copied.pipeline, busy_sales);
    let present = copy(&pool, calm).await.unwrap();
    assert!(!present.copied);
    assert_eq!(present.pipeline, calm_sales);
    assert!(deal_pipelines(&pool, calm_team).await.is_empty());
    writer.rollback().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn customized_stages_copy_as_the_record_showed_them(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let definition = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, 'Deal Stage', 'SELECT_STRING', false, false)", definition, team).execute(&pool).await.unwrap();
    let discovery = macro_uuid::generate_uuid_v7();
    let won = macro_uuid::generate_uuid_v7();
    let demo = macro_uuid::generate_uuid_v7();
    for (order, (id, label)) in [
        (discovery, "Discovery"),
        (won, "Closed Won"),
        (demo, "DEMO"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query!("INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, $3, $4)", id, definition, label, order as i32).execute(&pool).await.unwrap();
    }
    sqlx::query!(
        "UPDATE team_crm_settings SET legacy_stage_ids = $2 WHERE team_id = $1",
        team,
        json!({StageOption::Lead.uuid().to_string(): discovery})
    )
    .execute(&pool)
    .await
    .unwrap();
    let direct = company(&pool, team, false).await;
    value(
        &pool,
        direct,
        definition,
        PropertyValue::SelectOption(vec![won]),
    )
    .await;
    stage(&pool, direct, StageOption::Lead).await;
    let mapped = company(&pool, team, false).await;
    stage(&pool, mapped, StageOption::Lead).await;
    value(
        &pool,
        mapped,
        definition,
        PropertyValue::SelectOption(vec![]),
    )
    .await;
    let by_label = company(&pool, team, false).await;
    stage(&pool, by_label, StageOption::Demo).await;
    let unmapped = company(&pool, team, false).await;
    stage(&pool, unmapped, StageOption::Trial).await;
    owner(&pool, unmapped, MEMBER).await;
    let unmapped_only = company(&pool, team, false).await;
    stage(&pool, unmapped_only, StageOption::Trial).await;
    // A team with its own stages and no CRM settings yet.
    let other = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Other team', $2)",
        other,
        OUTSIDER
    )
    .execute(&pool)
    .await
    .unwrap();
    let other_definition = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, 'Deal Stage', 'SELECT_STRING', false, false)", other_definition, other).execute(&pool).await.unwrap();
    let alpha = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, 'Alpha', 0)", alpha, other_definition).execute(&pool).await.unwrap();

    migrate(&pool).await.unwrap();

    let defaults = sqlx::query!(
        "SELECT team_id, crm_enabled, default_stages FROM team_crm_settings ORDER BY team_id = $1 DESC",
        team
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        defaults[0].default_stages,
        Some(json!([
            {"id": discovery, "label": "Discovery"},
            {"id": won, "label": "Closed Won"},
            {"id": demo, "label": "DEMO"},
        ]))
    );
    assert_eq!(defaults[1].team_id, other);
    assert!(!defaults[1].crm_enabled);
    assert_eq!(
        defaults[1].default_stages,
        Some(json!([{"id": alpha, "label": "Alpha"}]))
    );

    let [(_, _, table)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    assert_eq!(
        options(&pool, table, "Stage").await,
        colored(&["Discovery", "Closed Won", "DEMO"])
    );
    let label = async |company| cells(&pool, copy(&pool, company).await.unwrap().row).await;
    assert_eq!(
        copy(&pool, direct).await.unwrap().source_values,
        json!({
            definition.to_string(): {"type": "SelectOption", "value": [won]},
            SystemPropertyKey::Stage.uuid().to_string(): {"type": "SelectOption", "value": [StageOption::Lead.uuid()]},
        })
    );
    let direct_cells = label(direct).await;
    assert_eq!(direct_cells["Stage"], json!("Closed Won"));
    assert_eq!(direct_cells["Outcome"], json!("Won"));
    assert_eq!(label(mapped).await["Stage"], json!("Discovery"));
    assert_eq!(label(by_label).await["Stage"], json!("DEMO"));
    let unmapped_cells = label(unmapped).await;
    assert!(!unmapped_cells.contains_key("Stage"));
    assert_eq!(unmapped_cells["Outcome"], json!("Open"));
    assert!(copy(&pool, unmapped_only).await.is_none());
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM property_options WHERE property_definition_id = $1",
            definition
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(3)
    );
    migrate_past_cleanup(&pool).await.unwrap();
    let retired_before = sqlx::query_scalar!(
        "SELECT property_definition_id FROM crm_retired_company_deal_definitions WHERE property_definition_id = ANY($1::uuid[])",
        &[definition, other_definition]
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        retired_before,
        vec![definition],
        "only definitions handled by the copy are recorded in crm_retired_company_deal_definitions"
    );
    for target in [direct, mapped, by_label, unmapped, unmapped_only] {
        assert!(
            read_company_property_ids(&pool, OWNER, target)
                .await
                .is_empty(),
            "company {target} hides all system and team Deal Stage fields unconditionally"
        );
    }
    assert!(
        sqlx::query_scalar!(
            "SELECT stage_label FROM crm_company_deal_copies WHERE company_id = $1",
            unmapped
        )
        .fetch_one(&pool)
        .await
        .unwrap()
        .is_none()
    );

    // Even before `other_definition` is recorded in `crm_retired_company_deal_definitions`,
    // company reads omit it under the shared write-freeze predicate; once the copy captures
    // `other_definition` in `source_values`, the ledger records it too.
    value(
        &pool,
        direct,
        other_definition,
        PropertyValue::SelectOption(vec![alpha]),
    )
    .await;
    assert!(
        read_company_property_ids(&pool, OWNER, direct)
            .await
            .is_empty(),
        "unrecorded team Deal Stage is omitted on company reads before any ledger copy"
    );
    sqlx::query!(
        "UPDATE property_options SET string_value = 'Closed Won' WHERE id = $1",
        alpha
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("SELECT crm_copy_company_deal_fields($1, true)", &[direct])
        .execute(&pool)
        .await
        .unwrap();
    let mut retired = sqlx::query_scalar!(
        "SELECT property_definition_id FROM crm_retired_company_deal_definitions WHERE property_definition_id = ANY($1::uuid[])",
        &[definition, other_definition]
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    retired.sort();
    let mut expected_retired = vec![definition, other_definition];
    expected_retired.sort();
    assert_eq!(retired, expected_retired);

    // Changing the stored direct stage value keeps all retired deal fields hidden
    // on company reads while leaving the stored row in place.
    value(
        &pool,
        direct,
        definition,
        PropertyValue::SelectOption(vec![discovery]),
    )
    .await;
    assert!(
        read_company_property_ids(&pool, OWNER, direct)
            .await
            .is_empty()
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1 AND property_definition_id = $2",
            direct.to_string(),
            definition
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(1)
    );
}

#[sqlx::test(migrations = false)]
async fn company_property_reads_hide_retired_deal_definitions_unconditionally(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;
    use crm_outbound::companies_repo::CompaniesRepositoryImpl;

    let team = fixture(&pool, DEAL_COPY).await;
    let deal_stage = macro_uuid::generate_uuid_v7();
    let region = macro_uuid::generate_uuid_v7();
    for (id, name, data_type) in [
        (deal_stage, "Deal Stage", "SELECT_STRING"),
        (region, "Region", "STRING"),
    ] {
        sqlx::query!(
            "INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, $3, $4::property_data_type, false, false)",
            id,
            team,
            name,
            data_type as _
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let stage_opt = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, 'Negotiation', 0)",
        stage_opt,
        deal_stage
    )
    .execute(&pool)
    .await
    .unwrap();

    // Copied company, mismatched-stage company (no stage_label in ledger),
    // archived uncopied company, and a contact sharing the same team Deal Stage.
    let copied_company = company(&pool, team, false).await;
    value(
        &pool,
        copied_company,
        deal_stage,
        PropertyValue::SelectOption(vec![stage_opt]),
    )
    .await;
    owner(&pool, copied_company, MEMBER).await;
    revenue(&pool, copied_company, 400.0).await;
    value(
        &pool,
        copied_company,
        region,
        PropertyValue::Str("North".into()),
    )
    .await;

    let mismatched_company = company(&pool, team, false).await;
    stage(&pool, mismatched_company, StageOption::Lead).await;
    owner(&pool, mismatched_company, OWNER).await;
    value(
        &pool,
        mismatched_company,
        region,
        PropertyValue::Str("East".into()),
    )
    .await;

    let archived_company = company(&pool, team, true).await;
    value(
        &pool,
        archived_company,
        deal_stage,
        PropertyValue::SelectOption(vec![stage_opt]),
    )
    .await;
    stage(&pool, archived_company, StageOption::Qualified).await;
    owner(&pool, archived_company, OWNER).await;
    revenue(&pool, archived_company, 900.0).await;
    value(
        &pool,
        archived_company,
        region,
        PropertyValue::Str("West".into()),
    )
    .await;

    let contact_id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction) VALUES ($1, $2, 'person@example.com', now(), now())",
        contact_id,
        copied_company
    )
    .execute(&pool)
    .await
    .unwrap();
    {
        let mut tx = pool.begin().await.unwrap();
        let repo = PropertiesPgRepo::new(pool.clone());
        for (def_id, prop_value) in [
            (deal_stage, PropertyValue::SelectOption(vec![stage_opt])),
            (region, PropertyValue::Str("North".into())),
        ] {
            repo.upsert_entity_property_in(
                &mut tx,
                &EntityReference {
                    entity_type: EntityType::Contact,
                    entity_id: contact_id.to_string(),
                    specific_message_id: None,
                },
                def_id,
                Some(prop_value),
            )
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();
    }

    migrate_past_cleanup(&pool).await.unwrap();
    sqlx::query!(
        "UPDATE team_user SET team_role = 'owner' WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    // Uncopied visible company added after the copy (never in ledger), plus a
    // second team whose Deal Stage was never recorded in
    // crm_retired_company_deal_definitions.
    let uncopied_company = company(&pool, team, false).await;
    value(
        &pool,
        uncopied_company,
        deal_stage,
        PropertyValue::SelectOption(vec![stage_opt]),
    )
    .await;
    stage(&pool, uncopied_company, StageOption::Lead).await;
    owner(&pool, uncopied_company, MEMBER).await;
    revenue(&pool, uncopied_company, 100.0).await;
    value(
        &pool,
        uncopied_company,
        region,
        PropertyValue::Str("South".into()),
    )
    .await;

    let other_team = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Unrecorded team', $2)",
        other_team,
        OUTSIDER
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')",
        other_team,
        OUTSIDER
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, true)",
        other_team
    )
    .execute(&pool)
    .await
    .unwrap();
    let unrecorded_deal_stage = macro_uuid::generate_uuid_v7();
    let other_region = macro_uuid::generate_uuid_v7();
    for (id, name, data_type) in [
        (unrecorded_deal_stage, "Deal Stage", "SELECT_STRING"),
        (other_region, "Region", "STRING"),
    ] {
        sqlx::query!(
            "INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, $3, $4::property_data_type, false, false)",
            id,
            other_team,
            name,
            data_type as _
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    let unrecorded_opt = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, 'Qualified', 0)",
        unrecorded_opt,
        unrecorded_deal_stage
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_retired_company_deal_definitions WHERE property_definition_id = $1",
            unrecorded_deal_stage
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    let other_company = company(&pool, other_team, false).await;
    value(
        &pool,
        other_company,
        unrecorded_deal_stage,
        PropertyValue::SelectOption(vec![unrecorded_opt]),
    )
    .await;
    value(
        &pool,
        other_company,
        other_region,
        PropertyValue::Str("Central".into()),
    )
    .await;
    let other_contact = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction) VALUES ($1, $2, 'other@example.com', now(), now())",
        other_contact,
        other_company
    )
    .execute(&pool)
    .await
    .unwrap();
    {
        let mut tx = pool.begin().await.unwrap();
        let repo = PropertiesPgRepo::new(pool.clone());
        for (def_id, prop_value) in [
            (
                unrecorded_deal_stage,
                PropertyValue::SelectOption(vec![unrecorded_opt]),
            ),
            (other_region, PropertyValue::Str("Central".into())),
        ] {
            repo.upsert_entity_property_in(
                &mut tx,
                &EntityReference {
                    entity_type: EntityType::Contact,
                    entity_id: other_contact.to_string(),
                    specific_message_id: None,
                },
                def_id,
                Some(prop_value),
            )
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();
    }

    let service = properties_service(&pool);
    let access = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let viewer = MacroUserIdStr::parse_from_str(OWNER).unwrap();

    let mut receipts = Vec::new();
    for target in [
        copied_company,
        mismatched_company,
        archived_company,
        uncopied_company,
    ] {
        let receipt = access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                &viewer,
                None,
                &target.to_string(),
                AccessEntityType::CrmCompany,
            )
            .await
            .unwrap();
        assert_eq!(
            service
                .get_entity_properties(&receipt)
                .await
                .unwrap()
                .into_iter()
                .map(|p| p.property_definition_id)
                .collect::<Vec<_>>(),
            vec![region],
            "get_entity_properties hides retired deal fields on company {target}"
        );
        assert_eq!(
            service
                .get_entity_properties_with_definitions(&receipt)
                .await
                .unwrap()
                .into_iter()
                .map(|p| p.definition.id)
                .collect::<Vec<_>>(),
            vec![region],
            "get_entity_properties_with_definitions hides retired deal fields on company {target}"
        );
        for hidden_id in [
            deal_stage,
            unrecorded_deal_stage,
            SystemPropertyKey::STAGE_UUID,
            SystemPropertyKey::COMPANY_OWNER_UUID,
            SystemPropertyKey::REVENUE_UUID,
        ] {
            assert!(
                service
                    .get_property_value(&receipt, hidden_id)
                    .await
                    .unwrap()
                    .is_none(),
                "get_property_value hides {hidden_id} on company {target}"
            );
        }
        let by_ids = service
            .get_property_values(
                &receipt,
                &[
                    deal_stage,
                    unrecorded_deal_stage,
                    SystemPropertyKey::STAGE_UUID,
                    SystemPropertyKey::COMPANY_OWNER_UUID,
                    SystemPropertyKey::REVENUE_UUID,
                    region,
                ],
            )
            .await
            .unwrap();
        assert_eq!(by_ids.keys().copied().collect::<Vec<_>>(), vec![region]);
        receipts.push(receipt);
    }

    // Company definition listings omit both recorded and unrecorded team Deal Stage,
    // while contact and task definition listings keep them.
    let team_receipt = access
        .generate_entity_access_receipt::<MemberTeamRole>(
            &viewer,
            None,
            &team.to_string(),
            AccessEntityType::Team,
        )
        .await
        .unwrap();
    let other_viewer = MacroUserIdStr::parse_from_str(OUTSIDER).unwrap();
    let other_team_receipt = access
        .generate_entity_access_receipt::<MemberTeamRole>(
            &other_viewer,
            None,
            &other_team.to_string(),
            AccessEntityType::Team,
        )
        .await
        .unwrap();
    let other_company_receipt = access
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &other_viewer,
            None,
            &other_company.to_string(),
            AccessEntityType::CrmCompany,
        )
        .await
        .unwrap();
    assert_eq!(
        service
            .get_entity_properties(&other_company_receipt)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.property_definition_id)
            .collect::<Vec<_>>(),
        vec![other_region],
        "unrecorded team Deal Stage is omitted on company property reads"
    );
    assert_eq!(
        service
            .get_entity_properties_with_definitions(&other_company_receipt)
            .await
            .unwrap()
            .into_iter()
            .map(|p| p.definition.id)
            .collect::<Vec<_>>(),
        vec![other_region]
    );
    assert!(
        service
            .get_property_value(&other_company_receipt, unrecorded_deal_stage)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        service
            .get_property_values(
                &other_company_receipt,
                &[unrecorded_deal_stage, other_region],
            )
            .await
            .unwrap()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![other_region]
    );
    let other_contact_receipt = access
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &other_viewer,
            None,
            &other_contact.to_string(),
            AccessEntityType::CrmContact,
        )
        .await
        .unwrap();
    let mut other_contact_ids: Vec<Uuid> = service
        .get_entity_properties(&other_contact_receipt)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.property_definition_id)
        .collect();
    other_contact_ids.sort();
    let mut expected_other_contact = vec![unrecorded_deal_stage, other_region];
    expected_other_contact.sort();
    assert_eq!(
        other_contact_ids, expected_other_contact,
        "unrecorded team Deal Stage stays visible on contacts"
    );
    let company_defs = service
        .list_property_definitions(Some(&team_receipt), None, true, Some(EntityType::Company))
        .await
        .unwrap();
    let company_def_ids: Vec<Uuid> = company_defs.iter().map(|d| d.id).collect();
    assert!(company_def_ids.contains(&region));
    for hidden_id in [
        deal_stage,
        SystemPropertyKey::STAGE_UUID,
        SystemPropertyKey::COMPANY_OWNER_UUID,
        SystemPropertyKey::REVENUE_UUID,
    ] {
        assert!(
            !company_def_ids.contains(&hidden_id),
            "company definition listing must omit {hidden_id}"
        );
    }
    let other_company_defs = service
        .list_property_definitions(
            Some(&other_team_receipt),
            None,
            true,
            Some(EntityType::Company),
        )
        .await
        .unwrap();
    assert!(
        !other_company_defs
            .iter()
            .any(|d| d.id == unrecorded_deal_stage),
        "company definition listing must omit an unrecorded team Deal Stage"
    );
    for non_company_kind in [EntityType::Contact, EntityType::Task] {
        let non_company_defs = service
            .list_property_definitions(Some(&team_receipt), None, false, Some(non_company_kind))
            .await
            .unwrap();
        assert!(non_company_defs.iter().any(|d| d.id == deal_stage));
        let other_non_company_defs = service
            .list_property_definitions(
                Some(&other_team_receipt),
                None,
                false,
                Some(non_company_kind),
            )
            .await
            .unwrap();
        assert!(
            other_non_company_defs
                .iter()
                .any(|d| d.id == unrecorded_deal_stage)
        );
    }

    let contact_receipt = access
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &viewer,
            None,
            &contact_id.to_string(),
            AccessEntityType::CrmContact,
        )
        .await
        .unwrap();
    let mut contact_ids: Vec<Uuid> = service
        .get_entity_properties(&contact_receipt)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.property_definition_id)
        .collect();
    contact_ids.sort();
    let mut expected_contact = vec![deal_stage, region];
    expected_contact.sort();
    assert_eq!(
        contact_ids, expected_contact,
        "team Deal Stage stays visible on contacts"
    );

    receipts.push(contact_receipt);
    let bulk = service
        .get_bulk_entity_properties(&receipts, Vec::new())
        .await
        .unwrap();
    for target in [
        copied_company,
        mismatched_company,
        archived_company,
        uncopied_company,
    ] {
        let ids: Vec<Uuid> = bulk
            .get(&properties_core::model::PropertyTargetKey {
                entity_id: target.to_string(),
                entity_type: AccessEntityType::CrmCompany,
            })
            .unwrap()
            .iter()
            .map(|p| p.definition.id)
            .collect();
        assert_eq!(
            ids,
            vec![region],
            "bulk read hides retired fields on {target}"
        );
    }
    let mut bulk_contact: Vec<Uuid> = bulk
        .get(&properties_core::model::PropertyTargetKey {
            entity_id: contact_id.to_string(),
            entity_type: AccessEntityType::CrmContact,
        })
        .unwrap()
        .iter()
        .map(|p| p.definition.id)
        .collect();
    bulk_contact.sort();
    assert_eq!(bulk_contact, expected_contact);

    // Stored values on the archived company remain intact, so restoring it still
    // copies its deal into the team's Company deals pipeline.
    assert!(copy(&pool, archived_company).await.is_none());
    CompaniesRepositoryImpl::new(pool.clone())
        .set_company_hidden_for_viewer(&team, &archived_company, false, None)
        .await
        .unwrap();
    let restored = copy(&pool, archived_company)
        .await
        .expect("restore still copies stored legacy deal values");
    assert_eq!(
        cells(&pool, restored.row).await["Stage"],
        json!("Negotiation")
    );
    assert_eq!(
        cells(&pool, restored.row).await["Revenue"],
        json!({"type": "Number", "value": 900.0})
    );
}

#[sqlx::test(migrations = false)]
async fn malformed_values_roll_back_the_copy_and_can_retry(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let companies = [
        company(&pool, team, false).await,
        company(&pool, team, false).await,
        company(&pool, team, false).await,
    ];
    for company in companies {
        stage(&pool, company, StageOption::Lead).await;
    }
    // Legacy property writes permit bad types; the migration must detect them.
    value(
        &pool,
        companies[2],
        SystemPropertyKey::Revenue.uuid(),
        PropertyValue::Str("not a number".into()),
    )
    .await;
    assert!(migrate(&pool).await.is_err());
    revenue(&pool, companies[2], 42.0).await;
    value(
        &pool,
        companies[1],
        SystemPropertyKey::Stage.uuid(),
        PropertyValue::SelectOption(vec![StageOption::Lead.uuid(), StageOption::Demo.uuid()]),
    )
    .await;
    assert!(migrate(&pool).await.is_err());
    assert_eq!(count!(&pool, "SELECT count(*) FROM databases"), 0);
    assert_eq!(
        count!(&pool, "SELECT count(*) FROM crm_company_deal_copies"),
        0
    );
    stage(&pool, companies[1], StageOption::Demo).await;
    corrupt(
        &pool,
        companies[0],
        SystemPropertyKey::Stage.uuid(),
        json!({"type": "SelectOption", "value": ["not-an-option-id"]}),
    )
    .await;
    assert!(migrate(&pool).await.is_err());
    stage(&pool, companies[0], StageOption::Lead).await;
    owner(&pool, companies[0], MEMBER).await;
    corrupt(
        &pool,
        companies[0],
        SystemPropertyKey::CompanyOwner.uuid(),
        json!({"type": "EntityReference", "value": [{"entity_type": "USER", "entity_id": 42}]}),
    )
    .await;
    assert!(migrate(&pool).await.is_err());
    owner(&pool, companies[0], MEMBER).await;

    migrate(&pool).await.unwrap();

    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM crm_company_deal_copies WHERE copied"
        ),
        3
    );
}

#[sqlx::test(migrations = false)]
async fn reruns_copy_only_new_values_into_the_same_pipeline(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let first = company(&pool, team, false).await;
    stage(&pool, first, StageOption::Demo).await;
    let removed = company(&pool, team, false).await;
    stage(&pool, removed, StageOption::Lead).await;
    migrate(&pool).await.unwrap();
    let [(pipeline, _, table)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    let first_copy = copy(&pool, first).await.unwrap();
    // The team moves the entry, renames a stage and deletes the other entry.
    let stage_field = sqlx::query!(
        r#"SELECT c.id, c.property_definition_id FROM database_columns c
           JOIN property_definitions d ON d.id = c.property_definition_id
           WHERE c.table_id = $1 AND d.display_name = 'Stage'"#,
        table
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"UPDATE entity_properties SET values = jsonb_build_object('type', 'SelectOption', 'value',
               jsonb_build_array((SELECT id FROM property_options WHERE property_definition_id = $2 AND string_value = 'Lead')))
           WHERE entity_type = 'DATABASE_ROW' AND entity_id = $1 AND property_definition_id = $2"#,
        first_copy.row.to_string(),
        stage_field.property_definition_id
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE property_options SET string_value = 'Pilot' WHERE property_definition_id = $1 AND string_value = 'Trial'",
        stage_field.property_definition_id
    )
    .execute(&pool)
    .await
    .unwrap();
    let removed_row = copy(&pool, removed).await.unwrap().row;
    sqlx::query!("DELETE FROM database_rows WHERE id = $1", removed_row)
        .execute(&pool)
        .await
        .unwrap();
    let later = company(&pool, team, false).await;
    stage(&pool, later, StageOption::Trial).await;
    revenue(&pool, later, 7.0).await;
    let version = sqlx::query_scalar!("SELECT version FROM database_tables WHERE id = $1", table)
        .fetch_one(&pool)
        .await
        .unwrap();

    rerun(&pool).await;

    assert_eq!(deal_pipelines(&pool, team).await.len(), 1);
    assert_eq!(cells(&pool, first_copy.row).await["Stage"], json!("Lead"));
    assert!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM database_rows WHERE id = $1",
            removed_row
        )
        .fetch_one(&pool)
        .await
        .unwrap()
            == Some(0)
    );
    let later_copy = copy(&pool, later).await.unwrap();
    assert_eq!(later_copy.pipeline, pipeline);
    let later_cells = cells(&pool, later_copy.row).await;
    assert_eq!(later_cells["Stage"], json!("Trial"));
    assert_eq!(later_cells["Revenue currency"], json!("USD"));
    let mut stages = DEFAULT_STAGES.to_vec();
    stages[3] = "Pilot";
    stages.push("Trial");
    assert_eq!(options(&pool, table, "Stage").await, colored(&stages));
    let positions = sqlx::query!(
        r#"SELECT (SELECT position FROM database_rows WHERE id = $1) AS "first!",
                  (SELECT position FROM database_rows WHERE id = $2) AS "later!""#,
        first_copy.row,
        later_copy.row
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let later_position = positions.later.parse::<Position>().unwrap();
    assert!(positions.first.parse::<Position>().unwrap() < later_position);

    let change = sqlx::query!(
        "SELECT id, version, ops FROM database_changes WHERE table_id = $1",
        table
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(change.version, version + 1);
    assert_eq!(
        sqlx::query_scalar!("SELECT version FROM database_tables WHERE id = $1", table)
            .fetch_one(&pool)
            .await
            .unwrap(),
        version + 1
    );
    let journaled = sqlx::query!(
        "SELECT row_id, kind, cardinality(columns) AS columns FROM database_change_rows WHERE change_id = $1",
        change.id
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(journaled.len(), 1);
    assert_eq!(journaled[0].row_id, later_copy.row);
    assert_eq!(journaled[0].kind, "insert");
    assert_eq!(journaled[0].columns, Some(5));
    assert_eq!(
        sqlx::query!(
            "SELECT column_id, kind FROM database_change_columns WHERE change_id = $1",
            change.id
        )
        .fetch_all(&pool)
        .await
        .unwrap()
        .into_iter()
        .map(|column| (column.column_id, column.kind))
        .collect::<Vec<_>>(),
        [(stage_field.id, "add_options".to_owned())]
    );

    rerun(&pool).await;

    assert_eq!(
        sqlx::query_scalar!("SELECT version FROM database_tables WHERE id = $1", table)
            .fetch_one(&pool)
            .await
            .unwrap(),
        version + 1
    );
    assert_eq!(
        count!(&pool, "SELECT count(*) FROM crm_company_deal_copies"),
        3
    );
}

#[sqlx::test(migrations = false)]
async fn a_rerun_after_the_copy_pipeline_is_trashed_makes_a_new_one(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let first = company(&pool, team, false).await;
    stage(&pool, first, StageOption::Lead).await;
    migrate(&pool).await.unwrap();
    let [(trashed, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    sqlx::query!(
        "UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1",
        trashed
    )
    .execute(&pool)
    .await
    .unwrap();
    let later = company(&pool, team, false).await;
    stage(&pool, later, StageOption::Demo).await;

    rerun(&pool).await;

    let [(_, _, _), (fresh, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("a second Company deals pipeline");
    };
    assert_eq!(copy(&pool, first).await.unwrap().pipeline, trashed);
    assert_eq!(copy(&pool, later).await.unwrap().pipeline, fresh);
}

#[sqlx::test(migrations = false)]
async fn a_rerun_after_the_copy_pipeline_is_made_private_makes_a_new_one(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let first = company(&pool, team, false).await;
    stage(&pool, first, StageOption::Lead).await;
    migrate(&pool).await.unwrap();
    let [(private, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    unshare(&pool, private).await;
    let later = company(&pool, team, false).await;
    stage(&pool, later, StageOption::Demo).await;

    rerun(&pool).await;

    let [(_, _, _), (fresh, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("a second Company deals pipeline");
    };
    assert_eq!(copy(&pool, later).await.unwrap().pipeline, fresh);
}

#[sqlx::test(migrations = false)]
async fn a_rerun_puts_no_dollars_in_a_revenue_without_currency(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let first = company(&pool, team, false).await;
    stage(&pool, first, StageOption::Lead).await;
    migrate(&pool).await.unwrap();
    let [(earlier, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    sqlx::query!(
        r#"UPDATE crm_pipeline_entities SET commercial_fields = jsonb_set(commercial_fields, '{money}', '[]')
           WHERE id = $1"#,
        earlier
    )
    .execute(&pool)
    .await
    .unwrap();
    let later = company(&pool, team, false).await;
    revenue(&pool, later, 40.0).await;

    rerun(&pool).await;

    let later = copy(&pool, later).await.unwrap();
    assert_ne!(later.pipeline, earlier);
    assert_eq!(
        cells(&pool, later.row).await["Revenue currency"],
        json!("USD")
    );
}

#[sqlx::test(migrations = false)]
async fn a_company_being_deleted_is_left_for_the_next_run(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let deleting = company(&pool, team, false).await;
    stage(&pool, deleting, StageOption::Lead).await;
    let other = company(&pool, team, false).await;
    stage(&pool, other, StageOption::Demo).await;
    let mut deleter = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE",
        deleting
    )
    .fetch_one(&mut *deleter)
    .await
    .unwrap();

    migrate(&pool).await.unwrap();

    assert!(copy(&pool, deleting).await.is_none());
    assert!(copy(&pool, other).await.unwrap().copied);
    deleter.rollback().await.unwrap();
    rerun(&pool).await;
    assert!(copy(&pool, deleting).await.unwrap().copied);
}

#[sqlx::test(migrations = false)]
async fn a_rerun_skips_a_team_whose_pipeline_stays_locked(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let first = company(&pool, team, false).await;
    stage(&pool, first, StageOption::Lead).await;
    migrate(&pool).await.unwrap();
    let [(pipeline, _, _)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    let later = company(&pool, team, false).await;
    stage(&pool, later, StageOption::Demo).await;
    let mut writer = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR UPDATE",
        pipeline
    )
    .fetch_one(&mut *writer)
    .await
    .unwrap();

    rerun(&pool).await;

    assert!(copy(&pool, later).await.is_none());
    writer.rollback().await.unwrap();
    rerun(&pool).await;
    assert_eq!(copy(&pool, later).await.unwrap().pipeline, pipeline);
}

#[sqlx::test(migrations = false)]
async fn a_team_of_ten_thousand_companies_is_copied_in_one_pass(pool: PgPool) {
    const COMPANIES: usize = 10_000;
    let team = fixture(&pool, DEAL_COPY).await;
    let ids = (0..COMPANIES)
        .map(|_| macro_uuid::generate_uuid_v7())
        .collect::<Vec<_>>();
    let value_ids = (0..2 * COMPANIES)
        .map(|_| macro_uuid::generate_uuid_v7())
        .collect::<Vec<_>>();
    sqlx::query!("INSERT INTO crm_companies (id, team_id, first_interaction, last_interaction) SELECT id, $1, now(), now() FROM UNNEST($2::uuid[]) AS input(id)", team, &ids).execute(&pool).await.unwrap();
    sqlx::query!(
        r#"INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
           SELECT value_id, company::text, 'COMPANY', definition, value
           FROM UNNEST($1::uuid[]) WITH ORDINALITY AS companies(company, n)
           CROSS JOIN LATERAL (VALUES
               (($2::uuid[])[2 * n - 1], $3::uuid, jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array($5::uuid))),
               (($2::uuid[])[2 * n], $4::uuid, jsonb_build_object('type', 'EntityReference', 'value',
                   jsonb_build_array(jsonb_build_object('entity_type', 'USER', 'entity_id', $6::text, 'specific_message_id', NULL))))
           ) AS cell(value_id, definition, value)"#,
        &ids,
        &value_ids,
        SystemPropertyKey::Stage.uuid(),
        SystemPropertyKey::CompanyOwner.uuid(),
        StageOption::Lead.uuid(),
        MEMBER,
    )
    .execute(&pool)
    .await
    .unwrap();

    migrate(&pool).await.unwrap();

    let [(_, _, table)] = deal_pipelines(&pool, team).await[..] else {
        panic!("one Company deals pipeline");
    };
    let positions = sqlx::query_scalar!(
        "SELECT position FROM database_rows WHERE table_id = $1",
        table
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(positions.len(), COMPANIES);
    let distinct = positions
        .iter()
        .map(|position| position.parse::<Position>().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), COMPANIES);
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'DATABASE_ROW'"
        ),
        5 * COMPANIES as i64
    );
}

async fn deal_owners(pool: &PgPool, company: Uuid) -> Vec<String> {
    use messages_core::ports::CrmParentReader;
    let mut owners = crm_outbound::lookup::PgCrmParentReader::new(pool.clone())
        .company_deal_owners(company)
        .await
        .unwrap();
    owners.sort();
    owners
}

#[sqlx::test(migrations = false)]
async fn discussions_reach_the_owners_of_the_copied_deals(pool: PgPool) {
    let team = fixture(&pool, LEGACY_SALES_COPY).await;
    let in_sales = company(&pool, team, false).await;
    owner(&pool, in_sales, MEMBER).await;
    migrate_below(&pool, DEAL_COPY).await;
    let copied = company(&pool, team, false).await;
    owner(&pool, copied, OWNER).await;
    let without = company(&pool, team, false).await;
    stage(&pool, without, StageOption::Lead).await;

    migrate(&pool).await.unwrap();

    assert_eq!(deal_owners(&pool, in_sales).await, [MEMBER]);
    assert_eq!(deal_owners(&pool, copied).await, [OWNER]);
    assert!(deal_owners(&pool, without).await.is_empty());

    let (sales, _) = sales(&pool, team).await;
    sqlx::query!(
        "UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1",
        sales
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(deal_owners(&pool, in_sales).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn restoring_an_archived_company_copies_its_deal_once(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;
    use crm_outbound::companies_repo::CompaniesRepositoryImpl;

    let team = fixture(&pool, DEAL_COPY).await;
    let archived = company(&pool, team, true).await;
    stage(&pool, archived, StageOption::Demo).await;
    owner(&pool, archived, MEMBER).await;
    revenue(&pool, archived, 1250.75).await;
    migrate_past_cleanup(&pool).await.unwrap();
    assert!(copy(&pool, archived).await.is_none());

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_company_hidden_for_viewer(&team, &archived, false, None)
        .await
        .unwrap();
    let copied = copy(&pool, archived)
        .await
        .expect("restore preserves the deal in a pipeline");
    let copied_cells = cells(&pool, copied.row).await;
    assert_eq!(copied_cells["Stage"], json!("Demo"));
    assert_eq!(
        copied_cells["Revenue"],
        json!({"type": "Number", "value": 1250.75})
    );
    assert_eq!(
        copied_cells["Owner"],
        serde_json::to_value(user(MEMBER)).unwrap()
    );
    repo.set_company_hidden_for_viewer(&team, &archived, false, None)
        .await
        .unwrap();
    assert_eq!(copy(&pool, archived).await.unwrap().row, copied.row);
}

#[sqlx::test(migrations = false)]
async fn a_second_pass_copies_changed_values_without_overwriting_the_first_entry(pool: PgPool) {
    const SECOND_PASS: i64 = 20261205012340;
    let team = fixture(&pool, DEAL_COPY).await;
    let visible = company(&pool, team, false).await;
    owner(&pool, visible, OWNER).await;
    migrate_below(&pool, SECOND_PASS).await;
    let original = copy(&pool, visible).await.unwrap();
    owner(&pool, visible, MEMBER).await;
    let archived = company(&pool, team, true).await;
    owner(&pool, archived, OWNER).await;

    migrate_past_cleanup(&pool).await.unwrap();
    sqlx::query!(
        "UPDATE team_user SET team_role = 'owner' WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();
    let latest = copy(&pool, visible).await.unwrap();
    assert_ne!(original.row, latest.row);
    assert_eq!(
        cells(&pool, original.row).await["Owner"],
        serde_json::to_value(user(OWNER)).unwrap()
    );
    assert_eq!(
        cells(&pool, latest.row).await["Owner"],
        serde_json::to_value(user(MEMBER)).unwrap()
    );
    assert!(copy(&pool, archived).await.is_none());
    for target in [visible, archived] {
        assert!(
            read_company_property_ids(&pool, OWNER, target)
                .await
                .is_empty(),
            "company {target} hides legacy Owner even when archived or uncopied"
        );
    }

    sqlx::query!("SELECT crm_copy_company_deal_fields($1, true)", &[visible])
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(copy(&pool, visible).await.unwrap().row, latest.row);
    // A late value written after the second pass stays stored without resurfacing on company reads.
    owner(&pool, visible, OUTSIDER).await;
    assert!(
        read_company_property_ids(&pool, OWNER, visible)
            .await
            .is_empty()
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1 AND property_definition_id = $2",
            visible.to_string(),
            SystemPropertyKey::COMPANY_OWNER_UUID
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(1)
    );
}

#[sqlx::test(migrations = false)]
async fn a_failed_deal_copy_rolls_back_restore(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;
    use crm_outbound::companies_repo::CompaniesRepositoryImpl;
    let team = fixture(&pool, DEAL_COPY).await;
    let archived = company(&pool, team, true).await;
    revenue(&pool, archived, 1.0).await;
    corrupt(
        &pool,
        archived,
        SystemPropertyKey::REVENUE_UUID,
        json!({"type":"Number","value":"invalid"}),
    )
    .await;
    migrate_past_cleanup(&pool).await.unwrap();
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let error = repo
        .set_company_hidden_for_viewer(&team, &archived, false, None)
        .await
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("Company deal copy found invalid revenue"),
        "restore must fail at Revenue validation: {error:?}"
    );
    assert!(
        sqlx::query_scalar!("SELECT hidden FROM crm_companies WHERE id = $1", archived)
            .fetch_one(&pool)
            .await
            .unwrap()
    );
    assert!(copy(&pool, archived).await.is_none());
    assert!(deal_pipelines(&pool, team).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn renamed_mapped_stage_copies_new_label_without_showing_on_company(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let definition = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, 'Deal Stage', 'SELECT_STRING', false, false)", definition, team).execute(&pool).await.unwrap();
    let mapped = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, 'Lead', 0)", mapped, definition).execute(&pool).await.unwrap();
    sqlx::query!(
        "UPDATE team_crm_settings SET legacy_stage_ids = $2 WHERE team_id = $1",
        team,
        json!({StageOption::Lead.uuid().to_string(): mapped})
    )
    .execute(&pool)
    .await
    .unwrap();
    let visible = company(&pool, team, false).await;
    stage(&pool, visible, StageOption::Lead).await;
    migrate_past_cleanup(&pool).await.unwrap();
    assert!(
        read_company_property_ids(&pool, OWNER, visible)
            .await
            .is_empty()
    );
    let original = copy(&pool, visible).await.unwrap();

    sqlx::query!(
        "UPDATE property_options SET string_value = 'Qualified' WHERE id = $1",
        mapped
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        read_company_property_ids(&pool, OWNER, visible)
            .await
            .is_empty()
    );
    sqlx::query!("SELECT crm_copy_company_deal_fields($1, true)", &[visible])
        .execute(&pool)
        .await
        .unwrap();
    let latest = copy(&pool, visible).await.unwrap();
    assert_ne!(original.row, latest.row);
    assert_eq!(cells(&pool, original.row).await["Stage"], json!("Lead"));
    assert_eq!(cells(&pool, latest.row).await["Stage"], json!("Qualified"));
    assert!(
        read_company_property_ids(&pool, OWNER, visible)
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn concurrent_entry_changes_do_not_count_as_company_coverage(pool: PgPool) {
    for change in ["reference", "trash", "unshare"] {
        let team = fixture(&pool, DEAL_COPY).await;
        let original = company(&pool, team, false).await;
        owner(&pool, original, OWNER).await;
        migrate(&pool).await.unwrap();
        let existing = copy(&pool, original).await.unwrap();
        let replacement = company(&pool, team, false).await;
        sqlx::query!(
            "DELETE FROM crm_company_deal_copies WHERE company_id = $1",
            original
        )
        .execute(&pool)
        .await
        .unwrap();

        // Pause after discovery has materialized the existing entry, before its locks.
        // Session advisory locks form a handshake with the controller connection;
        // unlike NOTIFY, releasing one is visible before the copy transaction commits.
        sqlx::raw_sql(
            r#"
        CREATE FUNCTION pause_deal_discovery() RETURNS event_trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF TG_TAG = 'CREATE TABLE AS' AND EXISTS (
                SELECT 1 FROM pg_event_trigger_ddl_commands()
                WHERE classid = 'pg_class'::regclass
                  AND objid = to_regclass('pg_temp.deal_entries')
            ) THEN
                PERFORM pg_advisory_unlock(1413824845, 809201);
                PERFORM pg_advisory_xact_lock(1413824845, 809202);
            END IF;
        END $$;
        CREATE EVENT TRIGGER pause_deal_discovery ON ddl_command_end
            EXECUTE FUNCTION pause_deal_discovery();
    "#,
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut copier = pool.acquire().await.unwrap();
        let mut controller = pool.acquire().await.unwrap();
        sqlx::query!("SELECT pg_advisory_lock(1413824845, 809201)")
            .execute(&mut *copier)
            .await
            .unwrap();
        sqlx::query!("SELECT pg_advisory_lock(1413824845, 809202)")
            .execute(&mut *controller)
            .await
            .unwrap();
        let copying = tokio::spawn(async move {
            sqlx::query!("SELECT crm_copy_company_deal_fields($1, true)", &[original])
                .execute(&mut *copier)
                .await
                .unwrap();
        });
        tokio::time::timeout(
            std::time::Duration::from_secs(15),
            sqlx::query!("SELECT pg_advisory_lock(1413824845, 809201)").execute(&mut *controller),
        )
        .await
        .unwrap()
        .unwrap();
        match change {
            "reference" => {
                sqlx::query!(
                    r#"UPDATE entity_properties cell SET values = jsonb_build_object(
                'type', 'EntityReference', 'value', jsonb_build_array(jsonb_build_object(
                    'entity_type', 'COMPANY', 'entity_id', $2::text, 'specific_message_id', NULL)))
           FROM crm_pipeline_entities p JOIN database_columns c ON c.id = p.primary_column_id
           WHERE p.id = $3 AND cell.entity_type = 'DATABASE_ROW'
             AND cell.entity_id = $1 AND cell.property_definition_id = c.property_definition_id"#,
                    existing.row.to_string(),
                    replacement.to_string(),
                    existing.pipeline
                )
                .execute(&mut *controller)
                .await
                .unwrap();
            }
            "trash" => {
                sqlx::query!(
                    "UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1",
                    existing.pipeline
                )
                .execute(&mut *controller)
                .await
                .unwrap();
            }
            "unshare" => {
                sqlx::query!("DELETE FROM entity_access WHERE entity_id = $1 AND entity_type = 'crm_pipeline' AND source_type = 'team' AND source_id = $2", existing.pipeline, team.to_string())
            .execute(&mut *controller).await.unwrap();
            }
            _ => unreachable!(),
        }
        sqlx::query!(
        "SELECT pg_advisory_unlock(1413824845, 809202) AS gate, pg_advisory_unlock(1413824845, 809201) AS ready"
    )
    .fetch_one(&mut *controller)
    .await
    .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(15), copying)
            .await
            .unwrap()
            .unwrap();
        sqlx::raw_sql(
            "DROP EVENT TRIGGER pause_deal_discovery; DROP FUNCTION pause_deal_discovery();",
        )
        .execute(&pool)
        .await
        .unwrap();

        let preserved = copy(&pool, original).await.unwrap();
        assert_ne!(preserved.row, existing.row);
        assert_eq!(
            cells(&pool, preserved.row).await["Owner"],
            serde_json::to_value(user(OWNER)).unwrap()
        );
        assert_eq!(
            cells(&pool, preserved.row).await["Company"]["value"][0]["entity_id"],
            original.to_string()
        );
        assert_eq!(
            cells(&pool, existing.row).await["Company"]["value"][0]["entity_id"],
            if change == "reference" {
                replacement
            } else {
                original
            }
            .to_string()
        );
        if change != "reference" {
            assert_ne!(preserved.pipeline, existing.pipeline);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn cleanup_deletes_only_copied_values_and_preserves_archived_restore(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;
    use crm_outbound::companies_repo::CompaniesRepositoryImpl;

    let team = fixture(&pool, DEAL_COPY).await;
    let unchanged = company(&pool, team, false).await;
    stage(&pool, unchanged, StageOption::Demo).await;
    owner(&pool, unchanged, MEMBER).await;
    revenue(&pool, unchanged, 1250.75).await;
    let changed = company(&pool, team, false).await;
    owner(&pool, changed, OWNER).await;
    let archived = company(&pool, team, true).await;
    stage(&pool, archived, StageOption::Lead).await;
    owner(&pool, archived, MEMBER).await;
    migrate(&pool).await.unwrap();
    let old_entry = copy(&pool, changed).await.unwrap();
    owner(&pool, changed, MEMBER).await;

    // A customized team with only an unmappable system Stage has no copy.
    let custom_team = another_team(&pool, OUTSIDER).await;
    let definition = macro_uuid::generate_uuid_v7();
    let option = macro_uuid::generate_uuid_v7();
    sqlx::query!("INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select, is_system) VALUES ($1, $2, 'Deal Stage', 'SELECT_STRING', false, false)", definition, custom_team).execute(&pool).await.unwrap();
    sqlx::query!("INSERT INTO property_options (id, property_definition_id, string_value, display_order) VALUES ($1, $2, 'Custom', 0)", option, definition).execute(&pool).await.unwrap();
    let unresolved = company(&pool, custom_team, false).await;
    stage(&pool, unresolved, StageOption::Lead).await;
    // A ledger containing an unresolved Stage must not justify deleting it.
    let partial = company(&pool, custom_team, false).await;
    stage(&pool, partial, StageOption::Lead).await;
    owner(&pool, partial, OWNER).await;
    let direct = company(&pool, custom_team, false).await;
    value(
        &pool,
        direct,
        definition,
        PropertyValue::SelectOption(vec![option]),
    )
    .await;
    sqlx::query!(
        "UPDATE team_crm_settings SET legacy_stage_ids = $2 WHERE team_id = $1",
        custom_team,
        json!({StageOption::Demo.uuid().to_string(): option})
    )
    .execute(&pool)
    .await
    .unwrap();
    let mapped = company(&pool, custom_team, false).await;
    stage(&pool, mapped, StageOption::Demo).await;
    // Entity properties allow non-company items to share the same definition.
    let contact = macro_uuid::generate_uuid_v7().to_string();
    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'CONTACT', $3, $4)", macro_uuid::generate_uuid_v7(), contact, definition, json!({"type":"SelectOption","value":[option]})).execute(&pool).await.unwrap();

    sqlx::query!("INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'DOCUMENT', $3, $4)", macro_uuid::generate_uuid_v7(), direct.to_string(), definition, json!({"type":"SelectOption","value":[option]})).execute(&pool).await.unwrap();

    MACRO_DB_MIGRATIONS.run(&pool).await.unwrap();
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        5
    );
    assert!(copy(&pool, archived).await.is_none());
    assert!(copy(&pool, unresolved).await.is_none());
    let latest = copy(&pool, changed).await.unwrap();
    assert_ne!(old_entry.row, latest.row);
    assert_eq!(
        cells(&pool, old_entry.row).await["Owner"],
        serde_json::to_value(user(OWNER)).unwrap()
    );
    assert_eq!(
        cells(&pool, latest.row).await["Owner"],
        serde_json::to_value(user(MEMBER)).unwrap()
    );
    assert_eq!(
        cells(&pool, copy(&pool, unchanged).await.unwrap().row).await["Stage"],
        json!("Demo")
    );
    assert_eq!(
        cells(&pool, copy(&pool, direct).await.unwrap().row).await["Stage"],
        json!("Custom")
    );
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM entity_properties WHERE entity_type = 'CONTACT' AND property_definition_id = $1", definition).fetch_one(&pool).await.unwrap(), Some(1));
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM property_definitions WHERE id = $1",
            definition
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(1)
    );

    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM entity_properties WHERE entity_type = 'DOCUMENT' AND property_definition_id = $1", definition).fetch_one(&pool).await.unwrap(), Some(1));

    CompaniesRepositoryImpl::new(pool.clone())
        .set_company_hidden_for_viewer(&team, &archived, false, None)
        .await
        .unwrap();
    assert_eq!(
        cells(&pool, copy(&pool, archived).await.unwrap().row).await["Stage"],
        json!("Lead")
    );
    sqlx::raw_sql("CALL crm_cleanup_company_deal_values()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        3
    );
    // Repeating the cleanup changes nothing, including the non-company value.
    sqlx::raw_sql("CALL crm_cleanup_company_deal_values()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        3
    );
}

#[sqlx::test(migrations = false)]
async fn cleanup_preserves_complete_snapshots_for_restore(pool: PgPool) {
    use crm_core::companies_repo::CompaniesRepository;
    use crm_outbound::companies_repo::CompaniesRepositoryImpl;

    let team = fixture(&pool, DEAL_COPY).await;
    let locked = company(&pool, team, false).await;
    stage(&pool, locked, StageOption::Lead).await;
    owner(&pool, locked, OWNER).await;
    revenue(&pool, locked, 123.0).await;
    let extra = company(&pool, team, false).await;
    owner(&pool, extra, OWNER).await;
    migrate_past_cleanup(&pool).await.unwrap();
    let removed = copy(&pool, locked).await.unwrap();
    sqlx::query!("DELETE FROM database_rows WHERE id = $1", removed.row)
        .execute(&pool)
        .await
        .unwrap();
    // An extra, unrecorded key must preserve the copied Owner as well.
    revenue(&pool, extra, 456.0).await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query!("SELECT id FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1 AND property_definition_id = '00000001-0000-0000-0000-000000000010' FOR UPDATE", locked.to_string())
        .fetch_one(&mut *held).await.unwrap();
    sqlx::raw_sql("CALL crm_cleanup_company_deal_values()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        5
    );
    held.rollback().await.unwrap();
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_company_hidden_for_viewer(&team, &locked, true, None)
        .await
        .unwrap();
    repo.set_company_hidden_for_viewer(&team, &locked, false, None)
        .await
        .unwrap();
    assert_eq!(copy(&pool, locked).await.unwrap().row, removed.row);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM database_rows WHERE id = $1",
            removed.row
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
    sqlx::raw_sql("CALL crm_cleanup_company_deal_values()")
        .execute(&pool)
        .await
        .unwrap();
    // The unchanged snapshot can now be removed in full. The extra-key
    // company's full source remains available to the next copy.
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        2
    );
}

#[sqlx::test(migrations = false)]
async fn cleanup_keeps_late_writes_renamed_stages_and_lock_skipped_copies(pool: PgPool) {
    let team = fixture(&pool, DEAL_COPY).await;
    let changed = company(&pool, team, false).await;
    owner(&pool, changed, OWNER).await;
    stage(&pool, changed, StageOption::Lead).await;
    let renamed = company(&pool, team, false).await;
    stage(&pool, renamed, StageOption::Demo).await;
    let locked = company(&pool, team, false).await;
    owner(&pool, locked, OWNER).await;
    let generated = company(&pool, team, false).await;
    let option_locked = Uuid::parse_str("50000000-0000-7000-8000-000000000001").unwrap();
    sqlx::query!(
        "UPDATE crm_companies SET id = $2 WHERE id = $1",
        generated,
        option_locked
    )
    .execute(&pool)
    .await
    .unwrap();
    // Pin source order: a later option conflict must preserve the Owner
    // already verified for this company.
    owner(&pool, option_locked, OWNER).await;
    stage(&pool, option_locked, StageOption::Customer).await;
    sqlx::query!("UPDATE entity_properties SET id = CASE WHEN property_definition_id = '00000001-0000-0000-0000-000000000011' THEN '40000000-0000-7000-8000-000000000001'::uuid ELSE '40000000-0000-7000-8000-000000000002'::uuid END WHERE entity_type = 'COMPANY' AND entity_id = $1", option_locked.to_string()).execute(&pool).await.unwrap();
    let generated = company(&pool, team, false).await;
    let uncontended = Uuid::parse_str("50000000-0000-7000-8000-000000000002").unwrap();
    sqlx::query!(
        "UPDATE crm_companies SET id = $2 WHERE id = $1",
        generated,
        uncontended
    )
    .execute(&pool)
    .await
    .unwrap();
    owner(&pool, uncontended, OWNER).await;
    migrate(&pool).await.unwrap();
    let no_settings_team = another_team(&pool, OUTSIDER).await;
    let no_settings = company(&pool, no_settings_team, false).await;
    stage(&pool, no_settings, StageOption::Lead).await;
    sqlx::query!(
        "SELECT crm_copy_company_deal_fields($1, true)",
        &[no_settings]
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "DELETE FROM team_crm_settings WHERE team_id = $1",
        no_settings_team
    )
    .execute(&pool)
    .await
    .unwrap();
    owner(&pool, changed, MEMBER).await;
    sqlx::query!(
        "UPDATE property_options SET string_value = 'Renamed' WHERE id = $1",
        StageOption::Demo.uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE",
        locked
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    sqlx::query!(
        "SELECT id FROM property_options WHERE id = $1 FOR UPDATE",
        StageOption::Customer.uuid()
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    sqlx::raw_sql("CALL crm_cleanup_company_deal_values()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        count!(
            &pool,
            "SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY'"
        ),
        7
    );
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1", uncontended.to_string()).fetch_one(&pool).await.unwrap(), Some(0));
    held.rollback().await.unwrap();

    // A busy append pipeline makes the retry defer this team's newer Owner.
    let pipeline = copy(&pool, changed).await.unwrap().pipeline;
    let mut held = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR UPDATE",
        pipeline
    )
    .fetch_one(&mut *held)
    .await
    .unwrap();
    // Stop after the cleanup migrations; later DDL on crm_pipeline_entities cannot run under held.
    migrate_below(&pool, 20261207220739).await;
    held.rollback().await.unwrap();
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT values FROM entity_properties WHERE entity_id = $1 AND entity_type = 'COMPANY' AND property_definition_id = '00000001-0000-0000-0000-000000000011'",
            changed.to_string()
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(serde_json::to_value(user(MEMBER)).unwrap())
    );
    assert_eq!(
        cells(&pool, copy(&pool, changed).await.unwrap().row).await["Owner"],
        serde_json::to_value(user(OWNER)).unwrap()
    );
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1", changed.to_string()).fetch_one(&pool).await.unwrap(), Some(2));
    sqlx::raw_sql("CALL crm_retry_company_deal_copies()")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql("CALL crm_cleanup_company_deal_values()")
        .execute(&pool)
        .await
        .unwrap();
    let latest = cells(&pool, copy(&pool, changed).await.unwrap().row).await;
    assert_eq!(latest["Stage"], json!("Lead"));
    assert_eq!(latest["Owner"], serde_json::to_value(user(MEMBER)).unwrap());
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM entity_properties WHERE entity_type = 'COMPANY' AND entity_id = $1", changed.to_string()).fetch_one(&pool).await.unwrap(), Some(0));
}

fn properties_service(
    pool: &PgPool,
) -> PropertiesServiceImpl<PropertiesPgRepo, NoPermissions, NoNotifications> {
    PropertiesServiceImpl::new(
        PropertiesPgRepo::new(pool.clone()),
        None::<NoPermissions>,
        None::<NoNotifications>,
    )
}

async fn read_company_property_ids(pool: &PgPool, viewer: &str, company_id: Uuid) -> Vec<Uuid> {
    let access = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let viewer = MacroUserIdStr::parse_from_str(viewer).unwrap();
    let receipt = access
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &viewer,
            None,
            &company_id.to_string(),
            AccessEntityType::CrmCompany,
        )
        .await
        .unwrap();
    properties_service(pool)
        .get_entity_properties(&receipt)
        .await
        .unwrap()
        .into_iter()
        .map(|property| property.property_definition_id)
        .collect()
}

struct NoPermissions;
impl properties_core::PermissionService for NoPermissions {
    type Err = anyhow::Error;
    async fn mint_view_receipt<'a>(
        &self,
        _: Option<&'a MacroUserIdStr<'a>>,
        _: &str,
        _: AccessEntityType,
    ) -> Result<properties_core::model::ViewReceipt, Self::Err> {
        unreachable!("reads already hold a view receipt")
    }
    async fn mint_edit_receipt<'a>(
        &self,
        _: &MacroUserIdStr<'a>,
        _: &str,
        _: AccessEntityType,
    ) -> Result<properties_core::model::EditReceipt, Self::Err> {
        unreachable!("reads do not edit properties")
    }
    async fn mint_document_view_receipts<'a>(
        &self,
        _: &MacroUserIdStr<'a>,
        _: &[Uuid],
    ) -> Result<Vec<properties_core::model::ViewReceipt>, Self::Err> {
        unreachable!("reads do not read task relationships")
    }
    async fn mint_document_edit_receipts<'a>(
        &self,
        _: &MacroUserIdStr<'a>,
        _: &[Uuid],
    ) -> Result<Vec<properties_core::model::EditReceipt>, Self::Err> {
        unreachable!("reads do not edit task relationships")
    }
    async fn check_crm_reference_visibility<'a>(
        &self,
        _: Option<&MacroUserIdStr<'a>>,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<(), Self::Err> {
        unreachable!("reads do not edit CRM reference properties")
    }
    async fn grant_permissions_to_task<'a>(
        &self,
        _: &[MacroUserIdStr<'a>],
        _: &str,
    ) -> Result<(), Self::Err> {
        unreachable!("reads do not grant task access")
    }
}

struct NoNotifications;
impl properties_core::NotificationService for NoNotifications {
    type Err = anyhow::Error;
    async fn send_task_assigned<'a>(
        &self,
        _: properties_core::model::TaskAssignedNotification<'a>,
    ) -> Result<(), Self::Err> {
        unreachable!("reads do not assign tasks")
    }
}
