//! An artifact's own database follows the artifact's grants.

use super::super::super::database_row_access::{get_database_row_access, get_database_rows_access};
use super::*;

/// A live artifact document whose own database is `database_id`, with a row
/// in that database's first table; returns the document and the row.
async fn insert_artifact_over(pool: &PgPool, database_id: Uuid) -> (String, Uuid) {
    let document_id = Uuid::now_v7().to_string();
    let table_id = Uuid::now_v7();
    let row_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, 'Board', $2, 'artifact')"#,
        document_id,
        OWNER,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO artifacts (document_id, database_id) VALUES ($1, $2)",
        document_id,
        database_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO database_tables (id, database_id, name, position) VALUES ($1, $2, 'Items', 'a0')",
        table_id,
        database_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO database_rows (id, table_id, position) VALUES ($1, $2, 'a0')",
        row_id,
        table_id,
    )
    .execute(pool)
    .await
    .unwrap();
    (document_id, row_id)
}

/// Grant `level` on the artifact document to `source_id`.
async fn grant_artifact(
    pool: &PgPool,
    document_id: &str,
    source_id: &str,
    source_type: &str,
    level: &str,
) {
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1::text::uuid, 'document', $2, ($3::text)::entity_access_source_type, ($4::text)::"AccessLevel")
        "#,
        document_id,
        source_id,
        source_type,
        level,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn member_sources(pool: &PgPool) -> SourceIds {
    let member = MacroUserIdStr::try_from(MEMBER.to_string()).unwrap();
    get_user_source_ids(pool, Some(&member)).await.unwrap()
}

/// What the member reaches on the database and its row, by every query that
/// answers it.
async fn member_access(
    pool: &PgPool,
    database_id: Uuid,
    row_id: Uuid,
) -> (
    Option<AccessLevel>,
    Vec<(Uuid, AccessLevel)>,
    Option<AccessLevel>,
    Option<AccessLevel>,
) {
    let member = member_sources(pool).await;
    let single = get_database_access(pool, &database_id, &member)
        .await
        .unwrap();
    let batch = get_databases_access(pool, &[database_id], &member)
        .await
        .unwrap();
    assert_eq!(batch.get(&database_id).copied(), single);
    (
        single,
        list_database_access(pool, &member).await.unwrap(),
        get_database_row_access(pool, &row_id, &member)
            .await
            .unwrap(),
        get_database_rows_access(pool, &[row_id], &member)
            .await
            .unwrap()
            .get(&row_id)
            .copied(),
    )
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn each_artifact_level_reaches_its_database_at_its_mapped_level(pool: PgPool) {
    for (artifact_level, database_level) in [
        ("view", AccessLevel::View),
        ("comment", AccessLevel::View),
        ("edit", AccessLevel::Edit),
        ("owner", AccessLevel::Edit),
    ] {
        let database_id = insert_database(&pool).await;
        let (document_id, row_id) = insert_artifact_over(&pool, database_id).await;
        grant_artifact(&pool, &document_id, MEMBER, "user", artifact_level).await;

        let (single, listed, row, rows) = member_access(&pool, database_id, row_id).await;
        assert_eq!(single, Some(database_level), "{artifact_level}");
        assert!(
            listed.contains(&(database_id, database_level)),
            "{artifact_level}: {listed:?}"
        );
        assert_eq!(row, Some(database_level), "{artifact_level}");
        assert_eq!(rows, Some(database_level), "{artifact_level}");
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn a_team_grant_on_an_artifact_reaches_its_members(pool: PgPool) {
    let database_id = insert_database(&pool).await;
    let (document_id, row_id) = insert_artifact_over(&pool, database_id).await;
    grant_artifact(&pool, &document_id, MEMBER_TEAM, "team", "comment").await;
    grant_artifact(&pool, &document_id, MEMBER, "user", "view").await;

    assert_eq!(
        member_access(&pool, database_id, row_id).await,
        (
            Some(AccessLevel::View),
            vec![(database_id, AccessLevel::View)],
            Some(AccessLevel::View),
            Some(AccessLevel::View),
        )
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn a_trashed_artifact_grants_nothing_on_its_database(pool: PgPool) {
    let database_id = insert_database(&pool).await;
    let (document_id, row_id) = insert_artifact_over(&pool, database_id).await;
    grant_artifact(&pool, &document_id, MEMBER, "user", "edit").await;
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        document_id
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        member_access(&pool, database_id, row_id).await,
        (None, Vec::new(), None, None)
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn an_artifact_link_share_grants_nothing_on_its_database(pool: PgPool) {
    let database_id = insert_database(&pool).await;
    let (document_id, row_id) = insert_artifact_over(&pool, database_id).await;
    for link_share in ["PUBLIC", "TEAM"] {
        sqlx::query!(
            r#"
            WITH share AS (
                INSERT INTO "SharePermission" ("linkShare", "linkShareAccessLevel")
                VALUES ($2, 'edit')
                RETURNING id
            )
            INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId")
            SELECT $1, id FROM share
            "#,
            document_id,
            link_share,
        )
        .execute(&pool)
        .await
        .unwrap();

        assert_eq!(
            member_access(&pool, database_id, row_id).await,
            (None, Vec::new(), None, None),
            "{link_share}"
        );
        sqlx::query!(
            r#"DELETE FROM "DocumentPermission" WHERE "documentId" = $1"#,
            document_id
        )
        .execute(&pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn an_artifact_grants_nothing_on_another_database(pool: PgPool) {
    let database_id = insert_database(&pool).await;
    let other = insert_database(&pool).await;
    let (document_id, _) = insert_artifact_over(&pool, other).await;
    grant_artifact(&pool, &document_id, MEMBER, "user", "owner").await;

    let member = member_sources(&pool).await;
    assert_eq!(
        get_database_access(&pool, &database_id, &member)
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        list_database_access(&pool, &member).await.unwrap(),
        vec![(other, AccessLevel::Edit)]
    );
}

#[cfg(feature = "explain_binary")]
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn explain_names_the_artifact_and_its_highest_level(pool: PgPool) {
    let database_id = insert_database(&pool).await;
    let (document_id, _) = insert_artifact_over(&pool, database_id).await;
    grant_artifact(&pool, &document_id, MEMBER, "user", "view").await;
    grant_artifact(&pool, &document_id, MEMBER_TEAM, "team", "edit").await;

    let member = member_sources(&pool).await;
    assert_eq!(
        explain_database_access(&pool, &database_id, &member)
            .await
            .unwrap(),
        vec![AccessGrant::ViaArtifact {
            document_id,
            access_level: AccessLevel::Edit,
        }]
    );
}
