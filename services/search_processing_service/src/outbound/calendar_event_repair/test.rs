use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn lookup_returns_only_events_still_present_in_calendar_events(pool: PgPool) {
    let link_id = Uuid::now_v7();
    let present = Uuid::now_v7();
    let gone = Uuid::now_v7();
    let owner_id = "macro|owner@example.com";

    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
        VALUES ($1, $2, $3, 'owner@example.com', 'GMAIL', true)
        "#,
        link_id,
        owner_id,
        link_id.to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"
        INSERT INTO calendar_events (
            id, owner_id, source_link_id, ical_uid, title, canonical_source_kind, starts_at, ends_at
        )
        VALUES (
            $1, $2, $3, 'present@example.com', 'Still Here', 'google',
            timestamptz '2026-12-10 10:00:00Z', timestamptz '2026-12-10 11:00:00Z'
        )
        "#,
        present,
        owner_id,
        link_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let rows = PgCalendarEventRows::new(pool);
    assert!(rows.existing_events(&[]).await.unwrap().is_empty());
    assert_eq!(
        rows.existing_events(&[present, gone]).await.unwrap(),
        HashSet::from([present])
    );
}
