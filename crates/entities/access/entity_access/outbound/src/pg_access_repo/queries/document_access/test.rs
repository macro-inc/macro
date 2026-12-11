use super::*;
use entity_access_core::models::AccessLevel;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER_WITH_TEAM: &str = "macro|document-owner@team.test";
const OWNER_WITHOUT_TEAM: &str = "macro|document-owner@personal.test";

async fn insert_user(pool: &PgPool, user_id: &str) -> anyhow::Result<()> {
    let macro_user_id = Uuid::new_v4();
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $2, $2)
        "#,
        macro_user_id,
        user_id,
    )
    .execute(pool)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ($1, $1, $2)
        "#,
        user_id,
        macro_user_id,
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn add_owner_to_team(pool: &PgPool, owner: &str, team_id: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO team (id, name, owner_id)
        VALUES ($1, 'Document Owner Team', $2)
        "#,
        team_id,
        owner,
    )
    .execute(pool)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO team_user (user_id, team_id, team_role)
        VALUES ($1, $2, 'owner')
        "#,
        owner,
        team_id,
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn insert_link_shared_document(
    pool: &PgPool,
    owner: &str,
    link_share: Option<&str>,
    link_share_access_level: Option<&str>,
) -> anyhow::Result<Uuid> {
    insert_link_shared_document_with_id(
        pool,
        Uuid::new_v4(),
        owner,
        link_share,
        link_share_access_level,
    )
    .await
}

async fn insert_link_shared_document_with_id(
    pool: &PgPool,
    document_id: Uuid,
    owner: &str,
    link_share: Option<&str>,
    link_share_access_level: Option<&str>,
) -> anyhow::Result<Uuid> {
    let document_id_string = document_id.to_string();
    let share_permission_id = Uuid::new_v4().to_string();

    sqlx::query!(
        r#"
        INSERT INTO "Document" (id, name, owner)
        VALUES ($1, 'Link Shared Document', $2)
        "#,
        document_id_string,
        owner,
    )
    .execute(pool)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO "SharePermission" (
            id,
            "linkShare",
            "linkShareAccessLevel"
        )
        VALUES ($1, $2, $3::text::"AccessLevel")
        "#,
        share_permission_id,
        link_share,
        link_share_access_level,
    )
    .execute(pool)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO "DocumentPermission" ("documentId", "sharePermissionId")
        VALUES ($1, $2)
        "#,
        document_id_string,
        share_permission_id,
    )
    .execute(pool)
    .await?;

    Ok(document_id)
}

