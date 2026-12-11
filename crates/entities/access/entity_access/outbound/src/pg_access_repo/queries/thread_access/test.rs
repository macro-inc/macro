mod batch;
mod thread_exclusions;

#[allow(unused_imports)]
use super::*;
use email_types::sign_in_email::SIGN_IN_SENDERS;
use entity_access_core::models::AccessLevel;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|owner@corp.test";
const REQUESTER: &str = "macro|requester@corp.test";
const OTHER: &str = "macro|other@corp.test";

fn user(s: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(s.to_string()).unwrap()
}

/// Runs `get_thread_access` as `REQUESTER` (authenticated, so the unauthenticated
/// share-only branch is skipped).
async fn access_as_requester(pool: &PgPool, thread_id: &Uuid) -> Option<AccessLevel> {
    let requester = user(REQUESTER);
    let source_ids = SourceIds(vec![REQUESTER.to_string()]);
    get_thread_access(pool, thread_id, &source_ids, Some(&*requester))
        .await
        .unwrap()
}

async fn access_as_requester_on_team(
    pool: &PgPool,
    thread_id: &Uuid,
    team_id: Uuid,
) -> Option<AccessLevel> {
    let requester = user(REQUESTER);
    let source_ids = SourceIds(vec![REQUESTER.to_string(), team_id.to_string()]);
    get_thread_access(pool, thread_id, &source_ids, Some(&*requester))
        .await
        .unwrap()
}

// ---------------------------------------------------------------------------
// Fixture helpers
// ---------------------------------------------------------------------------

/// macro_user + "User" rows so team / team_user FKs resolve.
async fn insert_user(pool: &PgPool, user_id: &str, email: &str) {
    let macro_uuid = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id)
           VALUES ($1, $2, $3, $4)"#,
        macro_uuid,
        user_id,
        email,
        user_id,
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user_id,
        email,
        macro_uuid,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A team row only (no CRM settings). `owner_user_id` must already exist in "User".
