use super::*;

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn fetch_email_settings_maps_signature_fields(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    sqlx::query!(
        r#"
        INSERT INTO email_settings (link_id, signature_on_replies_forwards, signature)
        VALUES ($1, TRUE, '<p>Regards</p>')
        "#,
        link_id
    )
    .execute(&pool)
    .await?;

    let settings = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    )
    .fetch_email_settings(link_id, "owner@example.com")
    .await?;

    assert!(settings.signature_on_replies_forwards);
    assert_eq!(settings.signature.as_deref(), Some("<p>Regards</p>"));
    assert_eq!(settings.signature_for_sender(), Some("<p>Regards</p>"));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn fetch_email_settings_picks_the_sending_alias_signature(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    sqlx::query!(
        r#"
        INSERT INTO email_settings (link_id, signature_on_replies_forwards, signature)
        VALUES ($1, FALSE, '<p>Inbox</p>')
        "#,
        link_id
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_alias_signatures (link_id, email_address, signature)
        VALUES ($1, 'sales@example.com', '<p>Sales</p>')
        "#,
        link_id
    )
    .execute(&pool)
    .await?;
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    // The provider may capitalize the alias differently from what was saved.
    let alias = repo
        .fetch_email_settings(link_id, "Sales@Example.com")
        .await?;
    assert_eq!(alias.signature_for_sender(), Some("<p>Sales</p>"));

    // An alias without its own signature sends the inbox's.
    let other = repo
        .fetch_email_settings(link_id, "billing@example.com")
        .await?;
    assert_eq!(other.sender_signature, None);
    assert_eq!(other.signature_for_sender(), Some("<p>Inbox</p>"));
    Ok(())
}
