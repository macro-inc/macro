//! Running a saved question by id over its own database alone.

use chrono::Utc;
use databases_core::models::{QueryId, SavedQuery};
use uuid::Uuid;

use super::*;
use crate::outcome::SavedQueryResult;
use crate::test_support::{Shared, user};

const QUESTION: QueryId = QueryId::from_uuid(Uuid::from_u128(0x0e21));

/// `world` with one saved question, `sql`, scoped to `database_id`.
fn with_question(world: &Shared, database_id: Option<DatabaseId>, sql: &str) {
    world.lock().unwrap().queries.push(SavedQuery {
        id: QUESTION,
        definition: QueryDefinition::V1 {
            query: sql.to_string(),
        },
        database_id,
        created_by: Some(OWNER.to_string()),
        created_at: Utc::now(),
    });
}

fn as_user(id: &'static str) -> Viewer {
    Viewer {
        user_id: user(id),
        acting_bot: None,
    }
}

#[tokio::test]
async fn a_question_answers_from_its_own_database() {
    let world = world();
    with_question(
        &world,
        Some(OFFSITE),
        "SELECT \"Name\" FROM \"Guests\" ORDER BY \"Name\"",
    );

    let answer = sql(&world)
        .run_saved_query(as_user(VIEWER), QUESTION)
        .await
        .expect("the viewer can view Offsite");

    assert_eq!(
        answer,
        SavedQueryResult {
            columns: vec![ResultColumn {
                name: "Name".into(),
                kind: OutcomeKind::Text,
                options: Vec::new(),
                target: None,
                related_table: None,
            }],
            rows: vec![
                vec![Some(Cell::Text("Maria".into()))],
                vec![Some(Cell::Text("Sam".into()))],
            ],
            row_count: 2,
            truncated: false,
        }
    );
}

/// The owner can open both databases, but the question's catalog holds its
/// own alone, so a join into another of the owner's databases, or the
/// owner's people, does not compile.
#[tokio::test]
async fn a_question_reads_no_other_database_and_no_people() {
    for statement in [
        "SELECT \"Name\" FROM \"Venues\".\"Halls\"",
        "SELECT \"Name\" FROM \"Halls\" WHERE \"Name\" = 'Ballroom'",
        "SELECT name FROM people",
    ] {
        let world = world();
        sql(&world)
            .execute(
                as_user(OWNER),
                SqlRequest {
                    sql: statement.into(),
                    scope: Some(OFFSITE),
                    base_versions: HashMap::new(),
                },
            )
            .await
            .expect("the owner's own catalog reads it");
        world.lock().unwrap().soup_reads.clear();
        with_question(&world, Some(OFFSITE), statement);

        let error = sql(&world)
            .run_saved_query(as_user(OWNER), QUESTION)
            .await
            .expect_err("only Offsite is in the catalog");

        assert!(
            matches!(error, SqlError::Compile(_)),
            "{statement}: {error:?}"
        );
        assert!(world.lock().unwrap().soup_reads.is_empty(), "{statement}");
    }
}

#[tokio::test]
async fn a_question_that_writes_is_refused_without_writing() {
    for statement in [
        "UPDATE \"Guests\" SET \"Status\" = 'Going' WHERE \"Name\" = 'Sam'",
        "DELETE FROM \"Guests\" WHERE \"Name\" = 'Sam'",
        "INSERT INTO \"Guests\" (\"Name\") VALUES ('Ana')",
    ] {
        let world = world();
        with_question(&world, Some(OFFSITE), statement);

        let error = sql(&world)
            .run_saved_query(as_user(OWNER), QUESTION)
            .await
            .expect_err("a saved question only reads");

        assert!(
            matches!(error, SqlError::SavedQueryNotSelect),
            "{statement}: {error:?}"
        );
        assert!(world.lock().unwrap().applied.is_empty(), "{statement}");
    }
}

#[tokio::test]
async fn a_person_who_cannot_view_the_database_is_refused() {
    let world = world();
    with_question(&world, Some(OFFSITE), "SELECT \"Name\" FROM \"Guests\"");

    let error = sql(&world)
        .run_saved_query(as_user(STRANGER), QUESTION)
        .await
        .expect_err("the stranger holds no grant on Offsite");
    assert!(matches!(error, SqlError::NotFound), "{error:?}");

    // The creator reads their own question back, but no longer the database.
    world
        .lock()
        .unwrap()
        .grants
        .retain(|(grantee, database, _)| !(*grantee == OWNER && *database == OFFSITE));
    let error = sql(&world)
        .run_saved_query(as_user(OWNER), QUESTION)
        .await
        .expect_err("the owner lost Offsite");
    assert!(matches!(error, SqlError::NotFound), "{error:?}");
    assert!(world.lock().unwrap().soup_reads.is_empty());
}

#[tokio::test]
async fn a_question_without_a_database_is_not_found() {
    let world = world();
    with_question(&world, None, "SELECT \"Name\" FROM \"Guests\"");

    let error = sql(&world)
        .run_saved_query(as_user(OWNER), QUESTION)
        .await
        .expect_err("there is no database to run it over");
    assert!(matches!(error, SqlError::NotFound), "{error:?}");
}
