use super::*;
use email_core::{models::EmailBackfillStatus, ports::EmailUserRepo};

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn test_link_by_fusionauth_and_macro_id_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let macro_id = MacroUserIdStr::parse_from_str("macro|user1@test.com")?;
    let link = repo
        .link_by_fusionauth_and_macro_id("fa-user-1", macro_id, UserProvider::Gmail)
        .await?;

    assert!(link.is_some(), "Link should exist");
    let link = link.unwrap();
    assert_eq!(
        link.id,
        Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?
    );
    assert_eq!(link.fusionauth_user_id, "fa-user-1");
    assert_eq!(link.provider, UserProvider::Gmail);
    assert!(link.is_sync_active);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn test_link_by_fusionauth_and_macro_id_wrong_fusionauth(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let macro_id = MacroUserIdStr::parse_from_str("macro|user1@test.com")?;
    let link = repo
        .link_by_fusionauth_and_macro_id("nonexistent-fa-user", macro_id, UserProvider::Gmail)
        .await?;

    assert!(
        link.is_none(),
        "Wrong fusionauth_user_id should return None"
    );

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn test_link_by_fusionauth_and_macro_id_wrong_macro_id(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let macro_id = MacroUserIdStr::parse_from_str("macro|other@test.com")?;
    let link = repo
        .link_by_fusionauth_and_macro_id("fa-user-1", macro_id, UserProvider::Gmail)
        .await?;

    assert!(link.is_none(), "Wrong macro_id should return None");

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn test_inboxes_for_macro_id_includes_own_and_delegated(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // macro_user_links FK-references "User" (which FK-references macro_user), so
    // the delegating and delegated accounts must exist as real users.
    sqlx::query(
        r#"
        INSERT INTO "macro_user" (id, username, email, stripe_customer_id) VALUES
            ('c1000000-0000-0000-0000-000000000001', 'alice', 'alice@test.com', 'stripe_alice'),
            ('c2000000-0000-0000-0000-000000000002', 'shared', 'shared@test.com', 'stripe_shared')
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO "User" (id, email, name, macro_user_id) VALUES
            ('macro|alice@test.com', 'alice@test.com', 'Alice', 'c1000000-0000-0000-0000-000000000001'),
            ('macro|shared@test.com', 'shared@test.com', 'Shared Inbox', 'c2000000-0000-0000-0000-000000000002')
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at) VALUES
            ('a1000000-0000-0000-0000-000000000001'::uuid, 'macro|alice@test.com', 'fa-alice', 'alice@test.com', 'GMAIL', true, NOW() - INTERVAL '2 hours', NOW()),
            ('a2000000-0000-0000-0000-000000000002'::uuid, 'macro|alice@test.com', 'fa-alice', 'alice.work@test.com', 'GMAIL', true, NOW() - INTERVAL '1 hour', NOW()),
            ('5e000000-0000-0000-0000-000000000003'::uuid, 'macro|shared@test.com', 'fa-shared', 'shared@test.com', 'GMAIL', true, NOW(), NOW()),
            ('5f000000-0000-0000-0000-000000000005'::uuid, 'macro|shared@test.com', 'fa-shared', 'shared.other@test.com', 'GMAIL', true, NOW(), NOW()),
            ('b0000000-0000-0000-0000-000000000004'::uuid, 'macro|bob@test.com', 'fa-bob', 'bob@test.com', 'GMAIL', true, NOW(), NOW())
        "#,
    )
    .execute(&pool)
    .await?;

    // alice is the primary; only shared@'s first inbox is delegated to her.
    // bob is unrelated.
    sqlx::query(
        r#"
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES
            ('macro|alice@test.com', 'macro|shared@test.com', '5e000000-0000-0000-0000-000000000003'::uuid)
        "#,
    )
    .execute(&pool)
    .await?;

    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let macro_id = MacroUserIdStr::parse_from_str("macro|alice@test.com")?;
    let links = repo.inboxes_for_macro_id(macro_id.clone()).await?;

    let emails: std::collections::HashSet<&str> =
        links.iter().map(|l| l.email_address.0.as_ref()).collect();

    assert_eq!(
        links.len(),
        3,
        "alice's two own inboxes plus the one delegated inbox"
    );
    assert!(emails.contains("alice@test.com"));
    assert!(emails.contains("alice.work@test.com"));
    assert!(
        emails.contains("shared@test.com"),
        "delegated inbox must be included"
    );
    assert!(
        !emails.contains("shared.other@test.com"),
        "child's inbox outside the link-scoped grant must be excluded"
    );
    assert!(
        !emails.contains("bob@test.com"),
        "unrelated inbox must be excluded"
    );

    let detailed_emails = repo
        .user_inbox_details(macro_id.clone())
        .await?
        .into_iter()
        .map(|inbox| inbox.email_address.0.as_ref().to_owned())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(
        detailed_emails,
        emails.into_iter().map(str::to_owned).collect(),
        "enriched inbox details must preserve owned and delegated scoping"
    );

    // Asked about some ids, it keeps those in the same set, without listing it.
    let own = Uuid::parse_str("a1000000-0000-0000-0000-000000000001")?;
    let delegated = Uuid::parse_str("5e000000-0000-0000-0000-000000000003")?;
    let asked = [
        own,
        delegated,
        Uuid::parse_str("5f000000-0000-0000-0000-000000000005")?, // the child's, not delegated
        Uuid::parse_str("b0000000-0000-0000-0000-000000000004")?, // unrelated
        Uuid::parse_str("d0000000-0000-0000-0000-00000000000d")?, // no such inbox
    ];
    let among: std::collections::HashSet<Uuid> = repo
        .inbox_ids_among(macro_id.clone(), &asked)
        .await?
        .into_iter()
        .collect();
    assert_eq!(among, [own, delegated].into_iter().collect());
    assert!(repo.inbox_ids_among(macro_id, &[]).await?.is_empty());

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn user_inbox_details_maps_enriched_owned_inbox(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    sqlx::query!(
        r#"
        UPDATE email_links
        SET needs_reauth = TRUE
        WHERE id = $1
        "#,
        link_id
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_settings (link_id, signature_on_replies_forwards, signature)
        VALUES ($1, TRUE, '<p>Regards</p>')
        "#,
        link_id
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_backfill_jobs (id, link_id, fusionauth_user_id, status)
        VALUES ($1, $2, 'fa-user-1', 'InProgress')
        "#,
        Uuid::from_u128(901),
        link_id
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"
        INSERT INTO email_contacts (id, link_id, email_address, sfs_photo_url)
        VALUES ($1, $2, 'USER1@test.com', 'https://example.com/inbox.png')
        "#,
        Uuid::from_u128(902),
        link_id
    )
    .execute(&pool)
    .await?;

    let source_ids = std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
        pool.clone(),
    ));
    let details = EmailPgRepo::new(pool, source_ids)
        .user_inbox_details(MacroUserIdStr::parse_from_str("macro|user1@test.com")?)
        .await?;

    assert_eq!(details.len(), 1);
    let inbox = &details[0];
    assert_eq!(inbox.id, link_id);
    assert_eq!(inbox.email_address.0.as_ref(), "user1@test.com");
    assert_eq!(inbox.provider, UserProvider::Gmail);
    assert!(inbox.is_sync_active);
    assert!(inbox.needs_reauth);
    assert!(inbox.is_primary);
    assert_eq!(
        inbox.latest_backfill_status,
        Some(EmailBackfillStatus::InProgress)
    );
    assert!(inbox.settings.signature_on_replies_forwards);
    assert_eq!(inbox.settings.signature.as_deref(), Some("<p>Regards</p>"));
    assert_eq!(
        inbox.photo_url.as_deref(),
        Some("https://example.com/inbox.png")
    );
    assert!(inbox.needs_calendar_permission);
    assert!(!inbox.calendar_disabled);
    assert!(!inbox.has_calendar_data);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn user_inbox_details_reports_removal_from_disconnect_until_deletion(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::models::{EmailSyncStatus, UserEmailLink};

    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let owner = sqlx::query_scalar!("SELECT macro_id FROM email_links WHERE id = $1", link_id)
        .fetch_one(&pool)
        .await?;
    let owner = MacroUserIdStr::parse_from_str(&owner)?.into_owned();
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let status = |details: Vec<EmailInboxDetails>| {
        let inbox = details.into_iter().next().expect("the owner's inbox");
        UserEmailLink::from_details(inbox, false).sync_status
    };

    assert_ne!(
        status(repo.user_inbox_details(owner.clone()).await?),
        EmailSyncStatus::Removing
    );

    sqlx::query!(
        "UPDATE email_links SET disconnect_requested_at = now(), is_sync_active = FALSE WHERE id = $1",
        link_id
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        status(repo.user_inbox_details(owner.clone()).await?),
        EmailSyncStatus::Removing
    );

    sqlx::query!(
        "UPDATE email_links SET disconnect_requested_at = NULL, deleting_at = now() WHERE id = $1",
        link_id
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        status(repo.user_inbox_details(owner).await?),
        EmailSyncStatus::Removing
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn user_usable_inboxes_excludes_removing_inboxes_while_keeping_active_owned_and_delegated(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let owner_uid = Uuid::now_v7();
    let delegate_uid = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO "macro_user" (id, username, email, stripe_customer_id) VALUES
            ($1, 'usable_owner', 'usable-owner@example.com', 'stripe_usable_owner'),
            ($2, 'usable_delegate', 'usable-delegate@example.com', 'stripe_usable_delegate')
        "#,
    )
    .bind(owner_uid)
    .bind(delegate_uid)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO "User" (id, email, name, macro_user_id) VALUES
            ('macro|usable-owner@example.com', 'usable-owner@example.com', 'Usable Owner', $1),
            ('macro|usable-delegate@example.com', 'usable-delegate@example.com', 'Usable Delegate', $2)
        "#,
    )
    .bind(owner_uid)
    .bind(delegate_uid)
    .execute(&pool)
    .await?;

    let owner = MacroUserIdStr::try_from_email("usable-owner@example.com")?;
    let owned_id = Uuid::now_v7();
    let delegated_id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
        VALUES
            ($1, 'macro|usable-owner@example.com', 'auth-owner', 'usable-owner@example.com', 'GMAIL', TRUE),
            ($2, 'macro|usable-delegate@example.com', 'auth-delegate', 'usable-delegate@example.com', 'GMAIL', TRUE)
        "#,
    )
    .bind(owned_id)
    .bind(delegated_id)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
        VALUES ('macro|usable-owner@example.com', 'macro|usable-delegate@example.com', $1)
        "#,
    )
    .bind(delegated_id)
    .execute(&pool)
    .await?;

    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let ids = |links: Vec<email_core::models::Link>| -> Vec<Uuid> {
        let mut out: Vec<Uuid> = links.into_iter().map(|link| link.id).collect();
        out.sort();
        out
    };
    let mut both = vec![owned_id, delegated_id];
    both.sort();
    assert_eq!(ids(repo.user_usable_inboxes(owner.clone()).await?), both);

    sqlx::query("UPDATE email_links SET disconnect_requested_at = now() WHERE id = $1")
        .bind(owned_id)
        .execute(&pool)
        .await?;
    assert_eq!(
        ids(repo.user_usable_inboxes(owner.clone()).await?),
        vec![delegated_id]
    );

    sqlx::query(
        "UPDATE email_links SET disconnect_requested_at = NULL, deleting_at = now() WHERE id = $1",
    )
    .bind(owned_id)
    .execute(&pool)
    .await?;
    assert_eq!(
        ids(repo.user_usable_inboxes(owner.clone()).await?),
        vec![delegated_id]
    );

    sqlx::query("UPDATE email_links SET deleting_at = now() WHERE id = $1")
        .bind(delegated_id)
        .execute(&pool)
        .await?;
    assert!(repo.user_usable_inboxes(owner).await?.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn user_inbox_details_reports_a_disabled_calendar_as_needing_permission(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link_id = Uuid::parse_str("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")?;
    let scopes = calendar_events_core::models::GOOGLE_CALENDAR_SCOPES.map(str::to_owned);
    sqlx::query!(
        r#"
        INSERT INTO email_link_google_scopes (link_id, granted_scopes, calendar_disabled_at)
        VALUES ($1, $2, now())
        "#,
        link_id,
        &scopes,
    )
    .execute(&pool)
    .await?;

    let source_ids = std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
        pool.clone(),
    ));
    let details = EmailPgRepo::new(pool, source_ids)
        .user_inbox_details(MacroUserIdStr::parse_from_str("macro|user1@test.com")?)
        .await?;

    let inbox = &details[0];
    assert!(inbox.needs_calendar_permission);
    assert!(inbox.calendar_disabled);
    assert!(!inbox.has_calendar_data);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn test_link_by_fusionauth_email_provider_found(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link = repo
        .link_by_fusionauth_email_provider("fa-user-1", "user1@test.com", UserProvider::Gmail)
        .await?;

    assert!(link.is_some(), "Link should exist for the fixture row");
    let link = link.unwrap();
    assert_eq!(link.fusionauth_user_id, "fa-user-1");
    assert_eq!(link.email_address.0.as_ref(), "user1@test.com");
    assert_eq!(link.provider, UserProvider::Gmail);

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn test_link_by_fusionauth_email_provider_wrong_email(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link = repo
        .link_by_fusionauth_email_provider("fa-user-1", "unknown@test.com", UserProvider::Gmail)
        .await?;

    assert!(link.is_none(), "Wrong email should return None");

    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_message"))
)]
async fn test_link_by_fusionauth_email_provider_wrong_fusionauth(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );

    let link = repo
        .link_by_fusionauth_email_provider(
            "nonexistent-fa-user",
            "user1@test.com",
            UserProvider::Gmail,
        )
        .await?;

    assert!(
        link.is_none(),
        "Wrong fusionauth_user_id should return None"
    );

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn test_owned_link_for_thread_resolves_own_and_delegated(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // macro_user_links FK-references "User" (which FK-references macro_user).
    sqlx::query(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES
            ('d1000000-0000-0000-0000-000000000001'::uuid, 'child', 'child@test.com', 'stripe_child'),
            ('d2000000-0000-0000-0000-000000000002'::uuid, 'primary', 'primary@test.com', 'stripe_primary'),
            ('d3000000-0000-0000-0000-000000000003'::uuid, 'stranger', 'stranger@test.com', 'stripe_stranger')
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO "User" (id, email, macro_user_id) VALUES
            ('macro|child@test.com', 'child@test.com', 'd1000000-0000-0000-0000-000000000001'::uuid),
            ('macro|primary@test.com', 'primary@test.com', 'd2000000-0000-0000-0000-000000000002'::uuid),
            ('macro|stranger@test.com', 'stranger@test.com', 'd3000000-0000-0000-0000-000000000003'::uuid)
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at) VALUES
            ('c0000000-0000-0000-0000-000000000001'::uuid, 'macro|child@test.com', 'fa-child', 'child@test.com', 'GMAIL', true, NOW(), NOW())
        "#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"INSERT INTO email_threads (id, link_id)
           VALUES ('c0000000-0000-0000-0000-0000000000ff'::uuid, 'c0000000-0000-0000-0000-000000000001'::uuid)"#,
    )
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
           VALUES ('macro|primary@test.com', 'macro|child@test.com', 'c0000000-0000-0000-0000-000000000001'::uuid)"#,
    )
    .execute(&pool)
    .await?;

    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(pool)),
    );
    let thread_id = Uuid::parse_str("c0000000-0000-0000-0000-0000000000ff")?;
    let link_id = Uuid::parse_str("c0000000-0000-0000-0000-000000000001")?;

    // delegate resolves the shared inbox
    let delegated = repo
        .owned_link_for_thread(
            thread_id,
            MacroUserIdStr::parse_from_str("macro|primary@test.com")?,
        )
        .await?;
    assert_eq!(delegated.map(|l| l.id), Some(link_id));

    // owner resolves their own inbox
    let owned = repo
        .owned_link_for_thread(
            thread_id,
            MacroUserIdStr::parse_from_str("macro|child@test.com")?,
        )
        .await?;
    assert_eq!(owned.map(|l| l.id), Some(link_id));

    // an unrelated but real user resolves nothing
    let none = repo
        .owned_link_for_thread(
            thread_id,
            MacroUserIdStr::parse_from_str("macro|stranger@test.com")?,
        )
        .await?;
    assert!(none.is_none());

    Ok(())
}
