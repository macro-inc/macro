use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;

mod gallery;
mod previews;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";
const OTHER_DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000002";
const OWNER: &str = "macro|ava@example.com";
const TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0190f5a0_0000_7000_8000_0000000000f1);
const OTHER_TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x0190f5a0_0000_7000_8000_0000000000f2);

async fn artifact_document(pool: &PgPool, document_id: &str) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, 'Pipeline', $2, 'artifact')"#,
        document_id,
        OWNER,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn database(pool: &PgPool) -> uuid::Uuid {
    let id = uuid::Uuid::now_v7();
    sqlx::query!("INSERT INTO databases (id) VALUES ($1)", id)
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn user(pool: &PgPool, name: &str) -> String {
    let macro_user_id = uuid::Uuid::now_v7();
    let email = format!("{name}@example.com");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2)",
        macro_user_id,
        name,
        email,
    )
    .execute(pool)
    .await
    .unwrap();
    let user_id = format!("macro|{email}");
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user_id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    user_id
}

/// The owner in `TEAM`, and `OTHER_TEAM`, which another person owns.
async fn owner_in_team(pool: &PgPool) {
    let owner = user(pool, "ava").await;
    let other = user(pool, "ben").await;
    for (team, team_owner) in [(TEAM, &owner), (OTHER_TEAM, &other)] {
        sqlx::query!(
            "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
            team,
            team_owner,
        )
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'owner')",
        OWNER,
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn make_link_public(pool: &PgPool, document_id: &str) {
    let share_permission_id = uuid::Uuid::now_v7().to_string();
    sqlx::query!(
        r#"INSERT INTO "SharePermission" (id, "linkShare", "linkShareAccessLevel") VALUES ($1, 'PUBLIC', 'view')"#,
        share_permission_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId") VALUES ($1, $2)"#,
        document_id,
        share_permission_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_artifact_keeps_the_first_database_attached_to_it(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    artifact_document(&pool, DOCUMENT).await;
    artifact_document(&pool, OTHER_DOCUMENT).await;
    let first = database(&pool).await;
    let second = database(&pool).await;

    records.insert(DOCUMENT, None).await.unwrap();
    records.insert(DOCUMENT, None).await.unwrap();
    assert_eq!(records.database(DOCUMENT).await.unwrap(), None);

    assert_eq!(
        records.attach_database(DOCUMENT, first).await.unwrap(),
        Attached::Now
    );
    assert_eq!(
        records.attach_database(DOCUMENT, second).await.unwrap(),
        Attached::Already(first)
    );
    assert_eq!(records.database(DOCUMENT).await.unwrap(), Some(first));

    // The other artifact has no row yet: attaching makes one, but never
    // with a database another artifact keeps.
    assert_eq!(
        records
            .attach_database(OTHER_DOCUMENT, first)
            .await
            .unwrap(),
        Attached::ToAnother
    );
    assert_eq!(
        records
            .attach_database(OTHER_DOCUMENT, second)
            .await
            .unwrap(),
        Attached::Now
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_public_link_serves_only_while_the_owners_team_allows_it(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    owner_in_team(&pool).await;
    artifact_document(&pool, DOCUMENT).await;

    let private = records.public_link(DOCUMENT).await.unwrap().unwrap();
    assert!(!private.link_is_public && !private.team_allows);

    make_link_public(&pool, DOCUMENT).await;
    let refused = records.public_link(DOCUMENT).await.unwrap().unwrap();
    assert!(refused.link_is_public && !refused.serves());

    records
        .set_team_settings(
            TEAM,
            TeamArtifactSettings {
                public_links_enabled: true,
            },
        )
        .await
        .unwrap();
    assert!(
        records
            .public_link(DOCUMENT)
            .await
            .unwrap()
            .unwrap()
            .serves()
    );

    records
        .set_team_settings(
            TEAM,
            TeamArtifactSettings {
                public_links_enabled: false,
            },
        )
        .await
        .unwrap();
    assert!(
        !records
            .public_link(DOCUMENT)
            .await
            .unwrap()
            .unwrap()
            .serves()
    );
    assert!(
        records
            .public_link("0190f5a0-0000-7000-8000-0000000000ff")
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_without_settings_has_public_links_off(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    owner_in_team(&pool).await;
    assert_eq!(
        records.team_settings(TEAM).await.unwrap(),
        TeamArtifactSettings::default()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reports_wait_for_the_owners_team_until_resolved(pool: PgPool) {
    let records = PgArtifactRecords::new(pool.clone());
    owner_in_team(&pool).await;
    artifact_document(&pool, DOCUMENT).await;

    assert!(records.owned_in_team(DOCUMENT, TEAM).await.unwrap());
    assert!(!records.owned_in_team(DOCUMENT, OTHER_TEAM).await.unwrap());
    let member = MacroUserIdStr::try_from(OWNER.to_owned()).unwrap();
    let outsider = MacroUserIdStr::try_from("macro|ben@example.com".to_owned()).unwrap();
    assert!(records.in_owner_team(DOCUMENT, &member).await.unwrap());
    assert!(!records.in_owner_team(DOCUMENT, &outsider).await.unwrap());

    let report = NewReport {
        id: uuid::Uuid::now_v7(),
        document_id: DOCUMENT.to_owned(),
        version: 3,
        reason: "It asks for a password".to_owned(),
    };
    records.insert_report(&report).await.unwrap();

    let open = records.open_reports(TEAM).await.unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].id, report.id);
    assert_eq!(open[0].name, "Pipeline");
    assert_eq!(open[0].version, 3);
    assert!(records.open_reports(OTHER_TEAM).await.unwrap().is_empty());

    assert_eq!(records.resolve_reports(DOCUMENT, OWNER).await.unwrap(), 1);
    assert_eq!(records.resolve_reports(DOCUMENT, OWNER).await.unwrap(), 0);
    assert!(records.open_reports(TEAM).await.unwrap().is_empty());
}
