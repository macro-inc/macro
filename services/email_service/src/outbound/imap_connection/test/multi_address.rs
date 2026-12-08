use super::*;
use email_links_core::ports::InboxDirectory;

async fn user(db: &PgPool, email: &str) -> MacroUserIdStr<'static> {
    let id = macro_uuid::generate_uuid_v7();
    let macro_id = MacroUserIdStr::try_from(format!("macro|{email}")).unwrap();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)",
        id,
        macro_id.as_ref(),
        email,
        format!("cus_{id}"),
    )
    .execute(db)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        macro_id.as_ref(),
        email,
        id,
    )
    .execute(db)
    .await
    .unwrap();
    macro_id
}

async fn connect(
    repo: &PgImapConnections,
    actor: &MacroUserIdStr<'_>,
    request: &ImapConnectRequest,
) -> Result<Uuid, ImapConnectionError> {
    let email = repo.preflight(actor, request).await?;
    let verification = Verification {
        id: macro_uuid::generate_uuid_v7(),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let attempt = repo
        .reserve(actor, "owner", request, &email, &verification)
        .await?;
    repo.activate(&repo.lease(&attempt).await?).await
}

struct LinkRow {
    macro_id: String,
    email_address: String,
    provider: Option<String>,
    sync_generation: i64,
    is_sync_active: bool,
}

async fn link(db: &PgPool, id: Uuid) -> LinkRow {
    sqlx::query_as!(
        LinkRow,
        r#"
        SELECT
            macro_id,
            email_address,
            provider::text AS provider,
            sync_generation,
            is_sync_active
        FROM
            email_links
        WHERE
            id = $1
        "#,
        id,
    )
    .fetch_one(db)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_user_links_a_second_and_third_address_as_separate_inboxes(db: PgPool) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());

    let login = connect(&repo, &actor, &input(2)).await.unwrap();
    let second = connect(&repo, &actor, &at(3, "Second@Example.org"))
        .await
        .unwrap();
    assert!(matches!(
        connect(&repo, &actor, &at(4, "third@example.net")).await,
        Err(ImapConnectionError::PaymentRequired)
    ));
    sqlx::query!(
        r#"INSERT INTO "RolesOnUsers" ("userId", "roleId") VALUES ($1, 'professional_subscriber')"#,
        actor.as_ref(),
    )
    .execute(&db)
    .await
    .unwrap();
    let third = connect(&repo, &actor, &at(5, "third@example.net"))
        .await
        .unwrap();

    let links = [login, second, third];
    let mut distinct = links.to_vec();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 3);
    for (id, address) in links.into_iter().zip([
        "owner@example.com",
        "Second@Example.org",
        "third@example.net",
    ]) {
        let row = link(&db, id).await;
        assert_eq!(row.macro_id, actor.as_ref());
        assert_eq!(row.email_address, address);
        assert_eq!(row.provider.as_deref(), Some("IMAP"));
        assert!(row.is_sync_active);
    }
    let attempt_email = sqlx::query_scalar!(
        "SELECT email FROM email_imap_connection_attempts WHERE link_id = $1",
        second,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(attempt_email, "Second@Example.org");

    // Connecting an address the actor already has refreshes that link.
    let again = connect(&repo, &actor, &at(6, "second@example.org"))
        .await
        .unwrap();
    assert_eq!(again, second);
    assert_eq!(link(&db, second).await.sync_generation, 2);

    let mut inboxes = email_links_outbound::PgEmailLinks::new(db.clone())
        .accessible_inboxes(actor.as_ref())
        .await
        .unwrap()
        .into_iter()
        .map(|link| link.id)
        .collect::<Vec<_>>();
    inboxes.sort();
    assert_eq!(inboxes, distinct);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reconnect_keeps_its_link_address_on_the_server(db: PgPool) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let second = connect(&repo, &actor, &at(2, "Second@Example.org"))
        .await
        .unwrap();

    let moved = ImapConnectRequest {
        link_id: Some(second),
        ..at(3, "other@example.org")
    };
    assert!(matches!(
        repo.preflight(&actor, &moved).await,
        Err(ImapConnectionError::Changed)
    ));
    let verification = Verification {
        id: Uuid::from_u128(30),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    assert!(matches!(
        repo.reserve(
            &actor,
            "owner",
            &moved,
            &address("other@example.org"),
            &verification
        )
        .await,
        Err(ImapConnectionError::Changed)
    ));

    let same = ImapConnectRequest {
        link_id: Some(second),
        ..at(4, "second@example.org")
    };
    let stored = repo.preflight(&actor, &same).await.unwrap();
    assert_eq!(stored.0.as_ref(), "Second@Example.org");
    // A verification made for another spelling cannot be bound to it.
    assert!(matches!(
        repo.reserve(
            &actor,
            "owner",
            &same,
            &address("second@example.org"),
            &verification
        )
        .await,
        Err(ImapConnectionError::Changed)
    ));
    let attempt = repo
        .reserve(&actor, "owner", &same, &stored, &verification)
        .await
        .unwrap();
    assert_eq!(attempt.binding.link_id, second);
    assert_eq!(attempt.email.0.as_ref(), "Second@Example.org");
    let row = link(&db, second).await;
    assert_eq!(row.email_address, "Second@Example.org");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_users_links_at_the_address_are_invisible_and_untouched(db: PgPool) {
    let actor = owner(&db).await;
    let other = user(&db, "other@example.com").await;
    let repo = PgImapConnections(db.clone());
    let theirs = connect(&repo, &other, &at(2, "shared@example.net"))
        .await
        .unwrap();
    let their_gmail = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES ($1, $2, 'other', 'gmail@example.net', 'GMAIL')",
        their_gmail,
        other.as_ref(),
    )
    .execute(&db)
    .await
    .unwrap();

    let mine = connect(&repo, &actor, &at(3, "SHARED@example.net"))
        .await
        .unwrap();
    assert_ne!(mine, theirs);
    let mine_gmail_address = connect(&repo, &actor, &at(4, "gmail@example.net"))
        .await
        .unwrap();
    assert_ne!(mine_gmail_address, their_gmail);

    let row = link(&db, theirs).await;
    assert_eq!(row.macro_id, other.as_ref());
    assert_eq!(row.sync_generation, 1);
    assert!(row.is_sync_active);
    assert_eq!(link(&db, mine).await.macro_id, actor.as_ref());
    assert_eq!(link(&db, their_gmail).await.macro_id, other.as_ref());

    // Their link id is not the actor's to reconnect.
    assert!(matches!(
        repo.preflight(
            &actor,
            &ImapConnectRequest {
                link_id: Some(theirs),
                ..at(5, "shared@example.net")
            }
        )
        .await,
        Err(ImapConnectionError::Changed)
    ));
    assert_eq!(link(&db, theirs).await.sync_generation, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_actors_own_or_delegated_link_at_the_address_still_conflicts(db: PgPool) {
    let actor = owner(&db).await;
    let other = user(&db, "other@example.com").await;
    let repo = PgImapConnections(db.clone());
    let delegated = connect(&repo, &other, &at(2, "team@example.net"))
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
        actor.as_ref(),
        other.as_ref(),
        delegated,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES ($1, $2, 'owner', 'Mine@Example.org', 'GMAIL')",
        macro_uuid::generate_uuid_v7(),
        actor.as_ref(),
    )
    .execute(&db)
    .await
    .unwrap();
    for request in [at(3, "team@example.net"), at(4, "mine@example.org")] {
        assert!(matches!(
            repo.preflight(&actor, &request).await,
            Err(ImapConnectionError::ProviderConflict)
        ));
    }
}
