use super::*;
use email::domain::mailbox::imap_settings::ImapSettingsAccessRepository;

fn name(raw: &str) -> SenderDisplayName {
    SenderDisplayName::parse(raw).unwrap().unwrap()
}

async fn saved(repo: &PgImapConnections, link: Uuid) -> Option<SenderDisplayName> {
    repo.settings_access(link)
        .await
        .unwrap()
        .unwrap()
        .sender_name
}

/// A name given while connecting is saved when the link activates, survives a
/// reconnect that gives none, and is replaced by one that gives a new name.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connect_name_is_saved_kept_across_reconnects_and_editable(db: PgPool) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let mut request = input(2);
    request.display_name = Some(name("Zoë Ångström"));
    let first = repo
        .reserve(&actor, "owner", &request, &owner_email(), &verification)
        .await
        .unwrap();
    let link = first.binding.link_id;
    // Nothing is shown until the link activates.
    assert_eq!(saved(&repo, link).await, None);
    repo.activate(&repo.lease(&first).await.unwrap())
        .await
        .unwrap();
    assert_eq!(saved(&repo, link).await, Some(name("Zoë Ångström")));

    let mut reconnect = input(4);
    reconnect.link_id = Some(link);
    let attempt = repo
        .reserve(&actor, "owner", &reconnect, &owner_email(), &verification)
        .await
        .unwrap();
    repo.activate(&repo.lease(&attempt).await.unwrap())
        .await
        .unwrap();
    assert_eq!(saved(&repo, link).await, Some(name("Zoë Ångström")));

    let mut renamed = input(5);
    renamed.link_id = Some(link);
    renamed.display_name = Some(name("Zoë"));
    let attempt = repo
        .reserve(&actor, "owner", &renamed, &owner_email(), &verification)
        .await
        .unwrap();
    repo.activate(&repo.lease(&attempt).await.unwrap())
        .await
        .unwrap();
    assert_eq!(saved(&repo, link).await, Some(name("Zoë")));

    repo.set_sender_name(link, Some(&name("O'Brien, \"Pat\"")))
        .await
        .unwrap();
    assert_eq!(saved(&repo, link).await, Some(name("O'Brien, \"Pat\"")));
    repo.set_sender_name(link, None).await.unwrap();
    assert_eq!(saved(&repo, link).await, None);
}

/// Setting a name before the engine has reported any state creates the row;
/// the engine's later reports leave the name alone.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_name_and_engine_reported_state_share_the_row(db: PgPool) {
    let actor = owner(&db).await;
    let repo = PgImapConnections(db.clone());
    let verification = Verification {
        id: Uuid::from_u128(3),
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
    };
    let attempt = repo
        .reserve(&actor, "owner", &input(2), &owner_email(), &verification)
        .await
        .unwrap();
    let link = attempt.binding.link_id;
    repo.activate(&repo.lease(&attempt).await.unwrap())
        .await
        .unwrap();
    sqlx::query!("DELETE FROM email_imap_link_state WHERE link_id = $1", link)
        .execute(&db)
        .await
        .unwrap();
    repo.set_sender_name(link, Some(&name("Ada")))
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE email_imap_link_state SET mailbox_issue = 'credentials_unreadable' WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(saved(&repo, link).await, Some(name("Ada")));
}