async fn insert_document_entity_access(
    pool: &PgPool,
    document_id: Uuid,
    source_id: &str,
    access_level: AccessLevel,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO entity_access (
            entity_id,
            entity_type,
            source_id,
            source_type,
            access_level
        )
        VALUES ($1, 'document', $2, 'user', $3::text::"AccessLevel")
        "#,
        document_id,
        source_id,
        access_level.to_string(),
    )
    .execute(pool)
    .await?;

    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn public_link_allows_anonymous_access(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("view"))
            .await?;

    let access = get_document_access(&pool, &document_id, &SourceIds(vec![]), None).await?;

    assert_eq!(access, Some(AccessLevel::View));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn null_link_denies_access(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id = insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, None, None).await?;
    let source_ids = SourceIds(vec!["macro|requester@team.test".to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_allows_same_team_access(pool: PgPool) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("TEAM"), Some("comment")).await?;
    let source_ids = SourceIds(vec![owner_team_id.to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, Some(AccessLevel::Comment));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_denies_other_team_access(pool: PgPool) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("TEAM"), Some("comment")).await?;
    let source_ids = SourceIds(vec![Uuid::new_v4().to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_denies_anonymous_access(pool: PgPool) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("TEAM"), Some("edit")).await?;

    let access = get_document_access(&pool, &document_id, &SourceIds(vec![]), None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_link_denies_access_when_owner_has_no_team(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("TEAM"), Some("edit")).await?;
    let source_ids = SourceIds(vec![Uuid::new_v4().to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn public_link_requires_an_access_level(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), None).await?;

    let access = get_document_access(&pool, &document_id, &SourceIds(vec![]), None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn returns_highest_link_or_explicit_access_level(pool: PgPool) -> anyhow::Result<()> {
    const REQUESTER: &str = "macro|requester@team.test";

    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("comment"))
            .await?;
    insert_document_entity_access(&pool, document_id, REQUESTER, AccessLevel::Edit).await?;
    let source_ids = SourceIds(vec![REQUESTER.to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, Some(AccessLevel::Edit));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn direct_owner_grant_returns_owner(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("edit"))
            .await?;
    insert_document_entity_access(&pool, document_id, OWNER_WITHOUT_TEAM, AccessLevel::Owner)
        .await?;
    let source_ids = SourceIds(vec![OWNER_WITHOUT_TEAM.to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, Some(AccessLevel::Owner));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn link_share_above_direct_grant_wins(pool: PgPool) -> anyhow::Result<()> {
    const REQUESTER: &str = "macro|requester@team.test";

    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("edit"))
            .await?;
    insert_document_entity_access(&pool, document_id, REQUESTER, AccessLevel::View).await?;
    let source_ids = SourceIds(vec![REQUESTER.to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, Some(AccessLevel::Edit));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_sources_owner_grant_is_ignored(pool: PgPool) -> anyhow::Result<()> {
    const REQUESTER: &str = "macro|requester@team.test";

    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("view"))
            .await?;
    insert_document_entity_access(&pool, document_id, OWNER_WITHOUT_TEAM, AccessLevel::Owner)
        .await?;
    let source_ids = SourceIds(vec![REQUESTER.to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, None).await?;

    assert_eq!(access, Some(AccessLevel::View));
    Ok(())
}

// ---------------------------------------------------------------------------
// Documents whose ids anyone can work out get nothing from a link share
// ---------------------------------------------------------------------------

/// The names starter documents were created under while their ids came from
/// [`legacy_starter_id`].
const LEGACY_STARTER_NAMES: [&str; 4] = [
    "Macro how to guide",
    "Intro to tasks",
    "Advanced task features",
    "How we use tasks at Macro",
];

/// The id a starter document took from its owner's id before starter ids were
/// random: anyone who knows the owner can work it out.
fn legacy_starter_id(owner: &str, name: &str) -> Uuid {
    const NAMESPACE: Uuid = Uuid::from_u128(0x3d1c5f86_9e4b_45d2_a7c8_6b0e2f9a1d47);
    Uuid::new_v5(&NAMESPACE, format!("{owner}:{name}").as_bytes())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_public_link_opens_no_document_whose_id_is_guessable(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let stranger = user(STRANGER);
    let sources = SourceIds(vec![STRANGER.to_string()]);
    for name in LEGACY_STARTER_NAMES {
        let document_id = insert_link_shared_document_with_id(
            &pool,
            legacy_starter_id(OWNER_WITHOUT_TEAM, name),
            OWNER_WITHOUT_TEAM,
            Some("PUBLIC"),
            Some("edit"),
        )
        .await?;
        let attachment =
            insert_discussion_attachment_document(&pool, OWNER_WITHOUT_TEAM, document_id).await?;
        for id in [document_id, attachment] {
            assert_eq!(
                get_document_access(&pool, &id, &SourceIds(vec![]), None).await?,
                None,
                "{name}: anonymous"
            );
            assert_eq!(
                get_document_access(&pool, &id, &sources, Some(&stranger)).await?,
                None,
                "{name}: signed in"
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_link_opens_no_document_whose_id_is_guessable(pool: PgPool) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let document_id = insert_link_shared_document_with_id(
        &pool,
        legacy_starter_id(OWNER_WITH_TEAM, "Intro to tasks"),
        OWNER_WITH_TEAM,
        Some("TEAM"),
        Some("edit"),
    )
    .await?;
    let teammate = user("macro|teammate@team.test");
    let sources = SourceIds(vec![
        "macro|teammate@team.test".to_string(),
        owner_team_id.to_string(),
    ]);

    let access = get_document_access(&pool, &document_id, &sources, Some(&teammate)).await?;
    let relationship =
        get_document_relationship_access(&pool, &document_id, &sources, &teammate).await?;

    assert_eq!(access, None);
    assert_eq!(relationship, None);
    Ok(())
}

/// Only the link share is set aside: the owner and the people it was shared
/// with keep their access.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_guessable_document_keeps_its_owner_and_grants(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id = insert_link_shared_document_with_id(
        &pool,
        legacy_starter_id(OWNER_WITHOUT_TEAM, "Macro how to guide"),
        OWNER_WITHOUT_TEAM,
        Some("PUBLIC"),
        Some("edit"),
    )
    .await?;
    insert_document_entity_access(&pool, document_id, OWNER_WITHOUT_TEAM, AccessLevel::Owner)
        .await?;
    insert_document_entity_access(&pool, document_id, STRANGER, AccessLevel::Comment).await?;

    assert_eq!(
        access_as(&pool, &document_id, OWNER_WITHOUT_TEAM).await,
        Some(AccessLevel::Owner)
    );
    assert_eq!(
        access_as(&pool, &document_id, STRANGER).await,
        Some(AccessLevel::Comment)
    );
    Ok(())
}

/// A version-5 id is guessable only when it is a starter id of the document's
/// own owner.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_version_5_id_from_anything_else_keeps_its_link(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let other_namespace = Uuid::new_v5(
        &Uuid::now_v7(),
        format!("{OWNER_WITHOUT_TEAM}:Macro how to guide").as_bytes(),
    );
    let other_name = legacy_starter_id(OWNER_WITHOUT_TEAM, "Meeting notes");
    for document_id in [other_namespace, other_name] {
        insert_link_shared_document_with_id(
            &pool,
            document_id,
            OWNER_WITHOUT_TEAM,
            Some("PUBLIC"),
            Some("view"),
        )
        .await?;
        assert_eq!(
            get_document_access(&pool, &document_id, &SourceIds(vec![]), None).await?,
            Some(AccessLevel::View)
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Email-attachment documents: access inherited from the linked thread
// (inbox owner, macro_user_links delegation, or a thread-level grant)
// ---------------------------------------------------------------------------

const INBOX_OWNER: &str = "macro|inbox-owner@corp.test";
const DELEGATE: &str = "macro|delegate@corp.test";
const OTHER_USER: &str = "macro|other@corp.test";

fn user(s: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(s.to_string()).unwrap()
}

/// Runs `get_document_access` as an authenticated `user_id` whose only source
/// id is itself, so any grant must come through a user-keyed arm.
async fn access_as(pool: &PgPool, document_id: &Uuid, user_id: &str) -> Option<AccessLevel> {
    let requester = user(user_id);
    let source_ids = SourceIds(vec![user_id.to_string()]);
    get_document_access(pool, document_id, &source_ids, Some(&*requester))
        .await
        .unwrap()
}

/// A bare "Document" row owned by `owner` — no share permission, and no
/// entity_access rows (unlike prod, where the owner gets one at creation), so
/// tests observe the email arm alone.
async fn insert_document(pool: &PgPool, owner: &str) -> Uuid {
    let document_id = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner) VALUES ($1, 'Email Attachment', $2)"#,
        document_id.to_string(),
        owner,
    )
    .execute(pool)
    .await
    .unwrap();
    document_id
}

/// An inbox link for `owner_macro_id` holding one thread with one message.
/// Returns `(link_id, thread_id)`.
async fn insert_link_and_thread(pool: &PgPool, owner_macro_id: &str) -> (Uuid, Uuid) {
    let link_id = Uuid::new_v4();
    let thread_id = Uuid::new_v4();

    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, $2, $3, 'GMAIL')"#,
        link_id,
        owner_macro_id,
        format!("{link_id}@mail.test"),
    )
    .execute(pool)
    .await
    .unwrap();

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

/// A message + attachment on `thread_id`, with the attachment linked to
/// `document_id` via document_email.
async fn attach_document_to_thread(
    pool: &PgPool,
    link_id: Uuid,
    thread_id: Uuid,
    document_id: Uuid,
) {
    let message_id = Uuid::new_v4();
    let attachment_id = Uuid::new_v4();

    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id) VALUES ($1, $2, $3)"#,
        message_id,
        thread_id,
        link_id,
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"INSERT INTO email_attachments (id, message_id, provider_attachment_id, filename, mime_type)
           VALUES ($1, $2, $3, 'report.pdf', 'application/pdf')"#,
        attachment_id,
        message_id,
        attachment_id.to_string(),
    )
    .execute(pool)
    .await
    .unwrap();

    sqlx::query!(
        r#"INSERT INTO document_email (document_id, email_attachment_id) VALUES ($1, $2)"#,
        document_id.to_string(),
        attachment_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Inbox + thread + message + attachment linked to a fresh document owned by
/// `owner_macro_id`. Returns `(link_id, thread_id, document_id)`.
async fn insert_attachment_document(pool: &PgPool, owner_macro_id: &str) -> (Uuid, Uuid, Uuid) {
    let document_id = insert_document(pool, owner_macro_id).await;
    let (link_id, thread_id) = insert_link_and_thread(pool, owner_macro_id).await;
    attach_document_to_thread(pool, link_id, thread_id, document_id).await;
    (link_id, thread_id, document_id)
}

/// `primary_macro_id` is delegated `child_macro_id`'s `link_id` inbox.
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

async fn insert_thread_entity_access(
    pool: &PgPool,
    thread_id: Uuid,
    source_id: &str,
    level: AccessLevel,
) {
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_delegate_gets_edit_on_attachment_document(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, DELEGATE).await?;
    let (link_id, _, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;
    insert_delegation(&pool, DELEGATE, INBOX_OWNER, link_id).await;

    assert_eq!(
        access_as(&pool, &document_id, DELEGATE).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_inbox_owner_gets_edit_without_entity_access_row(pool: PgPool) -> anyhow::Result<()> {
    // The owner normally holds an entity_access Owner row from document
    // creation; this proves the email arm alone also reaches them.
    insert_user(&pool, INBOX_OWNER).await?;
    let (_, _, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;

    assert_eq!(
        access_as(&pool, &document_id, INBOX_OWNER).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_thread_grant_gives_view_capped_below_thread_level(
    pool: PgPool,
) -> anyhow::Result<()> {
    // An Edit grant on the thread inherits as View on the attachment document.
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, OTHER_USER).await?;
    let (_, thread_id, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;
    insert_thread_entity_access(&pool, thread_id, OTHER_USER, AccessLevel::Edit).await;

    assert_eq!(
        access_as(&pool, &document_id, OTHER_USER).await,
        Some(AccessLevel::View)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_no_thread_relationship_denies_access(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, OTHER_USER).await?;
    let (_, _, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;

    assert_eq!(access_as(&pool, &document_id, OTHER_USER).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_delegation_on_another_link_denies_access(pool: PgPool) -> anyhow::Result<()> {
    // The delegate holds a grant on a different inbox of the same owner; the
    // link-scoped delegation must not reach this attachment.
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, DELEGATE).await?;
    let (_, _, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;
    let (other_link_id, _) = insert_link_and_thread(&pool, INBOX_OWNER).await;
    insert_delegation(&pool, DELEGATE, INBOX_OWNER, other_link_id).await;

    assert_eq!(access_as(&pool, &document_id, DELEGATE).await, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_any_linked_thread_grants_access(pool: PgPool) -> anyhow::Result<()> {
    // SHA dedupe links one document to attachments in several threads; access
    // to any one of them is enough.
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, DELEGATE).await?;
    let (_, _, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;
    let (second_link_id, second_thread_id) = insert_link_and_thread(&pool, INBOX_OWNER).await;
    attach_document_to_thread(&pool, second_link_id, second_thread_id, document_id).await;
    insert_delegation(&pool, DELEGATE, INBOX_OWNER, second_link_id).await;

    assert_eq!(
        access_as(&pool, &document_id, DELEGATE).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_arm_never_grants_anonymous_access(pool: PgPool) -> anyhow::Result<()> {
    // With no user the anonymous branch runs and consults only PUBLIC link
    // shares — the email relationship grants nothing.
    insert_user(&pool, INBOX_OWNER).await?;
    let (_, _, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;

    let access = get_document_access(&pool, &document_id, &SourceIds(vec![]), None).await?;

    assert_eq!(access, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn email_direct_document_grant_wins_over_inherited_view(pool: PgPool) -> anyhow::Result<()> {
    // Thread-grant inheritance contributes View; a direct document Edit grant
    // must win the max.
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, OTHER_USER).await?;
    let (_, thread_id, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;
    insert_thread_entity_access(&pool, thread_id, OTHER_USER, AccessLevel::View).await;
    insert_document_entity_access(&pool, document_id, OTHER_USER, AccessLevel::Edit).await?;

    assert_eq!(
        access_as(&pool, &document_id, OTHER_USER).await,
        Some(AccessLevel::Edit)
    );
    Ok(())
}

#[cfg(feature = "explain_binary")]
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn explain_lists_public_and_entity_access_and_matches_effective(
    pool: PgPool,
) -> anyhow::Result<()> {
    const REQUESTER: &str = "macro|requester@team.test";

    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("comment"))
            .await?;
    insert_document_entity_access(&pool, document_id, REQUESTER, AccessLevel::Edit).await?;
    let source_ids = SourceIds(vec![REQUESTER.to_string()]);
    let requester = user(REQUESTER);

    let access = get_document_access(&pool, &document_id, &source_ids, Some(&*requester)).await?;
    let grants =
        explain_document_access(&pool, &document_id, &source_ids, Some(&*requester)).await?;
    let explanation = entity_access_core::models::AccessExplanation::from_grants(
        requester,
        entity_access_core::models::Entity {
            entity_id: document_id.to_string(),
            entity_type: entity_access_core::models::EntityType::Document,
        },
        grants.clone(),
    );

    assert_eq!(explanation.effective_access_level(), access);
    assert!(grants.iter().any(|grant| matches!(
        grant,
        entity_access_core::models::AccessGrant::PublicLink {
            access_level: AccessLevel::Comment
        }
    )));
    assert!(grants.iter().any(|grant| matches!(
        grant,
        entity_access_core::models::AccessGrant::EntityAccess {
            access_level: AccessLevel::Edit,
            ..
        }
    )));
    Ok(())
}

#[cfg(feature = "explain_binary")]
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn explain_email_attachment_reasons(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, DELEGATE).await?;
    insert_user(&pool, OTHER_USER).await?;
    let (link_id, thread_id, document_id) = insert_attachment_document(&pool, INBOX_OWNER).await;
    insert_delegation(&pool, DELEGATE, INBOX_OWNER, link_id).await;
    insert_thread_entity_access(&pool, thread_id, OTHER_USER, AccessLevel::Edit).await;

    let owner = user(INBOX_OWNER);
    let owner_grants = explain_document_access(
        &pool,
        &document_id,
        &SourceIds(vec![INBOX_OWNER.to_string()]),
        Some(&*owner),
    )
    .await?;
    assert!(owner_grants.iter().any(|grant| matches!(
        grant,
        entity_access_core::models::AccessGrant::EmailAttachmentThread {
            reason: entity_access_core::models::EmailAttachmentReason::InboxOwner,
            ..
        }
    )));

    let delegate = user(DELEGATE);
    let delegate_grants = explain_document_access(
        &pool,
        &document_id,
        &SourceIds(vec![DELEGATE.to_string()]),
        Some(&*delegate),
    )
    .await?;
    assert!(delegate_grants.iter().any(|grant| matches!(
        grant,
        entity_access_core::models::AccessGrant::EmailAttachmentThread {
            reason: entity_access_core::models::EmailAttachmentReason::InboxDelegate,
            ..
        }
    )));

    let other = user(OTHER_USER);
    let other_grants = explain_document_access(
        &pool,
        &document_id,
        &SourceIds(vec![OTHER_USER.to_string()]),
        Some(&*other),
    )
    .await?;
    assert!(other_grants.iter().any(|grant| matches!(
        grant,
        entity_access_core::models::AccessGrant::EmailAttachmentThread {
            reason: entity_access_core::models::EmailAttachmentReason::ThreadGrant,
            ..
        }
    )));
    Ok(())
}

#[cfg(feature = "explain_binary")]
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn explain_team_link_matches_access_level(pool: PgPool) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let document_id =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("TEAM"), Some("comment")).await?;
    let requester = user("macro|teammate@team.test");
    let source_ids = SourceIds(vec![owner_team_id.to_string()]);

    let access = get_document_access(&pool, &document_id, &source_ids, Some(&*requester)).await?;
    let grants =
        explain_document_access(&pool, &document_id, &source_ids, Some(&*requester)).await?;
    let explanation = entity_access_core::models::AccessExplanation::from_grants(
        requester,
        entity_access_core::models::Entity {
            entity_id: document_id.to_string(),
            entity_type: entity_access_core::models::EntityType::Document,
        },
        grants.clone(),
    );

    assert_eq!(access, Some(AccessLevel::Comment));
    assert_eq!(explanation.effective_access_level(), access);
    assert!(grants.iter().any(|grant| matches!(
        grant,
        entity_access_core::models::AccessGrant::TeamLink {
            access_level: AccessLevel::Comment,
            owner_team_id: id
        } if *id == owner_team_id
    )));
    Ok(())
}

#[cfg(feature = "explain_binary")]
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn explain_lists_no_link_on_a_guessable_document(pool: PgPool) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let requester = user("macro|teammate@team.test");
    let sources = SourceIds(vec![
        "macro|teammate@team.test".to_string(),
        owner_team_id.to_string(),
    ]);
    for (name, link_share) in [("Macro how to guide", "PUBLIC"), ("Intro to tasks", "TEAM")] {
        let document_id = insert_link_shared_document_with_id(
            &pool,
            legacy_starter_id(OWNER_WITH_TEAM, name),
            OWNER_WITH_TEAM,
            Some(link_share),
            Some("edit"),
        )
        .await?;

        let grants =
            explain_document_access(&pool, &document_id, &sources, Some(&*requester)).await?;

        assert_eq!(grants, vec![], "{link_share}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The batch lookup answers each document as the single lookup does
// ---------------------------------------------------------------------------

const REQUESTER: &str = "macro|requester@batch.test";

/// A document attached to a message in the discussion on
/// `parent_document_id`. Returns the attachment's document id.
async fn insert_discussion_attachment_document(
    pool: &PgPool,
    owner: &str,
    parent_document_id: Uuid,
) -> anyhow::Result<Uuid> {
    let document_id = insert_document(pool, owner).await;
    let message_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id)
           VALUES ($1, $2, 'attachment', 'document', $3)"#,
        message_id,
        owner,
        parent_document_id.to_string(),
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO comms_attachments (id, message_id, entity_type, entity_id)
           VALUES ($1, $2, 'document', $3)"#,
        Uuid::now_v7(),
        message_id,
        document_id.to_string(),
    )
    .execute(pool)
    .await?;
    Ok(document_id)
}

/// Runs the batch lookup for `document_ids`, checks that it answers every one
/// as `get_document_access` does, and returns its answers in the order asked.
async fn batch_access(
    pool: &PgPool,
    document_ids: &[Uuid],
    user_id: &str,
    source_ids: &SourceIds,
) -> anyhow::Result<Vec<Option<AccessLevel>>> {
    let requester = user(user_id);
    let batch = get_documents_access(pool, document_ids, source_ids, &requester).await?;

    let mut answers = Vec::new();
    for document_id in document_ids {
        let single = get_document_access(pool, document_id, source_ids, Some(&*requester)).await?;
        let batched = batch.get(document_id).copied();
        assert_eq!(batched, single, "document {document_id}");
        answers.push(batched);
    }
    assert!(
        batch.keys().all(|answered| document_ids.contains(answered)),
        "the batch answers only documents it was asked about"
    );
    Ok(answers)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batch_answers_every_source_as_the_single_lookup(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, team_id).await?;
    insert_user(&pool, OWNER_WITHOUT_TEAM).await?;
    insert_user(&pool, REQUESTER).await?;
    insert_user(&pool, INBOX_OWNER).await?;
    insert_user(&pool, OTHER_USER).await?;
    // The requester is on the team of `OWNER_WITH_TEAM`.
    let source_ids = SourceIds(vec![REQUESTER.to_string(), team_id.to_string()]);

    let owned = insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, None, None).await?;
    insert_document_entity_access(&pool, owned, REQUESTER, AccessLevel::Owner).await?;
    let granted_below_link =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("PUBLIC"), Some("edit"))
            .await?;
    insert_document_entity_access(&pool, granted_below_link, REQUESTER, AccessLevel::View).await?;
    let team_link =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("TEAM"), Some("comment")).await?;
    let other_team_link =
        insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, Some("TEAM"), Some("comment"))
            .await?;
    let someone_elses = insert_link_shared_document(&pool, OWNER_WITHOUT_TEAM, None, None).await?;
    insert_document_entity_access(&pool, someone_elses, OWNER_WITHOUT_TEAM, AccessLevel::Owner)
        .await?;
    let (_, _, own_inbox_attachment) = insert_attachment_document(&pool, REQUESTER).await;
    let (_, shared_thread, shared_thread_attachment) =
        insert_attachment_document(&pool, INBOX_OWNER).await;
    insert_thread_entity_access(&pool, shared_thread, REQUESTER, AccessLevel::Edit).await;
    let (_, _, unreachable_attachment) = insert_attachment_document(&pool, OTHER_USER).await;
    // A bare document: its owner reads its discussion's attachments without a
    // grant on the document itself.
    let discussed = insert_document(&pool, REQUESTER).await;
    let discussion_attachment =
        insert_discussion_attachment_document(&pool, OWNER_WITHOUT_TEAM, discussed).await?;
    let unknown = Uuid::new_v4();

    let answers = batch_access(
        &pool,
        &[
            owned,
            granted_below_link,
            team_link,
            other_team_link,
            someone_elses,
            own_inbox_attachment,
            shared_thread_attachment,
            unreachable_attachment,
            discussed,
            discussion_attachment,
            unknown,
            // Asked twice: answered once.
            granted_below_link,
        ],
        REQUESTER,
        &source_ids,
    )
    .await?;

    assert_eq!(
        answers,
        vec![
            Some(AccessLevel::Owner),
            Some(AccessLevel::Edit),
            Some(AccessLevel::Comment),
            None,
            None,
            Some(AccessLevel::Edit),
            Some(AccessLevel::View),
            None,
            None,
            Some(AccessLevel::View),
            None,
            Some(AccessLevel::Edit),
        ]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batch_of_owned_documents_is_all_owner(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, REQUESTER).await?;
    let source_ids = SourceIds(vec![REQUESTER.to_string()]);
    let mut owned = Vec::new();
    for _ in 0..3 {
        let document_id = insert_document(&pool, REQUESTER).await;
        insert_document_entity_access(&pool, document_id, REQUESTER, AccessLevel::Owner).await?;
        owned.push(document_id);
    }

    let answers = batch_access(&pool, &owned, REQUESTER, &source_ids).await?;

    assert_eq!(answers, vec![Some(AccessLevel::Owner); 3]);
    Ok(())
}

// ---------------------------------------------------------------------------
// Relationship access never counts an anyone-with-the-link share
// ---------------------------------------------------------------------------

const STRANGER: &str = "macro|stranger@elsewhere.test";

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn relationship_access_never_counts_a_public_link(pool: PgPool) -> anyhow::Result<()> {
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, Uuid::new_v4()).await?;
    let stranger = user(STRANGER);
    let sources = SourceIds(vec![STRANGER.to_string()]);

    let public =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("PUBLIC"), Some("edit")).await?;
    let attachment = insert_discussion_attachment_document(&pool, OWNER_WITH_TEAM, public).await?;
    for (document_id, link_level) in [(public, AccessLevel::Edit), (attachment, AccessLevel::View)]
    {
        // The link opens the document, or its discussion's attachment, for anyone...
        assert_eq!(
            get_document_access(&pool, &document_id, &sources, Some(&stranger)).await?,
            Some(link_level)
        );
        // ...but is no relationship with it.
        assert_eq!(
            get_document_relationship_access(&pool, &document_id, &sources, &stranger).await?,
            None
        );
        assert_eq!(
            get_document_relationship_access(&pool, &document_id, &SourceIds(vec![]), &stranger)
                .await?,
            None
        );
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn relationship_access_keeps_owners_shares_team_grants_and_team_links(
    pool: PgPool,
) -> anyhow::Result<()> {
    let owner_team_id = Uuid::new_v4();
    insert_user(&pool, OWNER_WITH_TEAM).await?;
    add_owner_to_team(&pool, OWNER_WITH_TEAM, owner_team_id).await?;
    let requester = user(REQUESTER);
    let own = SourceIds(vec![REQUESTER.to_string()]);
    let teammate = SourceIds(vec![REQUESTER.to_string(), owner_team_id.to_string()]);
    let relationship = |document_id: Uuid, sources: SourceIds| {
        let pool = pool.clone();
        let requester = requester.clone();
        async move { get_document_relationship_access(&pool, &document_id, &sources, &requester).await }
    };

    let owned =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("PUBLIC"), Some("view")).await?;
    insert_document_entity_access(&pool, owned, REQUESTER, AccessLevel::Owner).await?;
    assert_eq!(
        relationship(owned, own.clone()).await?,
        Some(AccessLevel::Owner)
    );

    // A direct share counts at its own level, not the public link's.
    let shared =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("PUBLIC"), Some("edit")).await?;
    insert_document_entity_access(&pool, shared, REQUESTER, AccessLevel::Comment).await?;
    assert_eq!(
        relationship(shared, own.clone()).await?,
        Some(AccessLevel::Comment)
    );

    let team_granted = insert_link_shared_document(&pool, OWNER_WITH_TEAM, None, None).await?;
    insert_document_entity_access(
        &pool,
        team_granted,
        &owner_team_id.to_string(),
        AccessLevel::View,
    )
    .await?;
    assert_eq!(
        relationship(team_granted, teammate.clone()).await?,
        Some(AccessLevel::View)
    );
    assert_eq!(relationship(team_granted, own.clone()).await?, None);

    let team_linked =
        insert_link_shared_document(&pool, OWNER_WITH_TEAM, Some("TEAM"), Some("comment")).await?;
    assert_eq!(
        relationship(team_linked, teammate).await?,
        Some(AccessLevel::Comment)
    );
    assert_eq!(relationship(team_linked, own.clone()).await?, None);

    // An attachment in the discussion of a document shared with the requester.
    let parent = insert_link_shared_document(&pool, OWNER_WITH_TEAM, None, None).await?;
    insert_document_entity_access(&pool, parent, REQUESTER, AccessLevel::View).await?;
    let attachment = insert_discussion_attachment_document(&pool, OWNER_WITH_TEAM, parent).await?;
    assert_eq!(
        relationship(attachment, own).await?,
        Some(AccessLevel::View)
    );
    Ok(())
}
