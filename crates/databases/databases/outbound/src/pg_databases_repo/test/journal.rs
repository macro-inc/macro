//! The change journal over Postgres, on the guest list the owner was shown:
//! what each committed batch records, a row's history, and that each
//! change's inverse puts the table back as it was.

mod fixture;
mod inverse_replay;
pub(super) use fixture::{
    JULIA, WOLF, edit_as, insert_guests, julia_deletes_omar, julia_says_maybe, person, table_state,
    user, wolf_deletes_plus_ones,
};

use std::collections::BTreeMap;

use chrono::DateTime;
use databases_types::{CellValue, OptionRef};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use serde_json::json;
use sqlx::PgPool;
use {
    entity_access_core::models::AccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::ViewAccessLevel,
};

use super::apply_ops::{insert_named_user, service};
use crate::pg_databases_repo::PgDatabasesRepo;
use databases_core::journal::{RowChangeKind, RowHistoryEntry};
use databases_core::models::{ChangeId, DatabaseId, RowId, TableId, TableVersion};
use databases_core::ports::{DatabasesRepo, DatabasesService};

/// The shared fixture plus the definition metadata asserted by adapter tests.
pub(super) struct Wedding {
    common: fixture::Wedding,
    pub(super) plus_ones_definition: uuid::Uuid,
}

impl std::ops::Deref for Wedding {
    type Target = fixture::Wedding;

    fn deref(&self) -> &Self::Target {
        &self.common
    }
}

pub(super) async fn wedding(pool: &PgPool) -> Wedding {
    let (common, plus_ones_definition) = fixture::seed_wedding(pool).await;
    Wedding {
        common,
        plus_ones_definition,
    }
}

pub(super) fn view_as(id: &str, database_id: DatabaseId) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new_authenticated_user(
        user(id),
        Entity {
            entity_id: database_id.to_string(),
            entity_type: EntityType::Database,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
    )
    .unwrap()
}

