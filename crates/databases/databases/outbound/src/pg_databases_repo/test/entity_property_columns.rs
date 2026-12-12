//! PostgreSQL integration tests for entity-property column hydration
//! (`PgEntityPropertyHydrator`) and viewer-access-gated view filtering/sorting
//! (`PgViewRows`).

use std::collections::HashMap;

use database_sql_engine::catalog::{
    Catalog, Column as QueryColumn, ColumnKind as QueryKind, SelectOption, Table as QueryTable,
    TableSource,
};
use databases_core::entity_property_hydration::EntityPropertyRowHydrator;
use databases_core::models::{ColumnConfig, EntityPropertySourceKind};
use databases_core::view_rows::{ViewEntityProperty, ViewRowsContext, ViewRowsRepository};
use databases_types::views::{
    Conjunction, FilterCondition, FilterGroup, FilterNode, FilterTest, SetOperator, SortDirection,
    SortKey, TextOperator, ViewQuery,
};
use databases_types::{ColumnId, EntityPropertyTarget, OptionId, PropertyId, RowId};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use properties_outbound::entity_properties_get_query;
use properties_types::service::property_value::PropertyValue;
use properties_types::{EntityReference, EntityType};
use sqlx::PgPool;
use uuid::Uuid;

use super::fixture;
use crate::pg_entity_property_hydrator::PgEntityPropertyHydrator;
use crate::pg_view_rows::PgViewRows;

const ALICE: &str = super::USER;
const BOB: &str = "macro|databases-b@example.com";

fn macro_user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).expect("valid macro user id")
}

async fn insert_bob(pool: &PgPool) {
    let macro_user_id = macro_uuid::generate_uuid_v7();
    sqlx::query(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)"#,
    )
    .bind(macro_user_id)
    .bind(BOB)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
        .bind(BOB)
        .bind(macro_user_id)
        .execute(pool)
        .await
        .unwrap();
}

