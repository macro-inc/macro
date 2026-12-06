use super::*;
use email_core::models::SenderDisplayName;
use email_core::ports::EmailUserRepo;

const IMAP: Uuid = uuid::uuid!("a1000000-0000-0000-0000-0000000000a1");
const GMAIL: Uuid = uuid::uuid!("a1000000-0000-0000-0000-0000000000a2");

/// The saved name reaches every place a send reads its From: the email
/// domain's sender, the mailbox draft copy and the inbox catalog. Gmail has none.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_saved_imap_name_reaches_drafts_sends_and_the_catalog(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at) VALUES
            ($1, 'macro|me@example.com', 'fa-me', 'me@example.net', 'IMAP', true, NOW(), NOW()),
            ($2, 'macro|me@example.com', 'fa-me', 'me@example.com', 'GMAIL', true, NOW(), NOW())
        "#,
        IMAP,
        GMAIL,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_imap_link_state (link_id, sender_name) VALUES ($1, 'Zoë, \"Z\" Ångström')",
        IMAP,
    )
    .execute(&pool)
    .await?;
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let expected = SenderDisplayName::parse("Zoë, \"Z\" Ångström")?;

    assert_eq!(repo.imap_sender_name(IMAP).await?, expected);
    assert_eq!(repo.imap_sender_name(GMAIL).await?, None);

    #[cfg(feature = "mailbox")]
    {
        use email_core::mailbox::drafts::content::DraftContentRepository;
        let sender = repo
            .sender(IMAP)
            .await
            .map_err(|_| anyhow::anyhow!("sender"))?;
        assert_eq!(sender.email, "me@example.net");
        assert_eq!(sender.name, expected);
        let sender = repo
            .sender(GMAIL)
            .await
            .map_err(|_| anyhow::anyhow!("sender"))?;
        assert_eq!(sender.name, None);
    }

    let details = repo
        .user_inbox_details(MacroUserIdStr::parse_from_str("macro|me@example.com")?)
        .await?;
    let name_of = |id| {
        details
            .iter()
            .find(|inbox| inbox.id == id)
            .map(|inbox| inbox.sender_name.clone())
    };
    assert_eq!(name_of(IMAP), Some(expected));
    assert_eq!(name_of(GMAIL), Some(None));
    Ok(())
}