async fn position_of(pool: &PgPool, table: TableId, row: RowId) -> String {
    PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()))
        .row_refs(table)
        .await
        .unwrap()
        .into_iter()
        .find(|stored| stored.id == row)
        .unwrap()
        .position
        .to_string()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_committed_batch_of_the_guest_list_is_journaled_with_its_inverse(pool: PgPool) {
    let wedding = wedding(&pool).await;
    let (maria, omar) = insert_guests(&pool, &wedding).await;
    julia_says_maybe(&pool, &wedding, maria).await;
    let omar_position = position_of(&pool, wedding.table_id, omar).await;
    julia_deletes_omar(&pool, &wedding, omar).await;
    wolf_deletes_plus_ones(&pool, &wedding).await;

    let changes = sqlx::query!(
        r#"SELECT id, database_id, table_id, version, actor, acting_bot, ops, inverse, payload_version
           FROM database_changes ORDER BY id"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let changes: Vec<_> = changes
        .into_iter()
        .map(|change| {
            assert_eq!(change.payload_version, 1);
            (
                change.id,
                change.database_id,
                change.table_id,
                change.version,
                change.actor,
                change.acting_bot,
                change.ops,
                change.inverse,
            )
        })
        .collect();
    let (database, table) = (
        wedding.database_id.into_uuid(),
        wedding.table_id.into_uuid(),
    );
    let maria_cells = json!({
        wedding.name.to_string(): {"type": "text", "value": "Maria"},
        wedding.rsvp.to_string(): {"type": "options", "value": [{"id": wedding.yes}]},
        wedding.plus_ones.to_string(): {"type": "number", "value": 1.0},
    });
    let omar_cells = json!({
        wedding.name.to_string(): {"type": "text", "value": "Omar"},
        wedding.rsvp.to_string(): {"type": "options", "value": [{"id": wedding.no}]},
    });
    assert_eq!(
        changes[1..].to_vec(),
        vec![
            (
                2,
                database,
                table,
                2,
                Some(WOLF.to_string()),
                None,
                json!([{
                    "kind": "rows",
                    "table": wedding.table_id,
                    "change": {"kind": "insert", "rows": [
                        [
                            {"column": wedding.name, "value": {"type": "text", "value": "Maria"}},
                            {"column": wedding.rsvp, "value": {"type": "options", "value": [{"id": wedding.yes}]}},
                            {"column": wedding.plus_ones, "value": {"type": "number", "value": 1.0}},
                        ],
                        [
                            {"column": wedding.name, "value": {"type": "text", "value": "Omar"}},
                            {"column": wedding.rsvp, "value": {"type": "options", "value": [{"id": wedding.no}]}},
                        ],
                    ]},
                }]),
                json!({
                    "formatVersion": 1,
                    "incomplete": false,
                    "ops": [{
                        "kind": "rows",
                        "table": wedding.table_id,
                        "change": {"kind": "delete", "rows": [maria, omar]},
                    }],
                    "before": {"cells": {}},
                    "after": {"cells": {
                        maria.to_string(): maria_cells,
                        omar.to_string(): omar_cells,
                    }},
                }),
            ),
            (
                3,
                database,
                table,
                3,
                Some(JULIA.to_string()),
                None,
                json!([{
                    "kind": "rows",
                    "table": wedding.table_id,
                    "change": {"kind": "update", "changes": {"kind": "per_row", "rows": [{
                        "row": maria,
                        "cells": [{"column": wedding.rsvp, "value": {"type": "options", "value": [{"id": wedding.maybe}]}}],
                    }]}},
                }]),
                json!({
                    "formatVersion": 1,
                    "incomplete": false,
                    "ops": [{
                        "kind": "rows",
                        "table": wedding.table_id,
                        "change": {"kind": "update", "changes": {"kind": "per_row", "rows": [{
                            "row": maria,
                            "cells": [{"column": wedding.rsvp, "value": {"type": "options", "value": [{"id": wedding.yes}]}}],
                        }]}},
                    }],
                    "before": {"cells": {maria.to_string(): maria_cells}},
                    "after": {"cells": {maria.to_string(): {
                        wedding.rsvp.to_string(): {"type": "options", "value": [{"id": wedding.maybe}]},
                    }}},
                }),
            ),
            (
                4,
                database,
                table,
                4,
                Some(JULIA.to_string()),
                None,
                json!([{
                    "kind": "rows",
                    "table": wedding.table_id,
                    "change": {"kind": "delete", "rows": [omar]},
                }]),
                json!({
                    "formatVersion": 1,
                    "incomplete": false,
                    "ops": [{
                        "kind": "rows",
                        "table": wedding.table_id,
                        "change": {"kind": "insert", "rows": [[
                            {"column": wedding.name, "value": {"type": "text", "value": "Omar"}},
                            {"column": wedding.rsvp, "value": {"type": "options", "value": [{"id": wedding.no}]}},
                        ]]},
                    }],
                    "restoredRows": {"0": [{"id": omar, "position": omar_position}]},
                    "before": {"cells": {omar.to_string(): omar_cells}},
                    "after": {"cells": {}},
                }),
            ),
            (
                5,
                database,
                table,
                5,
                Some(WOLF.to_string()),
                None,
                json!([{
                    "kind": "column",
                    "table": wedding.table_id,
                    "column": wedding.plus_ones,
                    "change": {"kind": "delete"},
                }]),
                json!({
                    "formatVersion": 1,
                    "incomplete": false,
                    "restoredColumns": {wedding.plus_ones.to_string(): {"kind": {"type": "number"}, "infer_type": false, "nullable": true}},
                    "ops": [
                        {
                            "kind": "column",
                            "table": wedding.table_id,
                            "column": wedding.plus_ones,
                            "change": {"kind": "create", "definition": {
                                "source": "existing",
                                "property": wedding.plus_ones_definition,
                            }},
                        },
                        {
                            "kind": "rows",
                            "table": wedding.table_id,
                            "change": {"kind": "update", "changes": {"kind": "per_row", "rows": [{
                                "row": maria,
                                "cells": [{"column": wedding.plus_ones, "value": {"type": "number", "value": 1.0}}],
                            }]}},
                        },
                        {
                            "kind": "table",
                            "table": wedding.table_id,
                            "change": {"kind": "reorder_columns", "order": [wedding.name, wedding.rsvp, wedding.plus_ones]},
                        },
                    ],
                    "before": {"cells": {maria.to_string(): {
                        wedding.plus_ones.to_string(): {"type": "number", "value": 1.0},
                    }}},
                    "after": {"cells": {}},
                }),
            ),
        ]
    );

    let rows = sqlx::query!(
        r#"SELECT change_id, row_id, kind, columns FROM database_change_rows
           ORDER BY change_id, row_id"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let rows: Vec<_> = rows
        .into_iter()
        .map(|row| (row.change_id, row.row_id, row.kind, row.columns))
        .collect();
    let mut inserted = vec![
        (
            2,
            maria.into_uuid(),
            "insert".to_string(),
            vec![
                wedding.name.into_uuid(),
                wedding.rsvp.into_uuid(),
                wedding.plus_ones.into_uuid(),
            ],
        ),
        (
            2,
            omar.into_uuid(),
            "insert".to_string(),
            vec![wedding.name.into_uuid(), wedding.rsvp.into_uuid()],
        ),
    ];
    inserted.sort_by_key(|(_, row, _, _)| *row);
    let mut expected = inserted;
    expected.extend([
        (
            3,
            maria.into_uuid(),
            "update".to_string(),
            vec![wedding.rsvp.into_uuid()],
        ),
        (
            4,
            omar.into_uuid(),
            "delete".to_string(),
            vec![wedding.name.into_uuid(), wedding.rsvp.into_uuid()],
        ),
        (
            5,
            maria.into_uuid(),
            "update".to_string(),
            vec![wedding.plus_ones.into_uuid()],
        ),
    ]);
    assert_eq!(rows, expected);

    let columns = sqlx::query!(
        r#"SELECT change_id, column_id, kind FROM database_change_columns ORDER BY change_id, kind"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let columns: Vec<_> = columns
        .into_iter()
        .map(|column| (column.change_id, column.column_id, column.kind))
        .collect();
    assert_eq!(
        columns,
        vec![
            (1, wedding.rsvp.into_uuid(), "create".to_string()),
            (1, wedding.plus_ones.into_uuid(), "create".to_string()),
            (5, wedding.plus_ones.into_uuid(), "delete".to_string()),
        ]
    );

    let updated_by = sqlx::query_scalar!(
        "SELECT updated_by FROM database_rows WHERE id = $1",
        maria.into_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(updated_by.as_deref(), Some(JULIA));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rows_history_reads_newest_first_even_after_the_row_is_deleted(pool: PgPool) {
    let wedding = wedding(&pool).await;
    let (maria, omar) = insert_guests(&pool, &wedding).await;
    julia_says_maybe(&pool, &wedding, maria).await;
    julia_deletes_omar(&pool, &wedding, omar).await;
    wolf_deletes_plus_ones(&pool, &wedding).await;
    let service = service(&pool);
    let without_time = |entries: Vec<RowHistoryEntry>| -> Vec<RowHistoryEntry> {
        entries
            .into_iter()
            .map(|entry| RowHistoryEntry {
                at: DateTime::UNIX_EPOCH,
                ..entry
            })
            .collect()
    };

    let maria_history = service
        .row_history(view_as(WOLF, wedding.database_id), wedding.table_id, maria)
        .await
        .unwrap();
    let omar_history = service
        .row_history(view_as(WOLF, wedding.database_id), wedding.table_id, omar)
        .await
        .unwrap();

    assert_eq!(
        without_time(maria_history),
        vec![
            RowHistoryEntry {
                change: ChangeId(5),
                version: TableVersion(5),
                actor: Some(WOLF.into()),
                acting_bot: None,
                at: DateTime::UNIX_EPOCH,
                kind: RowChangeKind::Update,
                columns: vec![wedding.plus_ones],
                before: BTreeMap::from([(wedding.plus_ones, CellValue::Number(1.0))]),
                after: BTreeMap::new(),
            },
            RowHistoryEntry {
                change: ChangeId(3),
                version: TableVersion(3),
                actor: Some(JULIA.into()),
                acting_bot: None,
                at: DateTime::UNIX_EPOCH,
                kind: RowChangeKind::Update,
                columns: vec![wedding.rsvp],
                before: BTreeMap::from([(
                    wedding.rsvp,
                    CellValue::Options(vec![OptionRef::Id(wedding.yes)])
                )]),
                after: BTreeMap::from([(
                    wedding.rsvp,
                    CellValue::Options(vec![OptionRef::Id(wedding.maybe)])
                )]),
            },
            RowHistoryEntry {
                change: ChangeId(2),
                version: TableVersion(2),
                actor: Some(WOLF.into()),
                acting_bot: None,
                at: DateTime::UNIX_EPOCH,
                kind: RowChangeKind::Insert,
                columns: vec![wedding.name, wedding.rsvp, wedding.plus_ones],
                before: BTreeMap::new(),
                after: BTreeMap::from([
                    (wedding.name, CellValue::Text("Maria".into())),
                    (
                        wedding.rsvp,
                        CellValue::Options(vec![OptionRef::Id(wedding.yes)])
                    ),
                    (wedding.plus_ones, CellValue::Number(1.0)),
                ]),
            },
        ]
    );
    assert_eq!(
        without_time(omar_history),
        vec![
            RowHistoryEntry {
                change: ChangeId(4),
                version: TableVersion(4),
                actor: Some(JULIA.into()),
                acting_bot: None,
                at: DateTime::UNIX_EPOCH,
                kind: RowChangeKind::Delete,
                columns: vec![wedding.name, wedding.rsvp],
                before: BTreeMap::from([
                    (wedding.name, CellValue::Text("Omar".into())),
                    (
                        wedding.rsvp,
                        CellValue::Options(vec![OptionRef::Id(wedding.no)])
                    ),
                ]),
                after: BTreeMap::new(),
            },
            RowHistoryEntry {
                change: ChangeId(2),
                version: TableVersion(2),
                actor: Some(WOLF.into()),
                acting_bot: None,
                at: DateTime::UNIX_EPOCH,
                kind: RowChangeKind::Insert,
                columns: vec![wedding.name, wedding.rsvp],
                before: BTreeMap::new(),
                after: BTreeMap::from([
                    (wedding.name, CellValue::Text("Omar".into())),
                    (
                        wedding.rsvp,
                        CellValue::Options(vec![OptionRef::Id(wedding.no)])
                    ),
                ]),
            },
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unknown_journal_payload_versions_are_refused_by_every_history_reader(pool: PgPool) {
    let wedding = wedding(&pool).await;
    let (maria, _) = insert_guests(&pool, &wedding).await;
    let repo = PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone()));
    let changes = repo
        .changes_after(wedding.table_id, TableVersion(0))
        .await
        .unwrap();
    let change = changes.last().unwrap().change.id;
    assert!(
        !repo
            .row_history(wedding.database_id, wedding.table_id, maria)
            .await
            .unwrap()
            .is_empty()
    );

    sqlx::query!(
        "UPDATE database_changes SET payload_version = 2 WHERE id = $1",
        change.0
    )
    .execute(&pool)
    .await
    .unwrap();

    let errors = [
        repo.change(wedding.database_id, change).await.unwrap_err(),
        repo.changes_after(wedding.table_id, TableVersion(0))
            .await
            .unwrap_err(),
        repo.row_history(wedding.database_id, wedding.table_id, maria)
            .await
            .unwrap_err(),
    ];
    for error in errors {
        assert!(matches!(
            error,
            crate::pg_databases_repo::PgDatabasesRepoError::UnsupportedJournalPayloadVersion(2)
        ));
    }
}