async fn insert_property_value(
    pool: &PgPool,
    entity_id: &str,
    entity_type: &str,
    definition_id: Uuid,
    value: &PropertyValue,
) {
    let values = serde_json::to_value(value).unwrap();
    sqlx::query(
        "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) \
         VALUES ($1, $2, $3::property_entity_type, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(entity_id)
    .bind(entity_type)
    .bind(definition_id)
    .bind(values)
    .execute(pool)
    .await
    .unwrap();
}

async fn load_raw_row_props(
    pool: &PgPool,
    rows: &[RowId],
) -> HashMap<
    RowId,
    Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>,
> {
    let refs: Vec<EntityReference> = rows
        .iter()
        .map(|id| EntityReference {
            entity_id: id.to_string(),
            entity_type: EntityType::DatabaseRow,
            specific_message_id: None,
        })
        .collect();
    let fetched = entity_properties_get_query::get_bulk_entity_properties_values(pool, &refs, None)
        .await
        .unwrap();
    rows.iter()
        .map(|row| {
            (
                *row,
                fetched.get(&row.to_string()).cloned().unwrap_or_default(),
            )
        })
        .collect()
}

async fn run_view(
    pool: &PgPool,
    table: &QueryTable,
    view: &ViewQuery,
    context: &ViewRowsContext,
) -> Vec<RowId> {
    let version: i64 = sqlx::query_scalar("SELECT version FROM database_tables WHERE id = $1")
        .bind(table.id.into_uuid())
        .fetch_one(pool)
        .await
        .unwrap();
    let compiled = database_sql_engine::compile_table_query(
        table.id,
        view,
        &Catalog {
            tables: vec![table.clone()],
            scope: None,
        },
    )
    .unwrap();
    PgViewRows::new(pool.clone())
        .page(
            table,
            &compiled,
            databases_types::TableVersion(version),
            None,
            50,
            context,
        )
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_document_columns_project_same_role_with_task_subtype_and_access_redaction(
    pool: PgPool,
) {
    let (repo, table, _) = fixture(&pool).await;
    insert_bob(&pool).await;
    let team_id = Uuid::new_v4();
    sqlx::query("INSERT INTO team (id, name, owner_id, seat_count) VALUES ($1, 'Acme', $2, 5)")
        .bind(team_id)
        .bind(ALICE)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access) \
         VALUES ($1, $2, 'owner', TRUE), ($1, $3, 'member', FALSE)",
    )
    .bind(team_id)
    .bind(ALICE)
    .bind(BOB)
    .execute(&pool)
    .await
    .unwrap();

    // Team select property "Role" (PM, Eng, Secret, TaskLead) and Alice's private user property.
    let role_def_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select) \
         VALUES ($1, $2, 'Role', 'SELECT_STRING'::property_data_type, FALSE)",
    )
    .bind(role_def_id)
    .bind(team_id)
    .execute(&pool)
    .await
    .unwrap();

    let opt_pm = Uuid::new_v4();
    let opt_eng = Uuid::new_v4();
    let opt_secret = Uuid::new_v4();
    let opt_task_lead = Uuid::new_v4();
    for (order, (opt_id, label)) in [
        (opt_pm, "PM"),
        (opt_eng, "Eng"),
        (opt_secret, "Secret"),
        (opt_task_lead, "TaskLead"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(
            "INSERT INTO property_options (id, property_definition_id, display_order, string_value) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(opt_id)
        .bind(role_def_id)
        .bind(order as i32)
        .bind(label)
        .execute(&pool)
        .await
        .unwrap();
    }

    let private_def_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO property_definitions (id, user_id, display_name, data_type, is_multi_select) \
         VALUES ($1, $2, 'Alice Note', 'STRING'::property_data_type, FALSE)",
    )
    .bind(private_def_id)
    .bind(ALICE)
    .execute(&pool)
    .await
    .unwrap();

    // Seed 4 documents: shared PM doc, shared Eng doc, Alice-only Secret doc, shared Task doc.
    let doc_pm = Uuid::new_v4();
    let doc_eng = Uuid::new_v4();
    let doc_secret = Uuid::new_v4();
    let doc_task = Uuid::new_v4();
    for (doc_id, name, shared_with_bob) in [
        (doc_pm, "Spec PM", true),
        (doc_eng, "Review Eng", true),
        (doc_secret, "Secret Plan", false),
        (doc_task, "Task Doc", true),
    ] {
        sqlx::query(
            r#"INSERT INTO "Document" (id, name, owner, "createdAt", "updatedAt")
               VALUES ($1, $2, $3, now(), now())"#,
        )
        .bind(doc_id.to_string())
        .bind(name)
        .bind(ALICE)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) \
             VALUES ($1, 'document', $2, 'user', 'owner')",
        )
        .bind(doc_id)
        .bind(ALICE)
        .execute(&pool)
        .await
        .unwrap();
        if shared_with_bob {
            sqlx::query(
                "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) \
                 VALUES ($1, 'document', $2, 'user', 'view')",
            )
            .bind(doc_id)
            .bind(BOB)
            .execute(&pool)
            .await
            .unwrap();
        }
    }
    sqlx::query("INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')")
        .bind(doc_task.to_string())
        .execute(&pool)
        .await
        .unwrap();

    // Attach Role values: docs use entity_type='DOCUMENT', task uses entity_type='TASK'!
    insert_property_value(
        &pool,
        &doc_pm.to_string(),
        "DOCUMENT",
        role_def_id,
        &PropertyValue::SelectOption(vec![opt_pm]),
    )
    .await;
    insert_property_value(
        &pool,
        &doc_pm.to_string(),
        "DOCUMENT",
        private_def_id,
        &PropertyValue::Str("TopSecretNote".into()),
    )
    .await;
    insert_property_value(
        &pool,
        &doc_eng.to_string(),
        "DOCUMENT",
        role_def_id,
        &PropertyValue::SelectOption(vec![opt_eng]),
    )
    .await;
    insert_property_value(
        &pool,
        &doc_secret.to_string(),
        "DOCUMENT",
        role_def_id,
        &PropertyValue::SelectOption(vec![opt_secret]),
    )
    .await;
    insert_property_value(
        &pool,
        &doc_task.to_string(),
        "TASK",
        role_def_id,
        &PropertyValue::SelectOption(vec![opt_task_lead]),
    )
    .await;

    // Create 2 Document columns + 3 EntityProperty columns (Spec Role, Review Role, Spec Private).
    let spec_doc_def = Uuid::new_v4();
    let review_doc_def = Uuid::new_v4();
    let spec_role_placeholder = Uuid::new_v4();
    let review_role_placeholder = Uuid::new_v4();
    let spec_private_placeholder = Uuid::new_v4();

    for (def_id, name, data_type, specific) in [
        (spec_doc_def, "Spec Doc", "ENTITY", Some("DOCUMENT")),
        (review_doc_def, "Review Doc", "ENTITY", Some("DOCUMENT")),
        (spec_role_placeholder, "Spec Role", "STRING", None),
        (review_role_placeholder, "Review Role", "STRING", None),
        (spec_private_placeholder, "Spec Private", "STRING", None),
    ] {
        sqlx::query(
            "INSERT INTO property_definitions \
             (id, database_id, display_name, data_type, is_multi_select, specific_entity_type) \
             VALUES ($1, $2, $3, $4::property_data_type, FALSE, $5::property_entity_type)",
        )
        .bind(def_id)
        .bind(table.database_id.into_uuid())
        .bind(name)
        .bind(data_type)
        .bind(specific)
        .execute(&pool)
        .await
        .unwrap();
    }

    let spec_doc_col = ColumnId::generate();
    let review_doc_col = ColumnId::generate();
    let spec_role_col = ColumnId::generate();
    let review_role_col = ColumnId::generate();
    let spec_private_col = ColumnId::generate();

    for (col_id, def_id, pos, config) in [
        (spec_doc_col, spec_doc_def, "a0", None),
        (review_doc_col, review_doc_def, "a1", None),
        (
            spec_role_col,
            spec_role_placeholder,
            "a2",
            Some(
                serde_json::to_value(ColumnConfig::EntityProperty {
                    source_column_id: spec_doc_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(role_def_id),
                    },
                })
                .unwrap(),
            ),
        ),
        (
            review_role_col,
            review_role_placeholder,
            "a3",
            Some(
                serde_json::to_value(ColumnConfig::EntityProperty {
                    source_column_id: review_doc_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(role_def_id),
                    },
                })
                .unwrap(),
            ),
        ),
        (
            spec_private_col,
            spec_private_placeholder,
            "a4",
            Some(
                serde_json::to_value(ColumnConfig::EntityProperty {
                    source_column_id: spec_doc_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(private_def_id),
                    },
                })
                .unwrap(),
            ),
        ),
    ] {
        sqlx::query(
            "INSERT INTO database_columns (id, table_id, property_definition_id, position, config) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(col_id.into_uuid())
        .bind(table.id.into_uuid())
        .bind(def_id)
        .bind(pos)
        .bind(config)
        .execute(&pool)
        .await
        .unwrap();
    }

    let rows = repo.insert_rows(table.id, ALICE, 4).await.unwrap().unwrap();
    let (r_shared, r_secret, r_task, r_empty) = (rows[0].id, rows[1].id, rows[2].id, rows[3].id);

    let doc_ref = |id: Uuid| {
        PropertyValue::EntityRef(vec![EntityReference {
            entity_id: id.to_string(),
            entity_type: EntityType::Document,
            specific_message_id: None,
        }])
    };
    insert_property_value(
        &pool,
        &r_shared.to_string(),
        "DATABASE_ROW",
        spec_doc_def,
        &doc_ref(doc_pm),
    )
    .await;
    insert_property_value(
        &pool,
        &r_shared.to_string(),
        "DATABASE_ROW",
        review_doc_def,
        &doc_ref(doc_eng),
    )
    .await;
    insert_property_value(
        &pool,
        &r_secret.to_string(),
        "DATABASE_ROW",
        spec_doc_def,
        &doc_ref(doc_secret),
    )
    .await;
    insert_property_value(
        &pool,
        &r_secret.to_string(),
        "DATABASE_ROW",
        review_doc_def,
        &doc_ref(doc_pm),
    )
    .await;
    insert_property_value(
        &pool,
        &r_task.to_string(),
        "DATABASE_ROW",
        spec_doc_def,
        &doc_ref(doc_task),
    )
    .await;

    let hydrator = PgEntityPropertyHydrator::new(pool.clone());
    let row_ids = vec![r_shared, r_secret, r_task, r_empty];

    // 1. Hydrate for Alice: sees all 3 projections including Secret Doc, Task subtype, and Alice Note.
    let mut alice_rows = load_raw_row_props(&pool, &row_ids).await;
    hydrator
        .hydrate_rows(&macro_user(ALICE), &mut alice_rows)
        .await
        .unwrap();
    let val = |map: &HashMap<RowId, Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>>, row: RowId, def: Uuid| {
        map[&row]
            .iter()
            .find(|p| p.property.property_definition_id == def)
            .and_then(|p| p.value.clone())
    };
    assert_eq!(
        val(&alice_rows, r_shared, spec_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_pm]))
    );
    assert_eq!(
        val(&alice_rows, r_shared, review_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_eng]))
    );
    assert_eq!(
        val(&alice_rows, r_shared, spec_private_placeholder),
        Some(PropertyValue::Str("TopSecretNote".into()))
    );
    assert_eq!(
        val(&alice_rows, r_secret, spec_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_secret]))
    );
    assert_eq!(
        val(&alice_rows, r_secret, review_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_pm]))
    );
    assert_eq!(
        val(&alice_rows, r_task, spec_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_task_lead]))
    );
    assert_eq!(val(&alice_rows, r_empty, spec_role_placeholder), None);

    let prop_id = |map: &HashMap<RowId, Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>>, row: RowId, def: Uuid| {
        map[&row]
            .iter()
            .find(|p| p.property.property_definition_id == def)
            .map(|p| p.property.id)
    };
    let doc_pm_role_source_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM entity_properties \
         WHERE entity_id = $1 AND entity_type = 'DOCUMENT'::property_entity_type AND property_definition_id = $2",
    )
    .bind(doc_pm.to_string())
    .bind(role_def_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let shared_spec_id = prop_id(&alice_rows, r_shared, spec_role_placeholder).unwrap();
    let secret_review_id = prop_id(&alice_rows, r_secret, review_role_placeholder).unwrap();
    assert_ne!(
        shared_spec_id, doc_pm_role_source_id,
        "projected property id must not collide with the source document's entity_properties.id"
    );
    assert_ne!(
        secret_review_id, doc_pm_role_source_id,
        "projected property id must not collide with the source document's entity_properties.id"
    );
    assert_ne!(
        shared_spec_id, secret_review_id,
        "two projections of the same source document must have distinct synthetic property ids"
    );

    // 2. Hydrate for Bob: denied doc_secret and Alice's private property (#13983) are redacted,
    // while allowed Review Role on the same row and Task subtype still hydrate cleanly!
    let mut bob_rows = load_raw_row_props(&pool, &row_ids).await;
    hydrator
        .hydrate_rows(&macro_user(BOB), &mut bob_rows)
        .await
        .unwrap();
    assert_eq!(
        prop_id(&bob_rows, r_shared, spec_role_placeholder),
        Some(shared_spec_id),
        "synthetic projected property id should be deterministic across viewers"
    );
    assert_eq!(
        val(&bob_rows, r_shared, spec_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_pm]))
    );
    assert_eq!(
        val(&bob_rows, r_shared, review_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_eng]))
    );
    assert_eq!(val(&bob_rows, r_shared, spec_private_placeholder), None);
    assert_eq!(val(&bob_rows, r_secret, spec_role_placeholder), None);
    assert_eq!(
        val(&bob_rows, r_secret, review_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_pm]))
    );
    assert_eq!(
        val(&bob_rows, r_task, spec_role_placeholder),
        Some(PropertyValue::SelectOption(vec![opt_task_lead]))
    );

    // 3. PgViewRows filtering & sorting for Alice vs Bob.
    let role_options = vec![
        SelectOption {
            id: OptionId::from_uuid(opt_pm),
            label: "PM".into(),
        },
        SelectOption {
            id: OptionId::from_uuid(opt_eng),
            label: "Eng".into(),
        },
        SelectOption {
            id: OptionId::from_uuid(opt_secret),
            label: "Secret".into(),
        },
        SelectOption {
            id: OptionId::from_uuid(opt_task_lead),
            label: "TaskLead".into(),
        },
    ];
    let query_table = QueryTable {
        id: table.id,
        database_id: table.database_id,
        database: "Docs".into(),
        name: "Links".into(),
        source: TableSource::Database,
        columns: vec![
            QueryColumn {
                id: spec_role_placeholder,
                placement: spec_role_col,
                name: "Spec Role".into(),
                kind: QueryKind::Select {
                    multi: false,
                    options: role_options.clone(),
                },
                formula: None,
                read_only: true,
            },
            QueryColumn {
                id: review_role_placeholder,
                placement: review_role_col,
                name: "Review Role".into(),
                kind: QueryKind::Select {
                    multi: false,
                    options: role_options,
                },
                formula: None,
                read_only: true,
            },
            QueryColumn {
                id: spec_private_placeholder,
                placement: spec_private_col,
                name: "Spec Private".into(),
                kind: QueryKind::Text,
                formula: None,
                read_only: true,
            },
        ],
    };

    let alice_ctx = ViewRowsContext {
        viewer_user_id: Some(macro_user(ALICE)),
        entity_properties: vec![
            ViewEntityProperty {
                column_definition_id: spec_role_placeholder,
                source_definition_id: spec_doc_def,
                source_entity_type: EntityPropertySourceKind::Document,
                target_property_id: Some(role_def_id),
            },
            ViewEntityProperty {
                column_definition_id: review_role_placeholder,
                source_definition_id: review_doc_def,
                source_entity_type: EntityPropertySourceKind::Document,
                target_property_id: Some(role_def_id),
            },
            ViewEntityProperty {
                column_definition_id: spec_private_placeholder,
                source_definition_id: spec_doc_def,
                source_entity_type: EntityPropertySourceKind::Document,
                target_property_id: Some(private_def_id),
            },
        ],
    };
    let bob_ctx = ViewRowsContext {
        viewer_user_id: Some(macro_user(BOB)),
        entity_properties: vec![
            ViewEntityProperty {
                column_definition_id: spec_role_placeholder,
                source_definition_id: spec_doc_def,
                source_entity_type: EntityPropertySourceKind::Document,
                target_property_id: Some(role_def_id),
            },
            ViewEntityProperty {
                column_definition_id: review_role_placeholder,
                source_definition_id: review_doc_def,
                source_entity_type: EntityPropertySourceKind::Document,
                target_property_id: Some(role_def_id),
            },
            // Restricted for Bob (#13983) -> target_property_id is None!
            ViewEntityProperty {
                column_definition_id: spec_private_placeholder,
                source_definition_id: spec_doc_def,
                source_entity_type: EntityPropertySourceKind::Document,
                target_property_id: None,
            },
        ],
    };

    // Filter Spec Role = Secret: Alice matches r_secret; Bob gets [] (zero leak!).
    let filter_secret = ViewQuery {
        filter: Some(FilterGroup {
            conjunction: Conjunction::And,
            conditions: vec![FilterNode::Condition(FilterCondition {
                column: spec_role_col,
                test: FilterTest::Options {
                    operator: SetOperator::IsAnyOf,
                    options: vec![OptionId::from_uuid(opt_secret)],
                },
            })],
        }),
        sort: Vec::new(),
    };
    assert_eq!(
        run_view(&pool, &query_table, &filter_secret, &alice_ctx).await,
        vec![r_secret]
    );
    assert_eq!(
        run_view(&pool, &query_table, &filter_secret, &bob_ctx).await,
        Vec::<RowId>::new()
    );

    // Filter Spec Role = TaskLead: both Alice and Bob match r_task (DOCUMENT -> TASK split!).
    let filter_task = ViewQuery {
        filter: Some(FilterGroup {
            conjunction: Conjunction::And,
            conditions: vec![FilterNode::Condition(FilterCondition {
                column: spec_role_col,
                test: FilterTest::Options {
                    operator: SetOperator::IsAnyOf,
                    options: vec![OptionId::from_uuid(opt_task_lead)],
                },
            })],
        }),
        sort: Vec::new(),
    };
    assert_eq!(
        run_view(&pool, &query_table, &filter_task, &alice_ctx).await,
        vec![r_task]
    );
    assert_eq!(
        run_view(&pool, &query_table, &filter_task, &bob_ctx).await,
        vec![r_task]
    );

    // Sort Spec Role ASC: Alice gets [r_shared (PM), r_secret (Secret), r_task (TaskLead), r_empty (NULL)].
    // Bob gets [r_shared (PM), r_task (TaskLead), ...nulls (r_secret, r_empty) ordered by id].
    let sort_spec_role = ViewQuery {
        filter: None,
        sort: vec![SortKey {
            column: spec_role_col,
            direction: SortDirection::Ascending,
        }],
    };
    assert_eq!(
        run_view(&pool, &query_table, &sort_spec_role, &alice_ctx).await,
        vec![r_shared, r_secret, r_task, r_empty]
    );
    let bob_sorted = run_view(&pool, &query_table, &sort_spec_role, &bob_ctx).await;
    assert_eq!(&bob_sorted[..2], &[r_shared, r_task]);
    assert_eq!(bob_sorted.len(), 4);

    // Filter Spec Private = "TopSecretNote": Alice gets [r_shared]; Bob gets [] (zero joins!).
    let filter_private = ViewQuery {
        filter: Some(FilterGroup {
            conjunction: Conjunction::And,
            conditions: vec![FilterNode::Condition(FilterCondition {
                column: spec_private_col,
                test: FilterTest::Text {
                    operator: TextOperator::Is,
                    value: "TopSecretNote".into(),
                },
            })],
        }),
        sort: Vec::new(),
    };
    assert_eq!(
        run_view(&pool, &query_table, &filter_private, &alice_ctx).await,
        vec![r_shared]
    );
    assert_eq!(
        run_view(&pool, &query_table, &filter_private, &bob_ctx).await,
        Vec::<RowId>::new()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_company_and_initiative_access_gates_in_hydration_and_view_rows(pool: PgPool) {
    let (repo, table, _) = fixture(&pool).await;
    insert_bob(&pool).await;
    let team_id = Uuid::new_v4();
    sqlx::query("INSERT INTO team (id, name, owner_id, seat_count) VALUES ($1, 'Sales', $2, 5)")
        .bind(team_id)
        .bind(ALICE)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access) \
         VALUES ($1, $2, 'owner', TRUE), ($1, $3, 'member', FALSE)",
    )
    .bind(team_id)
    .bind(ALICE)
    .bind(BOB)
    .execute(&pool)
    .await
    .unwrap();

    let tier_def = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select) \
         VALUES ($1, $2, 'Tier', 'STRING'::property_data_type, FALSE)",
    )
    .bind(tier_def)
    .bind(team_id)
    .execute(&pool)
    .await
    .unwrap();

    let co_team = Uuid::new_v4();
    let co_hidden = Uuid::new_v4();
    let co_private = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, custom_name, visibility, hidden, first_interaction, last_interaction) \
         VALUES ($1, $3, 'Public Co', 'team', FALSE, now(), now()), \
                ($2, $3, 'Hidden Co', 'team', TRUE, now(), now())",
    )
    .bind(co_team)
    .bind(co_hidden)
    .bind(team_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, user_id, custom_name, visibility, hidden, first_interaction, last_interaction) \
         VALUES ($1, $2, $3, 'Private Co', 'private', FALSE, now(), now())",
    )
    .bind(co_private)
    .bind(team_id)
    .bind(ALICE)
    .execute(&pool)
    .await
    .unwrap();

    insert_property_value(
        &pool,
        &co_team.to_string(),
        "COMPANY",
        tier_def,
        &PropertyValue::Str("Enterprise".into()),
    )
    .await;
    insert_property_value(
        &pool,
        &co_hidden.to_string(),
        "COMPANY",
        tier_def,
        &PropertyValue::Str("HiddenTier".into()),
    )
    .await;
    insert_property_value(
        &pool,
        &co_private.to_string(),
        "COMPANY",
        tier_def,
        &PropertyValue::Str("PrivateTier".into()),
    )
    .await;

    let ini_shared = Uuid::new_v4();
    let ini_secret = Uuid::new_v4();
    for (ini_id, name, sp_id, shared) in [
        (ini_shared, "Shared Init", "sp-shared-init", true),
        (ini_secret, "Secret Init", "sp-secret-init", false),
    ] {
        sqlx::query(r#"INSERT INTO "SharePermission" (id) VALUES ($1)"#)
            .bind(sp_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO initiative (id, name, owner_user_id, share_permission_id) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(ini_id)
        .bind(name)
        .bind(ALICE)
        .bind(sp_id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) \
             VALUES ($1, 'initiative', $2, 'user', 'owner')",
        )
        .bind(ini_id)
        .bind(ALICE)
        .execute(&pool)
        .await
        .unwrap();
        if shared {
            sqlx::query(
                "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) \
                 VALUES ($1, 'initiative', $2, 'user', 'view')",
            )
            .bind(ini_id)
            .bind(BOB)
            .execute(&pool)
            .await
            .unwrap();
        }
    }
    insert_property_value(
        &pool,
        &ini_shared.to_string(),
        "INITIATIVE",
        tier_def,
        &PropertyValue::Str("Active".into()),
    )
    .await;
    insert_property_value(
        &pool,
        &ini_secret.to_string(),
        "INITIATIVE",
        tier_def,
        &PropertyValue::Str("Classified".into()),
    )
    .await;

    let co_src_def = Uuid::new_v4();
    let ini_src_def = Uuid::new_v4();
    let co_tier_ph = Uuid::new_v4();
    let ini_tier_ph = Uuid::new_v4();
    for (def_id, name, dt, specific) in [
        (co_src_def, "Company", "ENTITY", Some("COMPANY")),
        (ini_src_def, "Initiative", "ENTITY", Some("INITIATIVE")),
        (co_tier_ph, "Company Tier", "STRING", None),
        (ini_tier_ph, "Initiative Tier", "STRING", None),
    ] {
        sqlx::query(
            "INSERT INTO property_definitions \
             (id, database_id, display_name, data_type, is_multi_select, specific_entity_type) \
             VALUES ($1, $2, $3, $4::property_data_type, FALSE, $5::property_entity_type)",
        )
        .bind(def_id)
        .bind(table.database_id.into_uuid())
        .bind(name)
        .bind(dt)
        .bind(specific)
        .execute(&pool)
        .await
        .unwrap();
    }

    let co_col = ColumnId::generate();
    let ini_col = ColumnId::generate();
    let co_tier_col = ColumnId::generate();
    let ini_tier_col = ColumnId::generate();
    for (col_id, def_id, pos, config) in [
        (co_col, co_src_def, "a0", None),
        (ini_col, ini_src_def, "a1", None),
        (
            co_tier_col,
            co_tier_ph,
            "a2",
            Some(
                serde_json::to_value(ColumnConfig::EntityProperty {
                    source_column_id: co_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(tier_def),
                    },
                })
                .unwrap(),
            ),
        ),
        (
            ini_tier_col,
            ini_tier_ph,
            "a3",
            Some(
                serde_json::to_value(ColumnConfig::EntityProperty {
                    source_column_id: ini_col,
                    target: EntityPropertyTarget::Property {
                        property_id: PropertyId::from_uuid(tier_def),
                    },
                })
                .unwrap(),
            ),
        ),
    ] {
        sqlx::query(
            "INSERT INTO database_columns (id, table_id, property_definition_id, position, config) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(col_id.into_uuid())
        .bind(table.id.into_uuid())
        .bind(def_id)
        .bind(pos)
        .bind(config)
        .execute(&pool)
        .await
        .unwrap();
    }

    let rows = repo.insert_rows(table.id, ALICE, 3).await.unwrap().unwrap();
    let (r_public, r_hidden, r_private) = (rows[0].id, rows[1].id, rows[2].id);
    let make_ref = |id: Uuid, ty: EntityType| {
        PropertyValue::EntityRef(vec![EntityReference {
            entity_id: id.to_string(),
            entity_type: ty,
            specific_message_id: None,
        }])
    };
    insert_property_value(
        &pool,
        &r_public.to_string(),
        "DATABASE_ROW",
        co_src_def,
        &make_ref(co_team, EntityType::Company),
    )
    .await;
    insert_property_value(
        &pool,
        &r_hidden.to_string(),
        "DATABASE_ROW",
        co_src_def,
        &make_ref(co_hidden, EntityType::Company),
    )
    .await;
    insert_property_value(
        &pool,
        &r_private.to_string(),
        "DATABASE_ROW",
        co_src_def,
        &make_ref(co_private, EntityType::Company),
    )
    .await;
    insert_property_value(
        &pool,
        &r_public.to_string(),
        "DATABASE_ROW",
        ini_src_def,
        &make_ref(ini_shared, EntityType::Initiative),
    )
    .await;
    insert_property_value(
        &pool,
        &r_hidden.to_string(),
        "DATABASE_ROW",
        ini_src_def,
        &make_ref(ini_secret, EntityType::Initiative),
    )
    .await;

    let hydrator = PgEntityPropertyHydrator::new(pool.clone());
    let row_ids = vec![r_public, r_hidden, r_private];
    let mut alice_rows = load_raw_row_props(&pool, &row_ids).await;
    hydrator
        .hydrate_rows(&macro_user(ALICE), &mut alice_rows)
        .await
        .unwrap();
    let mut bob_rows = load_raw_row_props(&pool, &row_ids).await;
    hydrator
        .hydrate_rows(&macro_user(BOB), &mut bob_rows)
        .await
        .unwrap();

    let val = |map: &HashMap<RowId, Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>>, row: RowId, def: Uuid| {
        map[&row]
            .iter()
            .find(|p| p.property.property_definition_id == def)
            .and_then(|p| p.value.clone())
    };
    // Alice sees all companies + initiatives.
    assert_eq!(
        val(&alice_rows, r_public, co_tier_ph),
        Some(PropertyValue::Str("Enterprise".into()))
    );
    assert_eq!(
        val(&alice_rows, r_hidden, co_tier_ph),
        Some(PropertyValue::Str("HiddenTier".into()))
    );
    assert_eq!(
        val(&alice_rows, r_private, co_tier_ph),
        Some(PropertyValue::Str("PrivateTier".into()))
    );
    assert_eq!(
        val(&alice_rows, r_public, ini_tier_ph),
        Some(PropertyValue::Str("Active".into()))
    );
    assert_eq!(
        val(&alice_rows, r_hidden, ini_tier_ph),
        Some(PropertyValue::Str("Classified".into()))
    );

    // Bob (member without crm_access) sees NO company properties (not even team-visible ones),
    // and only the shared initiative!
    assert_eq!(val(&bob_rows, r_public, co_tier_ph), None);
    assert_eq!(val(&bob_rows, r_hidden, co_tier_ph), None);
    assert_eq!(val(&bob_rows, r_private, co_tier_ph), None);
    assert_eq!(
        val(&bob_rows, r_public, ini_tier_ph),
        Some(PropertyValue::Str("Active".into()))
    );
    assert_eq!(val(&bob_rows, r_hidden, ini_tier_ph), None);

    // Same per-viewer access enforcement through EntityPropertyCellHydrator (storage consumers / CRM pipelines).
    {
        use databases_core::entity_property_hydration::EntityPropertyCellHydrator;
        let to_cell_map = |rows: &HashMap<RowId, Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>>| {
            rows.iter()
                .map(|(row_id, props)| {
                    let cells = props
                        .iter()
                        .filter(|p| {
                            p.property.property_definition_id == co_src_def
                                || p.property.property_definition_id == ini_src_def
                        })
                        .filter_map(|p| {
                            p.value
                                .clone()
                                .map(|v| (p.property.property_definition_id, v))
                        })
                        .collect::<HashMap<_, _>>();
                    (*row_id, cells)
                })
                .collect::<HashMap<_, _>>()
        };
        let mut alice_cells = to_cell_map(&alice_rows);
        let mut bob_cells = to_cell_map(&bob_rows);
        hydrator
            .hydrate_storage_cells(&macro_user(ALICE), &mut alice_cells)
            .await
            .unwrap();
        hydrator
            .hydrate_storage_cells(&macro_user(BOB), &mut bob_cells)
            .await
            .unwrap();
        assert_eq!(
            alice_cells[&r_public].get(&co_tier_ph),
            Some(&PropertyValue::Str("Enterprise".into()))
        );
        assert_eq!(
            alice_cells[&r_hidden].get(&co_tier_ph),
            Some(&PropertyValue::Str("HiddenTier".into()))
        );
        assert_eq!(
            alice_cells[&r_private].get(&co_tier_ph),
            Some(&PropertyValue::Str("PrivateTier".into()))
        );
        assert_eq!(bob_cells[&r_public].get(&co_tier_ph), None);
        assert_eq!(bob_cells[&r_hidden].get(&co_tier_ph), None);
        assert_eq!(bob_cells[&r_private].get(&co_tier_ph), None);
        assert_eq!(
            bob_cells[&r_public].get(&ini_tier_ph),
            Some(&PropertyValue::Str("Active".into()))
        );
        assert_eq!(bob_cells[&r_hidden].get(&ini_tier_ph), None);
    }

    // Same enforcement in PgViewRows!
    let query_table = QueryTable {
        id: table.id,
        database_id: table.database_id,
        database: "CRM".into(),
        name: "Deals".into(),
        source: TableSource::Database,
        columns: vec![
            QueryColumn {
                id: co_tier_ph,
                placement: co_tier_col,
                name: "Company Tier".into(),
                kind: QueryKind::Text,
                formula: None,
                read_only: true,
            },
            QueryColumn {
                id: ini_tier_ph,
                placement: ini_tier_col,
                name: "Initiative Tier".into(),
                kind: QueryKind::Text,
                formula: None,
                read_only: true,
            },
        ],
    };
    let ep_specs = vec![
        ViewEntityProperty {
            column_definition_id: co_tier_ph,
            source_definition_id: co_src_def,
            source_entity_type: EntityPropertySourceKind::Company,
            target_property_id: Some(tier_def),
        },
        ViewEntityProperty {
            column_definition_id: ini_tier_ph,
            source_definition_id: ini_src_def,
            source_entity_type: EntityPropertySourceKind::Initiative,
            target_property_id: Some(tier_def),
        },
    ];
    let alice_ctx = ViewRowsContext {
        viewer_user_id: Some(macro_user(ALICE)),
        entity_properties: ep_specs.clone(),
    };
    let bob_ctx = ViewRowsContext {
        viewer_user_id: Some(macro_user(BOB)),
        entity_properties: ep_specs,
    };

    let filter_public = ViewQuery {
        filter: Some(FilterGroup {
            conjunction: Conjunction::And,
            conditions: vec![FilterNode::Condition(FilterCondition {
                column: co_tier_col,
                test: FilterTest::Text {
                    operator: TextOperator::Is,
                    value: "Enterprise".into(),
                },
            })],
        }),
        sort: Vec::new(),
    };
    assert_eq!(
        run_view(&pool, &query_table, &filter_public, &alice_ctx).await,
        vec![r_public]
    );
    assert_eq!(
        run_view(&pool, &query_table, &filter_public, &bob_ctx).await,
        Vec::<RowId>::new()
    );

    let filter_hidden = ViewQuery {
        filter: Some(FilterGroup {
            conjunction: Conjunction::And,
            conditions: vec![FilterNode::Condition(FilterCondition {
                column: co_tier_col,
                test: FilterTest::Text {
                    operator: TextOperator::Is,
                    value: "HiddenTier".into(),
                },
            })],
        }),
        sort: Vec::new(),
    };
    assert_eq!(
        run_view(&pool, &query_table, &filter_hidden, &alice_ctx).await,
        vec![r_hidden]
    );
    assert_eq!(
        run_view(&pool, &query_table, &filter_hidden, &bob_ctx).await,
        Vec::<RowId>::new()
    );

    let filter_classified = ViewQuery {
        filter: Some(FilterGroup {
            conjunction: Conjunction::And,
            conditions: vec![FilterNode::Condition(FilterCondition {
                column: ini_tier_col,
                test: FilterTest::Text {
                    operator: TextOperator::Is,
                    value: "Classified".into(),
                },
            })],
        }),
        sort: Vec::new(),
    };
    assert_eq!(
        run_view(&pool, &query_table, &filter_classified, &alice_ctx).await,
        vec![r_hidden]
    );
    assert_eq!(
        run_view(&pool, &query_table, &filter_classified, &bob_ctx).await,
        Vec::<RowId>::new()
    );
}
