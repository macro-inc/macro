use chrono::TimeZone;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;

const ARTIFACT: &str = "0190f5a0-0000-7000-8000-000000000011";
const OTHER: &str = "0190f5a0-0000-7000-8000-000000000012";
const NOTE: &str = "0190f5a0-0000-7000-8000-000000000013";

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).unwrap()
}

async fn person(pool: &PgPool) {
    let macro_user_id = uuid::Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
        macro_user_id,
        "ava@example.com",
        format!("stripe_{macro_user_id}"),
    )
    .execute(pool)
    .await
    .unwrap();
    let user = ava();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user.as_ref(),
        "ava@example.com",
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn document(pool: &PgPool, id: &str, name: &str, file_type: &str) {
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ($1, $2, 'macro|ava@example.com', $3)"#,
        id,
        name,
        file_type,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_consent_is_granted_once_and_can_be_given_again_after_withdrawal(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    let consents = PgViewerConsents::new(pool.clone());

    assert_eq!(consents.live(ARTIFACT, &ava()).await.unwrap(), None);
    let first = consents.grant(ARTIFACT, &ava(), at(9)).await.unwrap();
    let again = consents.grant(ARTIFACT, &ava(), at(10)).await.unwrap();
    assert_eq!(first, ViewerConsent { granted_at: at(9) });
    assert_eq!(again, first);

    consents.revoke(ARTIFACT, &ava(), at(11)).await.unwrap();
    assert_eq!(consents.live(ARTIFACT, &ava()).await.unwrap(), None);
    consents.revoke(ARTIFACT, &ava(), at(11)).await.unwrap();

    let renewed = consents.grant(ARTIFACT, &ava(), at(12)).await.unwrap();
    assert_eq!(renewed.granted_at, at(12));

    let rows = sqlx::query_scalar!(
        "SELECT count(*) FROM artifact_viewer_consents WHERE document_id = $1",
        ARTIFACT
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rows, Some(2), "a withdrawn consent stays as the record");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pins_list_live_artifacts_in_pinned_order(pool: PgPool) {
    person(&pool).await;
    document(&pool, ARTIFACT, "Pipeline", "artifact").await;
    document(&pool, OTHER, "Burndown", "artifact").await;
    document(&pool, NOTE, "Notes", "md").await;
    let pins = PgRailPins::new(pool.clone());

    pins.pin(&ava(), OTHER, at(9)).await.unwrap();
    pins.pin(&ava(), ARTIFACT, at(10)).await.unwrap();
    pins.pin(&ava(), ARTIFACT, at(11)).await.unwrap();
    pins.pin(&ava(), NOTE, at(12)).await.unwrap();

    let listed = pins.list(&ava()).await.unwrap();
    assert_eq!(
        listed,
        vec![
            RailPin {
                document_id: OTHER.to_owned(),
                name: "Burndown".to_owned(),
                pinned_at: at(9),
            },
            RailPin {
                document_id: ARTIFACT.to_owned(),
                name: "Pipeline".to_owned(),
                pinned_at: at(10),
            },
        ]
    );

    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = now() WHERE id = $1"#,
        OTHER
    )
    .execute(&pool)
    .await
    .unwrap();
    pins.unpin(&ava(), NOTE).await.unwrap();
    let listed = pins.list(&ava()).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].document_id, ARTIFACT);
}