async fn insert_team_row(pool: &PgPool, team_id: Uuid, owner_user_id: &str) {
    sqlx::query!(
        r#"INSERT INTO team (id, name, owner_id) VALUES ($1, 'Test Team', $2)"#,
        team_id,
        owner_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_crm_settings(pool: &PgPool, team_id: Uuid, crm_enabled: bool) {
    sqlx::query!(
        r#"INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, $2)"#,
        team_id,
        crm_enabled,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A team plus its CRM settings row.
async fn insert_team(pool: &PgPool, team_id: Uuid, owner_user_id: &str, crm_enabled: bool) {
    insert_team_row(pool, team_id, owner_user_id).await;
    insert_crm_settings(pool, team_id, crm_enabled).await;
}

async fn add_team_member(pool: &PgPool, team_id: Uuid, user_id: &str) {
    add_team_user(pool, team_id, user_id, "member").await;
}

/// `role` must be one of `'member' | 'admin' | 'owner'`.
async fn add_team_user(pool: &PgPool, team_id: Uuid, user_id: &str, role: &str) {
    sqlx::query!(
        r#"INSERT INTO team_user (user_id, team_id, team_role)
           VALUES ($1, $2, $3::text::team_role)"#,
        user_id,
        team_id,
        role,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_entity_access(pool: &PgPool, thread_id: Uuid, source_id: &str, level: AccessLevel) {
    let level_str = level.to_string();
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'email_thread', $2, 'user', $3::text::"AccessLevel")"#,
        thread_id,
        source_id,
        level_str,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_thread_share_permission(
    pool: &PgPool,
    thread_id: Uuid,
    owner_user_id: &str,
    link_share: Option<&str>,
    access_level: Option<AccessLevel>,
) {
    let share_permission_id = Uuid::new_v4().to_string();
    let access_level = access_level.map(|level| level.to_string());

    sqlx::query!(
        r#"INSERT INTO "SharePermission" (id, "linkShare", "linkShareAccessLevel")
           VALUES ($1, $2, $3::text::"AccessLevel")"#,
        share_permission_id,
        link_share,
        access_level,
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"INSERT INTO "EmailThreadPermission" ("threadId", "sharePermissionId", "userId")
           VALUES ($1, $2, $3)"#,
        thread_id.to_string(),
        share_permission_id,
        owner_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The mailbox's contact for `email`, created on first use.
async fn insert_email_contact(pool: &PgPool, link_id: Uuid, email: &str) -> Uuid {
    sqlx::query_scalar!(
        r#"INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)
           ON CONFLICT (link_id, email_address) DO UPDATE SET email_address = EXCLUDED.email_address
           RETURNING id"#,
        Uuid::new_v4(),
        link_id,
        email,
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn create_primary_link(pool: &PgPool, owner_macro_id: &str) -> Uuid {
    let existing = sqlx::query_scalar!(
        "SELECT id FROM email_links WHERE macro_id = $1 AND is_primary LIMIT 1",
        owner_macro_id
    )
    .fetch_optional(pool)
    .await
    .unwrap();
    let link_id = existing.unwrap_or_else(Uuid::new_v4);

    if existing.is_none() {
        sqlx::query!(
            r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, $3, 'GMAIL')"#,
            link_id,
            owner_macro_id,
            owner_macro_id.strip_prefix("macro|").unwrap(),
        )
        .execute(pool)
        .await
        .unwrap();
    }
    link_id
}

async fn consent_to_email(pool: &PgPool, team_id: Uuid, owner_macro_id: &str) {
    let link_id = create_primary_link(pool, owner_macro_id).await;
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, link_id, enabled) VALUES ($1, $2, $3, TRUE)",
        team_id,
        owner_macro_id,
        link_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// An empty link + thread owned by `owner_macro_id`. Returns `(link_id, thread_id)`.
/// Creating a mailbox or thread never supplies CRM consent.
async fn create_link_and_thread(pool: &PgPool, owner_macro_id: &str) -> (Uuid, Uuid) {
    let link_id = create_primary_link(pool, owner_macro_id).await;
    let thread_id = Uuid::new_v4();

    sqlx::query!(
        r#"INSERT INTO email_threads (id, link_id) VALUES ($1, $2)"#,
        thread_id,
        link_id,
    )
    .execute(pool)
    .await
    .unwrap();

    (link_id, thread_id)
}

/// Adds one message to a thread: `from_email` as sender and each
/// `(email, "TO"|"CC"|"BCC")` as a recipient. Contacts are created under `link_id`.
async fn add_message(
    pool: &PgPool,
    link_id: Uuid,
    thread_id: Uuid,
    from_email: &str,
    recipients: &[(&str, &str)],
) {
    let message_id = Uuid::new_v4();
    let from_contact = insert_email_contact(pool, link_id, from_email).await;

    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id)
           VALUES ($1, $2, $3, $4)"#,
        message_id,
        thread_id,
        link_id,
        from_contact,
    )
    .execute(pool)
    .await
    .unwrap();

    for (email, rtype) in recipients {
        let contact_id = insert_email_contact(pool, link_id, email).await;
        sqlx::query!(
            r#"INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
               VALUES ($1, $2, $3::text::email_recipient_type)"#,
            message_id,
            contact_id,
            rtype,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

/// An unsent draft from OWNER's address to `to_email`.
async fn add_draft(pool: &PgPool, link_id: Uuid, thread_id: Uuid, to_email: &str) {
    let message_id = Uuid::new_v4();
    let from_contact = insert_email_contact(pool, link_id, "owner@corp.test").await;
    let to_contact = insert_email_contact(pool, link_id, to_email).await;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, is_draft)
           VALUES ($1, $2, $3, $4, TRUE)"#,
        message_id,
        thread_id,
        link_id,
        from_contact,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
           VALUES ($1, $2, 'TO')"#,
        message_id,
        to_contact,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Convenience: link + thread + a single message. Returns thread id.
async fn create_thread(
    pool: &PgPool,
    owner_macro_id: &str,
    from_email: &str,
    recipients: &[(&str, &str)],
) -> Uuid {
    let (link_id, thread_id) = create_link_and_thread(pool, owner_macro_id).await;
    add_message(pool, link_id, thread_id, from_email, recipients).await;
    thread_id
}

async fn insert_crm_company(pool: &PgPool, team_id: Uuid, email_sync: bool, hidden: bool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO crm_companies (id, team_id, email_sync, hidden, first_interaction, last_interaction)
           VALUES ($1, $2, $3, $4, now(), now())"#,
        id,
        team_id,
        email_sync,
        hidden,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

/// `email` must be lowercase — the query matches `crm_contacts.email` against the
/// lowercased participant address (emails are stored lowercased in prod).
async fn insert_crm_contact(pool: &PgPool, company_id: Uuid, email: &str, hidden: bool) {
    sqlx::query!(
        r#"INSERT INTO crm_contacts (company_id, email, hidden, first_interaction, last_interaction)
           VALUES ($1, $2, $3, now(), now())"#,
        company_id,
        email,
        hidden,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A contact on `team_id` with no company, as email sync files a personal
/// address. `email` must be lowercase.
async fn insert_companyless_contact(pool: &PgPool, team_id: Uuid, email: &str, hidden: bool) {
    sqlx::query!(
        r#"INSERT INTO crm_contacts (team_id, email, hidden, first_interaction, last_interaction)
           VALUES ($1, $2, $3, now(), now())"#,
        team_id,
        email,
        hidden,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// OWNER + REQUESTER on the same team, with optional explicit consent from OWNER.
/// Both join as plain members — use [`setup_shared_team_as`] when the requester's
/// role matters (admin/owner can see hidden CRM rows; member cannot).
async fn setup_shared_team(pool: &PgPool, owner_consented: bool) -> Uuid {
    setup_shared_team_as(pool, owner_consented, "member").await
}

async fn setup_shared_team_as(pool: &PgPool, owner_consented: bool, requester_role: &str) -> Uuid {
    let team_id = Uuid::new_v4();
    insert_user(pool, OWNER, "owner@corp.test").await;
    insert_user(pool, REQUESTER, "requester@corp.test").await;
    insert_team(pool, team_id, OWNER, false).await;
    add_team_member(pool, team_id, OWNER).await;
    add_team_user(pool, team_id, REQUESTER, requester_role).await;
    if owner_consented {
        consent_to_email(pool, team_id, OWNER).await;
    }
    team_id
}

/// Synced CRM team + thread where every participant resolves to a non-hidden
/// contact in a synced+visible company, EXCEPT `untracked`, which gets no CRM
/// contact at all. Used to prove untracked addresses don't deny access in any
/// slot (from/to/cc/bcc).
async fn access_with_one_untracked(
    pool: &PgPool,
    from_email: &str,
    recipients: &[(&str, &str)],
    untracked: &str,
) -> Option<AccessLevel> {
    let team_id = setup_shared_team(pool, true).await;
    let thread_id = create_thread(pool, OWNER, from_email, recipients).await;
    let company = insert_crm_company(pool, team_id, true, false).await;

    let mut all = vec![from_email];
    all.extend(recipients.iter().map(|(e, _)| *e));
    for email in all {
        if email != untracked {
            insert_crm_contact(pool, company, email, false).await;
        }
    }

    access_as_requester(pool, &thread_id).await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_consent_withdrawal_revokes_direct_access_but_keeps_mailbox_owner_access(pool: PgPool) {
    let team = setup_shared_team(&pool, true).await;
    let thread = create_thread(&pool, OWNER, "pat@acme.example.com", &[]).await;
    assert_eq!(
        access_as_requester(&pool, &thread).await,
        Some(AccessLevel::Comment)
    );
    let error = sqlx::query!(
        "UPDATE team_crm_settings SET crm_enabled = FALSE WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().and_then(|e| e.code()).as_deref(),
        Some("55000")
    );
    assert_eq!(
        access_as_requester(&pool, &thread).await,
        Some(AccessLevel::Comment),
        "legacy team switch is independent of consent"
    );
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(access_as_requester(&pool, &thread).await, None);
    let owner = user(OWNER);
    assert_eq!(
        get_thread_access(
            &pool,
            &thread,
            &SourceIds(vec![OWNER.to_string()]),
            Some(&*owner)
        )
        .await
        .unwrap(),
        Some(AccessLevel::Owner)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admin_cannot_bypass_team_or_contributor_blocks_for_untracked_participants(pool: PgPool) {
    let team = setup_shared_team_as(&pool, true, "admin").await;
    let thread = create_thread(
        &pool,
        OWNER,
        "pat@acme.example.com",
        &[("secret@sub.private.example.com", "BCC")],
    )
    .await;
    assert_eq!(
        access_as_requester(&pool, &thread).await,
        Some(AccessLevel::Comment)
    );
    sqlx::query!("INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, 'private.example.com')", team, OWNER).execute(&pool).await.unwrap();
    assert_eq!(access_as_requester(&pool, &thread).await, None);
    sqlx::query!(
        "DELETE FROM crm_personal_email_blocklist WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'private.example.com')",
        team
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(access_as_requester(&pool, &thread).await, None);
}

// ---------------------------------------------------------------------------
// Owner / existence
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn owner_gets_owner_access(pool: PgPool) -> anyhow::Result<()> {
    // Requester owns the thread (link.macro_id == requester) — short-circuits to
    // Owner before any team/CRM logic.
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    let thread_id = create_thread(
        &pool,
        REQUESTER,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Owner)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn owner_access_wins_even_when_crm_would_deny(pool: PgPool) -> anyhow::Result<()> {
    // Requester is the thread owner AND on a CRM team whose only participant is
    // hidden (CRM path would deny). The owner short-circuit must still win.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, REQUESTER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, true).await; // hidden company
    insert_crm_contact(&pool, company, "alice@client.test", true).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Owner)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn returns_none_when_thread_does_not_exist(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, REQUESTER, "requester@corp.test").await;

    assert_eq!(access_as_requester(&pool, &Uuid::new_v4()).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batch_owner_lookup_returns_only_owned_threads(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let (_, owned_thread_id) = create_link_and_thread(&pool, REQUESTER).await;
    let (_, other_thread_id) = create_link_and_thread(&pool, OWNER).await;
    let requester = user(REQUESTER);

    let owned =
        get_owned_email_thread_ids(&pool, &[owned_thread_id, other_thread_id], &requester).await?;

    assert_eq!(owned, vec![owned_thread_id]);
    Ok(())
}

// ---------------------------------------------------------------------------
// Delegated / shared inboxes (macro_user_links)
// ---------------------------------------------------------------------------

/// `primary_macro_id` is delegated `child_macro_id`'s `link_id` inbox. Both users
/// must exist in "User".
async fn insert_delegation(
    pool: &PgPool,
    primary_macro_id: &str,
    child_macro_id: &str,
    link_id: Uuid,
) {
    sqlx::query!(
        r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
           VALUES ($1, $2, $3)"#,
        primary_macro_id,
        child_macro_id,
        link_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delegated_inbox_grants_access(pool: PgPool) -> anyhow::Result<()> {
    // OWNER's inbox is delegated to REQUESTER via macro_user_links; the thread is
    // owned by OWNER's inbox, so the delegate gets owner-equivalent access.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    let (link_id, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_delegation(&pool, REQUESTER, OWNER, link_id).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Owner)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delegation_scoped_to_the_primary(pool: PgPool) -> anyhow::Result<()> {
    // The inbox is delegated to OTHER, not REQUESTER. REQUESTER neither owns nor
    // is delegated the inbox, so it gets no access.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    insert_user(&pool, OTHER, "other@corp.test").await;
    let (link_id, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_delegation(&pool, OTHER, OWNER, link_id).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delegation_scoped_to_another_link_denies_access(pool: PgPool) -> anyhow::Result<()> {
    // REQUESTER holds a grant on one of OWNER's inboxes, but the thread lives in a
    // different inbox of the same owner — the link-scoped grant must not reach it.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    let (granted_link_id, _) = create_link_and_thread(&pool, OWNER).await;

    let other_link_id = Uuid::new_v4();
    let other_thread_id = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'owner-second@mail.test', 'GMAIL')"#,
        other_link_id,
        OWNER,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO email_threads (id, link_id) VALUES ($1, $2)"#,
        other_thread_id,
        other_link_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    insert_delegation(&pool, REQUESTER, OWNER, granted_link_id).await;

    assert_eq!(access_as_requester(&pool, &other_thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unauthenticated_user_never_gets_crm_access(pool: PgPool) -> anyhow::Result<()> {
    // Even a fully-synced thread is invisible to an unauthenticated caller: with
    // no user_id there are no source_ids, so the share-only branch returns before
    // the CRM path runs.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    let source_ids = SourceIds(vec![]);
    let result = get_thread_access(&pool, &thread_id, &source_ids, None).await?;

    assert_eq!(result, None);
    Ok(())
}

// ---------------------------------------------------------------------------
// Link sharing
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn public_link_grants_anonymous_access(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_thread_share_permission(
        &pool,
        thread_id,
        OWNER,
        Some("PUBLIC"),
        Some(AccessLevel::Comment),
    )
    .await;

    let access = get_thread_access(&pool, &thread_id, &SourceIds(vec![]), None).await?;

    assert_eq!(access, Some(AccessLevel::Comment));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn null_link_share_denies_access(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_thread_share_permission(&pool, thread_id, OWNER, None, None).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_grants_same_team_member(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    let team_id = Uuid::new_v4();
    insert_team_row(&pool, team_id, OWNER).await;
    add_team_member(&pool, team_id, OWNER).await;
    add_team_member(&pool, team_id, REQUESTER).await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_thread_share_permission(
        &pool,
        thread_id,
        OWNER,
        Some("TEAM"),
        Some(AccessLevel::Edit),
    )
    .await;

    assert_eq!(
        access_as_requester_on_team(&pool, &thread_id, team_id).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_denies_other_team_member(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;

    let owner_team_id = Uuid::new_v4();
    insert_team_row(&pool, owner_team_id, OWNER).await;
    add_team_member(&pool, owner_team_id, OWNER).await;

    let requester_team_id = Uuid::new_v4();
    insert_team_row(&pool, requester_team_id, REQUESTER).await;
    add_team_member(&pool, requester_team_id, REQUESTER).await;

    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_thread_share_permission(
        &pool,
        thread_id,
        OWNER,
        Some("TEAM"),
        Some(AccessLevel::View),
    )
    .await;

    assert_eq!(
        access_as_requester_on_team(&pool, &thread_id, requester_team_id).await,
        None
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_denies_anonymous_access(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let team_id = Uuid::new_v4();
    insert_team_row(&pool, team_id, OWNER).await;
    add_team_member(&pool, team_id, OWNER).await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_thread_share_permission(
        &pool,
        thread_id,
        OWNER,
        Some("TEAM"),
        Some(AccessLevel::View),
    )
    .await;

    let access = get_thread_access(&pool, &thread_id, &SourceIds(vec![]), None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_denies_when_owner_has_no_team(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    let requester_team_id = Uuid::new_v4();
    insert_team_row(&pool, requester_team_id, REQUESTER).await;
    add_team_member(&pool, requester_team_id, REQUESTER).await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    insert_thread_share_permission(
        &pool,
        thread_id,
        OWNER,
        Some("TEAM"),
        Some(AccessLevel::View),
    )
    .await;

    assert_eq!(
        access_as_requester_on_team(&pool, &thread_id, requester_team_id).await,
        None
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// CRM happy paths
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_comment_when_teammate_and_all_participants_synced(
    pool: PgPool,
) -> anyhow::Result<()> {
    // Participants span TWO synced+visible companies and cover from/to/cc/bcc,
    // proving every recipient type is checked and multi-company resolution works.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[
            ("bob@client.test", "TO"),
            ("carol@vendor.test", "CC"),
            ("dave@vendor.test", "BCC"),
        ],
    )
    .await;

    let client = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, client, "alice@client.test", false).await;
    insert_crm_contact(&pool, client, "bob@client.test", false).await;

    let vendor = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, vendor, "carol@vendor.test", false).await;
    insert_crm_contact(&pool, vendor, "dave@vendor.test", false).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_synced_participants_span_multiple_messages(
    pool: PgPool,
) -> anyhow::Result<()> {
    // Participants introduced across two messages must all be collected.
    let team_id = setup_shared_team(&pool, true).await;
    let (link_id, thread_id) = create_link_and_thread(&pool, OWNER).await;
    add_message(
        &pool,
        link_id,
        thread_id,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;
    add_message(
        &pool,
        link_id,
        thread_id,
        "carol@client.test",
        &[("dave@client.test", "CC")],
    )
    .await;

    let company = insert_crm_company(&pool, team_id, true, false).await;
    for email in [
        "alice@client.test",
        "bob@client.test",
        "carol@client.test",
        "dave@client.test",
    ] {
        insert_crm_contact(&pool, company, email, false).await;
    }

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_any_duplicate_contact_signals_opt_out(pool: PgPool) -> anyhow::Result<()> {
    // Same address resolves to two contacts on the team: one hidden + in a
    // hidden company (opt-out), one clean. The opt-out signal wins — explicit
    // suppression on any tracked row denies even when a clean duplicate
    // exists.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;

    let hidden_company = insert_crm_company(&pool, team_id, true, true).await;
    insert_crm_contact(&pool, hidden_company, "alice@client.test", true).await;

    let good_company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, good_company, "alice@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_with_mixed_case_participant_address(pool: PgPool) -> anyhow::Result<()> {
    // Participant address is mixed-case; the CRM contact is lowercased. The
    // query lowercases the participant side, so it still matches.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "Alice@Client.TEST", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Macro's sign-in mail
// ---------------------------------------------------------------------------

/// Macro's sign-in mail to OWNER, from each sign-in sender in any case, and
/// OWNER's reply to it in a thread of its own open for no teammate in `role`
/// through the one-thread, batched or explained check; the mail still opens
/// for OWNER, and other mail from macro.com still opens for the teammate.
/// When this fails a teammate can read a code that signs in as OWNER.
async fn sign_in_mail_stays_with_its_recipient(pool: &PgPool, role: &str) -> anyhow::Result<()> {
    setup_shared_team_as(pool, true, role).await;
    let requester = user(REQUESTER);
    let (_, macro_domain) = SIGN_IN_SENDERS[0]
        .split_once('@')
        .expect("a sign-in sender is an address");
    let news_sender = format!("news@{macro_domain}");
    let news = create_thread(pool, OWNER, &news_sender, &[("owner@corp.test", "TO")]).await;
    assert_eq!(
        access_as_requester(pool, &news).await,
        Some(AccessLevel::Comment)
    );
    let owner = user(OWNER);
    let owner_sources = SourceIds(vec![OWNER.to_string()]);
    for sender in SIGN_IN_SENDERS
        .into_iter()
        .flat_map(|sender| [sender.to_owned(), sender.to_uppercase()])
    {
        let thread = create_thread(pool, OWNER, &sender, &[("owner@corp.test", "TO")]).await;
        let reply = create_thread(pool, OWNER, "owner@corp.test", &[(&sender, "TO")]).await;
        assert_eq!(access_as_requester(pool, &thread).await, None, "{sender}");
        assert_eq!(access_as_requester(pool, &reply).await, None, "{sender}");
        assert_eq!(
            threads_crm_granted(pool, &[thread, reply, news], &requester).await?,
            vec![news],
            "{sender}"
        );
        #[cfg(feature = "explain_binary")]
        for id in [thread, reply] {
            assert!(
                explain_thread_crm(pool, &id, &requester).await?.is_empty(),
                "{sender}"
            );
        }
        assert_eq!(
            get_thread_access(pool, &thread, &owner_sources, Some(&*owner)).await?,
            Some(AccessLevel::Owner),
            "{sender}"
        );
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_never_opens_a_teammates_sign_in_mail(pool: PgPool) -> anyhow::Result<()> {
    sign_in_mail_stays_with_its_recipient(&pool, "member").await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_admin_never_opens_a_teammates_sign_in_mail(pool: PgPool) -> anyhow::Result<()> {
    sign_in_mail_stays_with_its_recipient(&pool, "admin").await
}

// ---------------------------------------------------------------------------
// Combination with the share-permission / entity_access source
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_comment_combines_with_lower_entity_access_view(pool: PgPool) -> anyhow::Result<()> {
    // entity_access grants View, CRM grants Comment → max is Comment.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;
    insert_entity_access(&pool, thread_id, REQUESTER, AccessLevel::View).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn higher_entity_access_edit_wins_over_crm_comment(pool: PgPool) -> anyhow::Result<()> {
    // entity_access grants Edit, CRM grants Comment → max is Edit.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;
    insert_entity_access(&pool, thread_id, REQUESTER, AccessLevel::Edit).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Team membership / individual consent gating
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_requester_not_on_owners_team(pool: PgPool) -> anyhow::Result<()> {
    // Owner contributes to team A, requester belongs to team B. No shared team.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;

    let team_a = Uuid::new_v4();
    insert_team(&pool, team_a, OWNER, true).await;
    add_team_member(&pool, team_a, OWNER).await;
    consent_to_email(&pool, team_a, OWNER).await;

    let team_b = Uuid::new_v4();
    insert_team(&pool, team_b, REQUESTER, true).await;
    add_team_member(&pool, team_b, REQUESTER).await;

    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_a, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_without_individual_consent(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, false).await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_without_individual_consent_even_when_teammates(pool: PgPool) -> anyhow::Result<()> {
    // Membership alone does not supply consent, with or without legacy settings.
    let team_id = Uuid::new_v4();
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    insert_team_row(&pool, team_id, OWNER).await;
    add_team_member(&pool, team_id, OWNER).await;
    add_team_member(&pool, team_id, REQUESTER).await;

    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_only_contact_for_participant_is_on_a_different_team(
    pool: PgPool,
) -> anyhow::Result<()> {
    // alice is tracked only on a team the requester is not on. The shared
    // team has no opt-out signal for her, and untracked external addresses
    // default to allowed → grant.
    let _shared_team = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;

    insert_user(&pool, OTHER, "other@corp.test").await;
    let other_team = Uuid::new_v4();
    insert_team(&pool, other_team, OTHER, true).await;
    let other_company = insert_crm_company(&pool, other_team, true, false).await;
    insert_crm_contact(&pool, other_company, "alice@client.test", false).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Per-company / per-contact CRM gating (C + D), using a TO recipient
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn migrated_contact_veto_does_not_block_other_personal_provider_senders(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = setup_shared_team(&pool, true).await;
    let company = insert_crm_company(&pool, team, false, false).await;
    insert_crm_contact(&pool, company, "person@personal-provider.test", false).await;
    let vetoed = create_thread(
        &pool,
        OWNER,
        "person@personal-provider.test",
        &[("recipient@external.test", "TO")],
    )
    .await;
    let other = create_thread(
        &pool,
        OWNER,
        "other@personal-provider.test",
        &[("recipient@external.test", "TO")],
    )
    .await;
    assert_eq!(access_as_requester(&pool, &vetoed).await, None);
    assert_eq!(
        access_as_requester(&pool, &other).await,
        Some(AccessLevel::Comment)
    );
    sqlx::raw_sql(include_str!("../../../../../../../../macro_db/macro_db_client/migrations/20261207222456_crm_materialize_legacy_domain_blocks.sql")).execute(&pool).await?;
    sqlx::raw_sql("CALL crm_materialize_legacy_domain_blocks()")
        .execute(&pool)
        .await?;
    assert_eq!(access_as_requester(&pool, &vetoed).await, None);
    assert_eq!(
        access_as_requester(&pool, &other).await,
        Some(AccessLevel::Comment)
    );
    assert!(!sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM crm_blocked_domains WHERE team_id = $1 AND domain = 'personal-provider.test') AS "blocked!""#, team).fetch_one(&pool).await?);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_a_company_has_email_sync_off(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;

    let synced = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, synced, "alice@client.test", false).await;

    let unsynced = insert_crm_company(&pool, team_id, false, false).await;
    insert_crm_contact(&pool, unsynced, "bob@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_a_company_is_hidden(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;

    let visible = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, visible, "alice@client.test", false).await;

    let hidden_company = insert_crm_company(&pool, team_id, true, true).await;
    insert_crm_contact(&pool, hidden_company, "bob@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_a_contact_is_hidden(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;

    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;
    // bob's contact is hidden even though the company is synced + visible.
    insert_crm_contact(&pool, company, "bob@client.test", true).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_a_hidden_contact_is_on_the_thread_under_a_second_address(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("bob@personal.test", "TO")],
    )
    .await;

    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;
    insert_crm_contact(&pool, company, "bob@client.test", true).await;
    sqlx::query!(
        r#"INSERT INTO crm_contact_emails (contact_id, email)
           SELECT id, 'bob@personal.test' FROM crm_contacts WHERE email = 'bob@client.test'"#,
    )
    .execute(&pool)
    .await?;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_a_companyless_contact_is_hidden(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("bob@personal.test", "TO")],
    )
    .await;

    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;
    insert_companyless_contact(&pool, team_id, "bob@personal.test", true).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_a_companyless_contact_is_visible(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(&pool, OWNER, "bob@personal.test", &[]).await;
    insert_companyless_contact(&pool, team_id, "bob@personal.test", false).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admin_grants_despite_hidden_companyless_contact(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team_as(&pool, true, "admin").await;
    let thread_id = create_thread(&pool, OWNER, "bob@personal.test", &[]).await;
    insert_companyless_contact(&pool, team_id, "bob@personal.test", true).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Role-aware opt-out semantics: admins/owners see through `hidden`, but
// `email_sync=false` is a hard suppression that blocks every role.
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admin_grants_despite_hidden_contact(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team_as(&pool, true, "admin").await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", true).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admin_grants_despite_hidden_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team_as(&pool, true, "admin").await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, true).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn owner_grants_despite_hidden_contact_and_company(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team_as(&pool, true, "owner").await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, true, true).await;
    insert_crm_contact(&pool, company, "alice@client.test", true).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admin_denied_when_email_sync_off(pool: PgPool) -> anyhow::Result<()> {
    // email_sync=false is a hard suppression — even admins/owners can't see
    // threads through CRM grant for participants tracked in such companies.
    let team_id = setup_shared_team_as(&pool, true, "admin").await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, false, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn owner_denied_when_email_sync_off(pool: PgPool) -> anyhow::Result<()> {
    let team_id = setup_shared_team_as(&pool, true, "owner").await;
    let thread_id = create_thread(&pool, OWNER, "alice@client.test", &[]).await;
    let company = insert_crm_company(&pool, team_id, false, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

/// A participant with no contact at a company's domain, read as
/// `requester_role`.
async fn untracked_address_at_a_company_domain(
    pool: &PgPool,
    requester_role: &str,
    email_sync: bool,
    hidden: bool,
) -> Option<AccessLevel> {
    let team_id = setup_shared_team_as(pool, true, requester_role).await;
    let thread_id = create_thread(
        pool,
        OWNER,
        "buyer@eu.company.test",
        &[("owner@corp.test", "TO")],
    )
    .await;
    let company = insert_crm_company(pool, team_id, email_sync, hidden).await;
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'company.test')",
        company,
        team_id
    )
    .execute(pool)
    .await
    .unwrap();
    access_as_requester(pool, &thread_id).await
}

/// A hidden company vetoes a plain member only through its contacts: an
/// address with no contact at its domain leaves the thread readable.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn member_keeps_access_with_an_untracked_address_at_a_hidden_companys_domain(
    pool: PgPool,
) -> anyhow::Result<()> {
    assert_eq!(
        untracked_address_at_a_company_domain(&pool, "member", true, true).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

/// Archiving turns a company's email sync off, and the domain rules then block
/// its domains for every role.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_archived_companys_domain_blocks_every_role(pool: PgPool) -> anyhow::Result<()> {
    assert_eq!(
        untracked_address_at_a_company_domain(&pool, "admin", false, true).await,
        None
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Untracked external participants don't deny access (in any address slot)
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_the_from_sender_is_untracked(pool: PgPool) -> anyhow::Result<()> {
    let result = access_with_one_untracked(
        &pool,
        "alice@client.test",
        &[("bob@client.test", "TO")],
        "alice@client.test",
    )
    .await;
    assert_eq!(result, Some(AccessLevel::Comment));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_a_to_participant_is_untracked(pool: PgPool) -> anyhow::Result<()> {
    let result = access_with_one_untracked(
        &pool,
        "alice@client.test",
        &[("bob@client.test", "TO")],
        "bob@client.test",
    )
    .await;
    assert_eq!(result, Some(AccessLevel::Comment));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_a_cc_participant_is_untracked(pool: PgPool) -> anyhow::Result<()> {
    let result = access_with_one_untracked(
        &pool,
        "alice@client.test",
        &[("bob@client.test", "CC")],
        "bob@client.test",
    )
    .await;
    assert_eq!(result, Some(AccessLevel::Comment));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_a_bcc_participant_is_untracked(pool: PgPool) -> anyhow::Result<()> {
    let result = access_with_one_untracked(
        &pool,
        "alice@client.test",
        &[("bob@client.test", "BCC")],
        "bob@client.test",
    )
    .await;
    assert_eq!(result, Some(AccessLevel::Comment));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_untracked_participant_in_a_later_message(pool: PgPool) -> anyhow::Result<()> {
    // A later message introduces an untracked external participant. Without
    // an opt-out signal the grant still holds.
    let team_id = setup_shared_team(&pool, true).await;
    let (link_id, thread_id) = create_link_and_thread(&pool, OWNER).await;
    add_message(
        &pool,
        link_id,
        thread_id,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;
    add_message(
        &pool,
        link_id,
        thread_id,
        "carol@client.test",
        &[("zed@unknown.test", "CC")],
    )
    .await;

    let company = insert_crm_company(&pool, team_id, true, false).await;
    for email in ["alice@client.test", "bob@client.test", "carol@client.test"] {
        insert_crm_contact(&pool, company, email, false).await;
    }
    // zed@unknown.test intentionally absent from CRM — untracked, not opted-out.

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_no_external_participant_is_tracked_at_all(pool: PgPool) -> anyhow::Result<()> {
    // Brand-new external folks (no CRM rows yet) on a CRM-enabled team —
    // grant. This is the typical "Evan opens a teammate's thread with new
    // outside addresses" case.
    let _team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "ccrawford@cape.co",
        &[("jdoyle@cape.co", "TO"), ("matt@kodexglobal.com", "CC")],
    )
    .await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Requester's own domain is exempt from the CRM-contact requirement
// ---------------------------------------------------------------------------

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn grants_when_only_unsynced_participant_is_on_requesters_domain(
    pool: PgPool,
) -> anyhow::Result<()> {
    // A colleague on the requester's own domain (corp.test) is a participant but
    // has no CRM contact. Internal addresses are exempt, so the external
    // participant (alice) being synced is enough to grant.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("colleague@corp.test", "TO")],
    )
    .await;

    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "alice@client.test", false).await;
    // colleague@corp.test intentionally has no CRM contact.

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_every_participant_is_on_requesters_domain(pool: PgPool) -> anyhow::Result<()> {
    // Purely-internal thread: all participants share the requester's domain, so
    // there's no external participant to anchor CRM access. Deny even though the
    // internal addresses would be exempt from the contact check.
    let team_id = setup_shared_team(&pool, true).await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "boss@corp.test",
        &[("colleague@corp.test", "TO")],
    )
    .await;

    // Even with a qualifying contact for an internal address, the absence of any
    // external participant must deny.
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "boss@corp.test", false).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unsent_reply_to_an_outside_address_keeps_an_internal_thread_unshared(
    pool: PgPool,
) -> anyhow::Result<()> {
    setup_shared_team(&pool, true).await;
    let (link_id, thread_id) = create_link_and_thread(&pool, OWNER).await;
    add_message(
        &pool,
        link_id,
        thread_id,
        "owner@corp.test",
        &[("colleague@corp.test", "TO")],
    )
    .await;
    add_draft(&pool, link_id, thread_id, "alice@client.test").await;
    let requester = user(REQUESTER);

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    assert!(
        threads_crm_granted(&pool, &[thread_id], &requester)
            .await?
            .is_empty()
    );
    #[cfg(feature = "explain_binary")]
    assert!(
        explain_thread_crm(&pool, &thread_id, &requester)
            .await?
            .is_empty()
    );

    sqlx::query!(
        "UPDATE email_messages SET is_draft = FALSE WHERE thread_id = $1",
        thread_id
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Comment),
        "the sent reply makes the thread external"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Project containment source
// ---------------------------------------------------------------------------

/// A "Project" row owned by `owner_user_id`. Returns the project id (TEXT column).
async fn insert_project(pool: &PgPool, owner_user_id: &str) -> String {
    let project_id = Uuid::new_v4().to_string();
    sqlx::query!(
        r#"INSERT INTO "Project" (id, name, "userId") VALUES ($1, 'Test Project', $2)"#,
        project_id,
        owner_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    project_id
}

async fn set_thread_project(pool: &PgPool, thread_id: Uuid, project_id: &str) {
    sqlx::query!(
        r#"UPDATE email_threads SET project_id = $2 WHERE id = $1"#,
        thread_id,
        project_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_project_access(
    pool: &PgPool,
    project_id: &str,
    source_id: &str,
    level: AccessLevel,
) {
    let project_uuid = Uuid::parse_str(project_id).unwrap();
    let level_str = level.to_string();
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'project', $2, 'user', $3::text::"AccessLevel")"#,
        project_uuid,
        source_id,
        level_str,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn project_access_grants_view_on_contained_thread(pool: PgPool) -> anyhow::Result<()> {
    // Project access is capped at View regardless of the project-level grant.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    let project_id = insert_project(&pool, OWNER).await;
    set_thread_project(&pool, thread_id, &project_id).await;
    insert_project_access(&pool, &project_id, REQUESTER, AccessLevel::Edit).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::View)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn denies_when_thread_project_not_shared_with_requester(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    let project_id = insert_project(&pool, OWNER).await;
    set_thread_project(&pool, thread_id, &project_id).await;
    insert_project_access(&pool, &project_id, OTHER, AccessLevel::Edit).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn direct_thread_grant_wins_over_project_view(pool: PgPool) -> anyhow::Result<()> {
    // Thread-level Edit beats the project-derived View.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    let project_id = insert_project(&pool, OWNER).await;
    set_thread_project(&pool, thread_id, &project_id).await;
    insert_project_access(&pool, &project_id, REQUESTER, AccessLevel::View).await;
    insert_entity_access(&pool, thread_id, REQUESTER, AccessLevel::Edit).await;

    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn no_project_grant_when_thread_has_no_project(pool: PgPool) -> anyhow::Result<()> {
    // Requester can access a project, but the thread isn't in one.
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let (_, thread_id) = create_link_and_thread(&pool, OWNER).await;
    let project_id = insert_project(&pool, OWNER).await;
    insert_project_access(&pool, &project_id, REQUESTER, AccessLevel::Edit).await;

    assert_eq!(access_as_requester(&pool, &thread_id).await, None);
    Ok(())
}

mod member_access;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn relationship_access_never_counts_a_public_link(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER, "owner@corp.test").await;
    let thread_id = create_thread(
        &pool,
        OWNER,
        "alice@client.test",
        &[("bob@client.test", "TO")],
    )
    .await;
    insert_thread_share_permission(
        &pool,
        thread_id,
        OWNER,
        Some("PUBLIC"),
        Some(AccessLevel::Edit),
    )
    .await;
    let requester = user(REQUESTER);
    let sources = SourceIds(vec![REQUESTER.to_string()]);

    // The link opens the thread for anyone, but is no relationship with it.
    assert_eq!(
        access_as_requester(&pool, &thread_id).await,
        Some(AccessLevel::Edit)
    );
    assert_eq!(
        get_thread_relationship_access(&pool, &thread_id, &sources, &requester).await?,
        None
    );
    assert_eq!(
        get_thread_relationship_access(&pool, &thread_id, &SourceIds(vec![]), &requester).await?,
        None
    );

    // A direct share counts at its own level, and the inbox owner owns it.
    insert_entity_access(&pool, thread_id, REQUESTER, AccessLevel::Comment).await;
    assert_eq!(
        get_thread_relationship_access(&pool, &thread_id, &sources, &requester).await?,
        Some(AccessLevel::Comment)
    );
    let owner = user(OWNER);
    assert_eq!(
        get_thread_relationship_access(
            &pool,
            &thread_id,
            &SourceIds(vec![OWNER.to_string()]),
            &owner
        )
        .await?,
        Some(AccessLevel::Owner)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn secondary_and_promoted_shared_inboxes_grant_crm_thread_access_when_consented(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    let shared_macro = "macro|sales@shared.test";
    insert_user(&pool, OWNER, "owner@corp.test").await;
    insert_user(&pool, REQUESTER, "requester@corp.test").await;
    insert_user(&pool, shared_macro, "sales@shared.test").await;
    insert_team(&pool, team_id, OWNER, true).await;
    add_team_user(&pool, team_id, OWNER, "owner").await;
    add_team_member(&pool, team_id, REQUESTER).await;
    let company = insert_crm_company(&pool, team_id, true, false).await;
    insert_crm_contact(&pool, company, "pat@client.test", false).await;

    // 1. Secondary mailbox of OWNER: denied until opted in, Comment once opted in.
    let secondary_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'side@second.test', 'GMAIL')"#,
        secondary_link,
        OWNER
    )
    .execute(&pool)
    .await?;
    let secondary_thread = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        secondary_thread,
        secondary_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        secondary_link,
        secondary_thread,
        "side@second.test",
        &[("pat@client.test", "TO")],
    )
    .await;

    let requester = user(REQUESTER);
    assert_eq!(access_as_requester(&pool, &secondary_thread).await, None);
    assert!(
        threads_crm_granted(&pool, &[secondary_thread], &requester)
            .await?
            .is_empty()
    );

    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'member', $3, TRUE)",
        team_id,
        OWNER,
        secondary_link
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        access_as_requester(&pool, &secondary_thread).await,
        Some(AccessLevel::Comment)
    );
    assert!(
        threads_crm_granted(&pool, &[secondary_thread], &requester)
            .await?
            .contains(&secondary_thread)
    );

    // 2. Promoted shared inbox connected to OWNER (NOT REQUESTER):
    //    denied until enrolled as 'shared', Comment while enrolled + delegate present,
    //    denied immediately when last delegate detaches.
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    let shared_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'sales@shared.test', 'GMAIL')"#,
        shared_link,
        shared_macro
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
           VALUES ($1, $2, $3)"#,
        OWNER,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;
    let shared_thread = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        shared_thread,
        shared_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        shared_link,
        shared_thread,
        "sales@shared.test",
        &[("pat@client.test", "TO")],
    )
    .await;

    assert_eq!(access_as_requester(&pool, &shared_thread).await, None);
    assert_eq!(
        threads_crm_granted(&pool, &[shared_thread, secondary_thread], &requester).await?,
        vec![secondary_thread]
    );

    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
        team_id,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        access_as_requester(&pool, &shared_thread).await,
        Some(AccessLevel::Comment)
    );
    assert!(
        threads_crm_granted(&pool, &[shared_thread], &requester)
            .await?
            .contains(&shared_thread)
    );
    #[cfg(feature = "explain_binary")]
    {
        let explained = explain_thread_crm(&pool, &shared_thread, &requester).await?;
        assert!(
            !explained.is_empty(),
            "explain_thread_crm must report the enrolled promoted shared inbox grant"
        );
    }

    // Detaching the last team delegate immediately revokes access even before consent row is flipped.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE link_id = $1 AND primary_macro_id = $2",
        shared_link,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert_eq!(access_as_requester(&pool, &shared_thread).await, None);
    assert_eq!(
        threads_crm_granted(&pool, &[shared_thread, secondary_thread], &requester).await?,
        vec![secondary_thread]
    );

    Ok(())
}

/// A thread in `link_id`'s inbox with one message from `from` to `to`.
async fn thread_in(pool: &PgPool, link_id: Uuid, from: &str, to: &str) -> anyhow::Result<Uuid> {
    let thread_id = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread_id,
        link_id
    )
    .execute(pool)
    .await?;
    add_message(pool, link_id, thread_id, from, &[(to, "TO")]).await;
    Ok(thread_id)
}

/// Macro's sign-in mail in OWNER's opted-in secondary inbox and in the
/// shared inbox OWNER is the team's delegate for, from a sign-in sender or
/// replying to one, opens for no teammate in `role` through the one-thread,
/// batched or explained check, while those inboxes' client mail does. When
/// this fails a teammate can read a code that signs in as the inbox's owner.
async fn sign_in_mail_in_secondary_and_shared_inboxes_stays_withheld(
    pool: &PgPool,
    role: &str,
) -> anyhow::Result<()> {
    let team_id = setup_shared_team_as(pool, true, role).await;
    let shared_macro = "macro|sales@shared.test";
    insert_user(pool, shared_macro, "sales@shared.test").await;
    let company = insert_crm_company(pool, team_id, true, false).await;
    insert_crm_contact(pool, company, "pat@client.test", false).await;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(pool)
    .await?;

    let requester = user(REQUESTER);
    let sign_in = SIGN_IN_SENDERS[0];
    for (owner, address, owner_kind) in [
        (OWNER, "side@second.test", "member"),
        (shared_macro, "sales@shared.test", "shared"),
    ] {
        let link = Uuid::new_v4();
        sqlx::query!(
            r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
               VALUES ($1, $2, $2, $3, 'GMAIL')"#,
            link,
            owner,
            address
        )
        .execute(pool)
        .await?;
        if owner_kind == "shared" {
            insert_delegation(pool, OWNER, shared_macro, link).await;
        }
        sqlx::query!(
            "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, $3, $4, TRUE)",
            team_id,
            owner,
            owner_kind,
            link
        )
        .execute(pool)
        .await?;

        let client = thread_in(pool, link, "pat@client.test", address).await?;
        let code = thread_in(pool, link, sign_in, address).await?;
        let reply = thread_in(pool, link, address, sign_in).await?;
        assert_eq!(
            access_as_requester(pool, &client).await,
            Some(AccessLevel::Comment),
            "{owner_kind}"
        );
        assert_eq!(access_as_requester(pool, &code).await, None, "{owner_kind}");
        assert_eq!(
            access_as_requester(pool, &reply).await,
            None,
            "{owner_kind}"
        );
        assert_eq!(
            threads_crm_granted(pool, &[client, code, reply], &requester).await?,
            vec![client],
            "{owner_kind}"
        );
        #[cfg(feature = "explain_binary")]
        for id in [code, reply] {
            assert!(
                explain_thread_crm(pool, &id, &requester).await?.is_empty(),
                "{owner_kind}"
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_never_opens_sign_in_mail_in_a_secondary_or_shared_inbox(
    pool: PgPool,
) -> anyhow::Result<()> {
    sign_in_mail_in_secondary_and_shared_inboxes_stays_withheld(&pool, "member").await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_admin_never_opens_sign_in_mail_in_a_secondary_or_shared_inbox(
    pool: PgPool,
) -> anyhow::Result<()> {
    sign_in_mail_in_secondary_and_shared_inboxes_stays_withheld(&pool, "admin").await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn purely_internal_shared_and_secondary_corporate_threads_deny_crm_access(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    let admin = "macro|admin@org.example";
    let member = "macro|member@org.example";
    let guest = "macro|guest@ext.example";
    let shared_macro = "macro|shared@org.example";
    insert_user(&pool, admin, "admin@org.example").await;
    insert_user(&pool, member, "member@org.example").await;
    insert_user(&pool, guest, "guest@ext.example").await;
    insert_user(&pool, shared_macro, "shared@org.example").await;
    insert_team(&pool, team_id, admin, true).await;
    add_team_user(&pool, team_id, admin, "admin").await;
    add_team_member(&pool, team_id, member).await;
    add_team_member(&pool, team_id, guest).await;
    let _admin_primary = create_primary_link(&pool, admin).await;

    // 1. Enrolled promoted shared inbox `shared@org.example`: purely internal
    //    `exec@org.example <-> shared@org.example` must NOT grant Comment access
    //    even to contractor teammate `guest@ext.example` on a different login domain.
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    let shared_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'shared@org.example', 'GMAIL')"#,
        shared_link,
        shared_macro
    )
    .execute(&pool)
    .await?;
    insert_delegation(&pool, admin, shared_macro, shared_link).await;
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
        team_id,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;

    let internal_shared = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        internal_shared,
        shared_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        shared_link,
        internal_shared,
        "exec@org.example",
        &[("shared@org.example", "TO")],
    )
    .await;

    // 2. Opted-in secondary corporate mailbox `admin@sub.example`:
    //    - `legal@sub.example <-> admin@sub.example` must deny `@org.example` teammates;
    //    - `coworker@org.example <-> admin@sub.example` must deny `guest@ext.example` too
    //      (even while admin's primary `admin@org.example` needs reauthentication).
    sqlx::query!(
        "UPDATE email_links SET needs_reauth = TRUE WHERE macro_id = $1 AND is_primary",
        admin
    )
    .execute(&pool)
    .await?;
    let sec_corp_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'admin@sub.example', 'GMAIL')"#,
        sec_corp_link,
        admin
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'member', $3, TRUE)",
        team_id,
        admin,
        sec_corp_link
    )
    .execute(&pool)
    .await?;

    let internal_sec = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        internal_sec,
        sec_corp_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        sec_corp_link,
        internal_sec,
        "legal@sub.example",
        &[("admin@sub.example", "TO")],
    )
    .await;

    let cross_corp_internal = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        cross_corp_internal,
        sec_corp_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        sec_corp_link,
        cross_corp_internal,
        "coworker@org.example",
        &[("admin@sub.example", "TO")],
    )
    .await;

    for viewer_id in [member, guest] {
        let viewer = user(viewer_id);
        let sources = SourceIds(vec![viewer_id.to_string()]);
        for tid in [internal_shared, internal_sec, cross_corp_internal] {
            assert_eq!(
                get_thread_access(&pool, &tid, &sources, Some(&*viewer)).await?,
                None,
                "{viewer_id} must not get CRM access to internal thread {tid}"
            );
            #[cfg(feature = "explain_binary")]
            assert!(
                explain_thread_crm(&pool, &tid, &viewer).await?.is_empty(),
                "explain_thread_crm must be empty for {viewer_id} on {tid}"
            );
        }
        assert!(
            threads_crm_granted(
                &pool,
                &[internal_shared, internal_sec, cross_corp_internal],
                &viewer
            )
            .await?
            .is_empty()
        );
    }

    // Adding a genuinely external participant immediately grants Comment access.
    add_message(
        &pool,
        sec_corp_link,
        internal_sec,
        "admin@sub.example",
        &[("customer@client.example", "TO")],
    )
    .await;
    let member_u = user(member);
    assert_eq!(
        get_thread_access(
            &pool,
            &internal_sec,
            &SourceIds(vec![member.to_string()]),
            Some(&*member_u)
        )
        .await?,
        Some(AccessLevel::Comment)
    );

    // 3. Opted-in secondary on a consumer free-mail domain still grants access
    //    when conversing with another person on that consumer provider.
    let consumer_domain = ["gmail", "com"].join(".");
    let sec_personal_addr = format!("admin.side@{consumer_domain}");
    let customer_personal_addr = format!("buyer.person@{consumer_domain}");
    let sec_personal_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, $3, 'GMAIL')"#,
        sec_personal_link,
        admin,
        sec_personal_addr
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'member', $3, TRUE)",
        team_id,
        admin,
        sec_personal_link
    )
    .execute(&pool)
    .await?;
    let personal_customer_thread = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        personal_customer_thread,
        sec_personal_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        sec_personal_link,
        personal_customer_thread,
        &customer_personal_addr,
        &[(&sec_personal_addr, "TO")],
    )
    .await;
    assert_eq!(
        get_thread_access(
            &pool,
            &personal_customer_thread,
            &SourceIds(vec![member.to_string()]),
            Some(&*member_u)
        )
        .await?,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_inbox_selected_hidden_company_target_needs_a_live_admin_delegate(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    let delegate_admin = "macro|del-admin@org.example";
    let delegate_member = "macro|del-member@org.example";
    let reader_admin = "macro|reader-admin@org.example";
    let reader_member = "macro|reader-member@org.example";
    let shared_macro = "macro|deals@org.example";
    for (uid, email, role) in [
        (delegate_admin, "del-admin@org.example", "admin"),
        (delegate_member, "del-member@org.example", "member"),
        (reader_admin, "reader-admin@org.example", "admin"),
        (reader_member, "reader-member@org.example", "member"),
    ] {
        insert_user(&pool, uid, email).await;
        if uid == delegate_admin {
            insert_team(&pool, team_id, delegate_admin, true).await;
        }
        add_team_user(&pool, team_id, uid, role).await;
    }
    insert_user(&pool, shared_macro, "deals@org.example").await;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    let shared_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'deals@org.example', 'GMAIL')"#,
        shared_link,
        shared_macro
    )
    .execute(&pool)
    .await?;
    insert_delegation(&pool, delegate_admin, shared_macro, shared_link).await;
    insert_delegation(&pool, delegate_member, shared_macro, shared_link).await;

    // Hidden company `target.example` with NO crm_contact_emails rows yet.
    let hidden_co = insert_crm_company(&pool, team_id, true, true).await;
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'target.example')",
        hidden_co,
        team_id
    )
    .execute(&pool)
    .await?;

    // Enroll shared_link in mode = 'selected' targeting hidden_co.
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, FALSE)",
        team_id,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_rule_revisions (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
           VALUES ($1, $2, 'shared', 1, $3, 1, '{"schema_version":1,"include":[]}'::jsonb)"#,
        team_id,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_email_rule_companies (team_id, user_id, revision, company_id) VALUES ($1, $2, 1, $3)",
        team_id,
        shared_macro,
        hidden_co
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET consent_incarnation = $3 WHERE team_id = $1 AND link_id = $2",
        team_id,
        shared_link,
        Uuid::new_v4()
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1 WHERE team_id = $1 AND link_id = $2",
        team_id,
        shared_link
    )
    .execute(&pool)
    .await?;

    // Thread from an untracked subdomain sender at hidden company domain `eu.target.example`.
    let thread_id = Uuid::new_v4();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
        thread_id,
        shared_link
    )
    .execute(&pool)
    .await?;
    add_message(
        &pool,
        shared_link,
        thread_id,
        "ceo@eu.target.example",
        &[("deals@org.example", "TO")],
    )
    .await;

    let admin_u = user(reader_admin);

    // While delegate_admin is attached: non-delegate admin gets Comment.
    assert_eq!(
        get_thread_access(
            &pool,
            &thread_id,
            &SourceIds(vec![reader_admin.to_string()]),
            Some(&*admin_u)
        )
        .await?,
        Some(AccessLevel::Comment)
    );

    // Once delegate_admin detaches leaving only plain delegate_member, the shared
    // inbox loses admin rule-target visibility altogether.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE link_id = $1 AND primary_macro_id = $2",
        shared_link,
        delegate_admin
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        get_thread_access(
            &pool,
            &thread_id,
            &SourceIds(vec![reader_admin.to_string()]),
            Some(&*admin_u)
        )
        .await?,
        None,
        "with 0 admin delegates remaining, shared inbox cannot share hidden company target"
    );
    Ok(())
}

/// Enrolls `link_id` for `team_id` in `selected` mode with one rule naming
/// `company_id`. `owner_kind` is `member` or `shared`.
async fn select_company(
    pool: &PgPool,
    team_id: Uuid,
    owner: &str,
    owner_kind: &str,
    link_id: Uuid,
    company_id: Uuid,
) {
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, $3, $4, FALSE)",
        team_id,
        owner,
        owner_kind,
        link_id
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO crm_email_rule_revisions (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
           VALUES ($1, $2, $3, 1, $4, 1, '{"schema_version":1,"include":[]}'::jsonb)"#,
        team_id,
        owner,
        owner_kind,
        link_id
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_email_rule_companies (team_id, user_id, revision, company_id) VALUES ($1, $2, 1, $3)",
        team_id,
        owner,
        company_id
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1 WHERE team_id = $1 AND link_id = $2",
        team_id,
        link_id
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Mail that only a rule naming a hidden company admits, from an admin's own
/// mailbox or a shared inbox an admin delegates, is the team admins' to read,
/// never a member's.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_hidden_rule_target_admits_mail_to_admins_only(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    let boss = "macro|boss@org.example";
    let reader_admin = "macro|reader-admin@org.example";
    let reader_member = "macro|reader-member@org.example";
    let shared_macro = "macro|deals@org.example";
    for (uid, email, role) in [
        (boss, "boss@org.example", "admin"),
        (reader_admin, "reader-admin@org.example", "admin"),
        (reader_member, "reader-member@org.example", "member"),
    ] {
        insert_user(&pool, uid, email).await;
        if uid == boss {
            insert_team(&pool, team_id, boss, true).await;
        }
        add_team_user(&pool, team_id, uid, role).await;
    }
    insert_user(&pool, shared_macro, "deals@org.example").await;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    let shared_link = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, 'deals@org.example', 'GMAIL')"#,
        shared_link,
        shared_macro
    )
    .execute(&pool)
    .await?;
    insert_delegation(&pool, boss, shared_macro, shared_link).await;
    let boss_link = create_primary_link(&pool, boss).await;

    let hidden_co = insert_crm_company(&pool, team_id, true, true).await;
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, 'target.example')",
        hidden_co,
        team_id
    )
    .execute(&pool)
    .await?;
    select_company(&pool, team_id, boss, "member", boss_link, hidden_co).await;
    select_company(
        &pool,
        team_id,
        shared_macro,
        "shared",
        shared_link,
        hidden_co,
    )
    .await;

    let mut threads = Vec::new();
    for (link, to) in [
        (boss_link, "boss@org.example"),
        (shared_link, "deals@org.example"),
    ] {
        let thread_id = Uuid::new_v4();
        sqlx::query!(
            "INSERT INTO email_threads (id, link_id) VALUES ($1, $2)",
            thread_id,
            link
        )
        .execute(&pool)
        .await?;
        add_message(
            &pool,
            link,
            thread_id,
            "ceo@eu.target.example",
            &[(to, "TO")],
        )
        .await;
        threads.push(thread_id);
    }

    let admin = user(reader_admin);
    let member = user(reader_member);
    for thread_id in &threads {
        assert_eq!(
            get_thread_access(
                &pool,
                thread_id,
                &SourceIds(vec![reader_admin.to_string()]),
                Some(&*admin)
            )
            .await?,
            Some(AccessLevel::Comment)
        );
        assert_eq!(
            get_thread_access(
                &pool,
                thread_id,
                &SourceIds(vec![reader_member.to_string()]),
                Some(&*member)
            )
            .await?,
            None
        );
        #[cfg(feature = "explain_binary")]
        {
            assert!(
                !explain_thread_crm(&pool, thread_id, &admin)
                    .await?
                    .is_empty()
            );
            assert!(
                explain_thread_crm(&pool, thread_id, &member)
                    .await?
                    .is_empty()
            );
        }
    }
    let mut granted = threads_crm_granted(&pool, &threads, &admin).await?;
    granted.sort();
    let mut expected = threads.clone();
    expected.sort();
    assert_eq!(granted, expected);
    assert!(
        threads_crm_granted(&pool, &threads, &member)
            .await?
            .is_empty()
    );
    Ok(())
}
