//! A cell may not newly reference a teammate's private CRM company, or a
//! person under one, through the service as hosts build it.

use databases_types::{
    CellValue, CellWrite, ColumnChange, ColumnId, ColumnKind, DatabaseOp, EntityKind, EntityRef,
    NewColumn, OpResult, RowsChange,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

use super::apply_ops::{Guests, edit, guests, insert_named_user, service, viewer};
use databases_core::models::DatabaseError;
use databases_core::ports::DatabasesService;

const TEAMMATE: &str = "macro|teammate@example.com";

struct Records {
    team_company: Uuid,
    own_company: Uuid,
    teammates_company: Uuid,
    teammates_person: Uuid,
}

/// The writer's team, where the writer keeps one company private and a
/// teammate keeps another, with a person under it.
async fn records(pool: &PgPool) -> Records {
    insert_named_user(pool, TEAMMATE).await;
    let team = Uuid::now_v7();
    let writer = viewer().user_id.as_ref().to_string();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Example Team', $2)",
        team,
        &writer
    )
    .execute(pool)
    .await
    .unwrap();
    for (user, role) in [(writer.as_str(), "owner"), (TEAMMATE, "member")] {
        sqlx::query!(
            "INSERT INTO team_user (user_id, team_id, team_role, crm_access)
             VALUES ($1, $2, $3::text::team_role, true)",
            user,
            team,
            role
        )
        .execute(pool)
        .await
        .unwrap();
    }
    let records = Records {
        team_company: Uuid::now_v7(),
        own_company: Uuid::now_v7(),
        teammates_company: Uuid::now_v7(),
        teammates_person: Uuid::now_v7(),
    };
    for (id, owner) in [
        (records.team_company, None),
        (records.own_company, Some(writer.as_str())),
        (records.teammates_company, Some(TEAMMATE)),
    ] {
        sqlx::query!(
            "INSERT INTO crm_companies (id, team_id, visibility, user_id, first_interaction, last_interaction)
             VALUES ($1, $2, CASE WHEN $3::text IS NULL THEN 'team' ELSE 'private' END, $3, now(), now())",
            id,
            team,
            owner
        )
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, company_id, email, first_interaction, last_interaction)
         VALUES ($1, $2, $3, 'sam@example.com', now(), now())",
        records.teammates_person,
        team,
        records.teammates_company
    )
    .execute(pool)
    .await
    .unwrap();
    records
}

fn references(kind: EntityKind, ids: &[Uuid]) -> CellValue {
    CellValue::Entities(
        ids.iter()
            .map(|id| EntityRef {
                entity_type: kind,
                entity_id: id.to_string(),
            })
            .collect(),
    )
}

async fn insert(
    pool: &PgPool,
    guests: &Guests,
    column: ColumnId,
    value: CellValue,
) -> Result<Vec<OpResult>, DatabaseError> {
    service(pool)
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![DatabaseOp::Rows {
                table: guests.table_id,
                change: RowsChange::Insert {
                    rows: vec![vec![
                        CellWrite {
                            column: guests.name,
                            value: CellValue::Text("Lookbook shoot".into()),
                        },
                        CellWrite { column, value },
                    ]],
                    ids: None,
                },
            }]
            .into(),
        )
        .await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_may_not_reference_a_teammates_private_company_or_its_people(pool: PgPool) {
    let guests = guests(&pool).await;
    let records = records(&pool).await;
    let (account, contact) = (ColumnId::generate(), ColumnId::generate());
    let column = |column, name: &str, target| DatabaseOp::Column {
        table: guests.table_id,
        column,
        change: ColumnChange::Create {
            definition: NewColumn::New {
                name: name.into(),
                kind: ColumnKind::Entity {
                    target,
                    multi: true,
                },
                options: Vec::new(),
                infer_type: false,
            },
            after: None,
        },
    };
    service(&pool)
        .apply_ops(
            edit(guests.database_id),
            viewer(),
            vec![
                column(account, "Account", EntityKind::Company),
                column(contact, "Contact", EntityKind::Contact),
            ]
            .into(),
        )
        .await
        .unwrap();

    for (column, value) in [
        (
            account,
            references(
                EntityKind::Company,
                &[records.team_company, records.teammates_company],
            ),
        ),
        (
            contact,
            references(EntityKind::Contact, &[records.teammates_person]),
        ),
    ] {
        match insert(&pool, &guests, column, value).await {
            Err(DatabaseError::InvalidOp(refusal)) => assert_eq!(
                refusal.reason,
                "a referenced company or person is not accessible"
            ),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    insert(
        &pool,
        &guests,
        account,
        references(
            EntityKind::Company,
            &[records.team_company, records.own_company],
        ),
    )
    .await
    .unwrap();
}
