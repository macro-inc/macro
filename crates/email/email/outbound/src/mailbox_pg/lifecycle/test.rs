use super::*;
use email_api_client_core::models::{MailboxAccess, TokenError};
use email_core::mailbox::claim::StreamClaim;
use email_core::mailbox::credentials::{CredentialHealth, MailboxCredentialHealthRepository};
use email_core::mailbox::schedule::POLL_INTERVALS;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Effects;
impl InboxLifecycleEffects for Effects {
    async fn apply(&self, _: Uuid, _: &InboxLifecycleEffect) -> Result<(), MailboxError> {
        Ok(())
    }
}

struct CountingRemovals {
    repo: PgMailboxSync,
    calls: Arc<AtomicUsize>,
}

impl InboxLifecycleRepository for CountingRemovals {
    async fn snapshot(&self, link: Uuid) -> Result<InboxLifecycleSnapshot, InboxLifecycleError> {
        self.repo.snapshot(link).await
    }

    async fn remove(
        &self,
        actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
        decision: &InboxRemoval,
        reason: DeletionReason,
    ) -> Result<(), InboxLifecycleError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.repo.remove(actor, expected, decision, reason).await
    }

    async fn resync(
        &self,
        actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
    ) -> Result<InboxResync, InboxLifecycleError> {
        self.repo.resync(actor, expected).await
    }

    async fn bindings_for_deleted_user(
        &self,
        owner: &str,
    ) -> Result<Vec<DeletedUserBinding>, InboxLifecycleError> {
        self.repo.bindings_for_deleted_user(owner).await
    }

    async fn ready_for_delete(&self, link: Uuid) -> Result<bool, InboxLifecycleError> {
        self.repo.ready_for_delete(link).await
    }

    async fn claim_effect(&self, lease: Uuid) -> Result<Option<InboxLifecycleLease>, MailboxError> {
        self.repo.claim_effect(lease).await
    }

    async fn finish_effect(
        &self,
        lease: &InboxLifecycleLease,
        outcome: EffectOutcome,
    ) -> Result<(), MailboxError> {
        self.repo.finish_effect(lease, outcome).await
    }

    async fn resume_stalled_removals(
        &self,
        stalled_for: Duration,
        limit: u32,
        after: Option<RemovalCursor>,
    ) -> Result<RemovalSweep, MailboxError> {
        self.repo
            .resume_stalled_removals(stalled_for, limit, after)
            .await
    }
}
fn actor(name: &str) -> InboxActor {
    InboxActor {
        macro_id: MacroUserIdStr::try_from(format!("macro|{name}@example.com")).unwrap(),
        credential_owner: format!("{name}-owner"),
    }
}
/// Creates the account and returns the id its credentials are stored under.
async fn user(db: &PgPool, name: &str) -> Uuid {
    let id = macro_uuid::generate_uuid_v7();
    let actor = actor(name);
    sqlx::query!(
        "INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES ($1,$2,$3,$4)",
        id,
        name,
        format!("{name}@example.com"),
        format!("cus_{name}")
    )
    .execute(db)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id) VALUES ($1,$2,$3)"#,
        actor.macro_id.as_ref(),
        format!("{name}@example.com"),
        id
    )
    .execute(db)
    .await
    .unwrap();
    id
}
async fn shared(db: &PgPool) -> (PgMailboxSync, Uuid, Uuid) {
    shared_for_provider(db, email_core::models::UserProvider::Outlook).await
}

async fn shared_for_provider(
    db: &PgPool,
    provider: email_core::models::UserProvider,
) -> (PgMailboxSync, Uuid, Uuid) {
    let (repo, link) = super::super::test::fixture_for_provider(db, provider).await;
    for name in ["shared", "leaving", "remaining"] {
        user(db, name).await;
    }
    let old = macro_uuid::generate_uuid_v7();
    let replacement = macro_uuid::generate_uuid_v7();
    sqlx::query!("UPDATE email_links SET macro_id = 'macro|shared@example.com',fusionauth_user_id = 'leaving-owner',grant_id = $2 WHERE id = $1",link,old).execute(db).await.unwrap();
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes(macro_id) VALUES ('macro|shared@example.com')"
    )
    .execute(db)
    .await
    .unwrap();
    for (name, grant) in [("leaving", old), ("remaining", replacement)] {
        let actor = actor(name);
        sqlx::query!("INSERT INTO macro_user_links(primary_macro_id,child_macro_id,link_id) VALUES ($1,'macro|shared@example.com',$2)",actor.macro_id.as_ref(),link).execute(db).await.unwrap();
        sqlx::query!("INSERT INTO email_mailbox_custodians(link_id,actor_id,fusionauth_user_id,grant_id,grant_generation,granted_scopes) VALUES ($1,$2,$3,$4,1,'{User.Read,Mail.ReadWrite,Mail.Send}')",link,actor.macro_id.as_ref(),actor.credential_owner,grant).execute(db).await.unwrap();
    }
    (repo, link, replacement)
}

/// A person's own inbox whose current credentials were supplied by another
/// participant: `leaving` connected it last, `remaining` connected it earlier.
async fn held_by_a_delegate(db: &PgPool) -> (PgMailboxSync, Uuid, Uuid) {
    let fixture = shared(db).await;
    sqlx::query!(
        "DELETE FROM promoted_shared_mailboxes WHERE macro_id = 'macro|shared@example.com'"
    )
    .execute(db)
    .await
    .unwrap();
    fixture
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_delegate_holding_the_credentials_is_bound_as_custodian_only(db: PgPool) {
    let (repo, link, _) = held_by_a_delegate(&db).await;

    let bindings = repo
        .bindings_for_deleted_user("leaving-owner")
        .await
        .unwrap();

    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].link_id, link);
    assert_eq!(bindings[0].kind, DeletedUserBindingKind::Custodian);
    assert_eq!(
        bindings[0].actor.macro_id.as_ref(),
        "macro|leaving@example.com"
    );
    assert_eq!(bindings[0].actor.credential_owner, "leaving-owner");
}

/// Deleting the participant whose credentials an inbox syncs with removes
/// that participant and nothing else: the inbox stays with its owner.
async fn assert_deleted_delegate_leaves_the_inbox(db: &PgPool, with_replacement: bool) {
    let (repo, link, replacement) = held_by_a_delegate(db).await;
    let original = sqlx::query_scalar!("SELECT grant_id FROM email_links WHERE id = $1", link)
        .fetch_one(db)
        .await
        .unwrap()
        .unwrap();
    if !with_replacement {
        sqlx::query!("DELETE FROM email_mailbox_custodians WHERE link_id = $1 AND actor_id = 'macro|remaining@example.com'",link)
            .execute(db).await.unwrap();
    }

    InboxLifecycleService::new(repo, Effects)
        .deleted_user("leaving-owner")
        .await
        .unwrap();

    let row = sqlx::query!(
        "SELECT macro_id,is_sync_active,disconnect_requested_at,needs_reauth,grant_id,grant_generation,sync_generation,fusionauth_user_id FROM email_links WHERE id = $1",
        link
    ).fetch_one(db).await.unwrap();
    assert_eq!(row.macro_id, "macro|shared@example.com");
    assert!(row.is_sync_active);
    assert!(row.disconnect_requested_at.is_none());
    assert_eq!(row.needs_reauth, !with_replacement);
    assert_eq!(row.grant_id, with_replacement.then_some(replacement));
    assert_eq!(row.grant_generation, if with_replacement { 1 } else { 2 });
    assert_eq!(row.sync_generation, 2);
    assert_eq!(
        row.fusionauth_user_id,
        if with_replacement {
            "remaining-owner"
        } else {
            "leaving-owner"
        }
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT actor_id FROM email_mailbox_custodians WHERE link_id = $1",
            link
        )
        .fetch_all(db)
        .await
        .unwrap(),
        if with_replacement {
            vec!["macro|remaining@example.com"]
        } else {
            vec![]
        }
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT primary_macro_id FROM macro_user_links WHERE link_id = $1",
            link
        )
        .fetch_all(db)
        .await
        .unwrap(),
        vec!["macro|remaining@example.com"]
    );

    let projections = sqlx::query!(
        "SELECT generation,payload FROM email_projection_outbox WHERE link_id = $1",
        link
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert_eq!(projections.len(), 1);
    assert_eq!(projections[0].generation, 2);
    let event: ProjectionEvent = serde_json::from_value(projections[0].payload.clone()).unwrap();
    if with_replacement {
        assert!(matches!(event, ProjectionEvent::LinkChanged));
    } else {
        assert!(matches!(event, ProjectionEvent::ReauthorizationRequired));
    }

    let effects = sqlx::query_scalar!(
        "SELECT payload FROM email_mailbox_lifecycle_outbox WHERE link_id = $1",
        link
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|payload| serde_json::from_value::<InboxLifecycleEffect>(payload).unwrap())
    .collect::<Vec<_>>();
    assert_eq!(effects.len(), 2);
    assert_eq!(effects.iter().filter(|effect| matches!(effect, InboxLifecycleEffect::AccessRemoved { viewer } if viewer == "macro|leaving@example.com")).count(), 1);
    assert_eq!(effects.iter().filter(|effect| matches!(effect, InboxLifecycleEffect::RevokeMicrosoftGrant { grant_id, generation: 1, owner } if *grant_id == original && owner == "leaving-owner")).count(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_the_delegate_holding_the_credentials_rebinds_the_owners_inbox(db: PgPool) {
    assert_deleted_delegate_leaves_the_inbox(&db, true).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_the_delegate_holding_the_credentials_asks_the_owner_to_reconnect(db: PgPool) {
    assert_deleted_delegate_leaves_the_inbox(&db, false).await;
}

/// Links written before custody was recorded, and Gmail links, have no
/// custodian row; the credential holder alone still does not own the inbox.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_credential_holder_without_custody_has_no_binding_to_anothers_inbox(db: PgPool) {
    let (repo, link, _) = held_by_a_delegate(&db).await;
    sqlx::query!(
        "DELETE FROM email_mailbox_custodians WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let before = repo.snapshot(link).await.unwrap();

    InboxLifecycleService::new(repo.clone(), Effects)
        .deleted_user("leaving-owner")
        .await
        .unwrap();

    assert_eq!(repo.snapshot(link).await.unwrap(), before);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

/// A deleted user who also held a newer provider's credentials keeps the
/// cleanup of their Gmail and Outlook inboxes: that binding is not read.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_newer_providers_custody_does_not_stop_a_deleted_users_cleanup(db: PgPool) {
    let (repo, link, _) = held_by_a_delegate(&db).await;
    sqlx::query("ALTER TYPE email_user_provider_enum ADD VALUE IF NOT EXISTS 'FUTURE_PROVIDER'")
        .execute(&db)
        .await
        .unwrap();
    let newer = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO email_links (id,macro_id,fusionauth_user_id,email_address,provider)
         VALUES ($1,'macro|shared@example.com','leaving-owner','newer@example.com','FUTURE_PROVIDER')",
    )
    .bind(newer)
    .execute(&db)
    .await
    .unwrap();
    let leaving = actor("leaving");
    sqlx::query(
        "INSERT INTO email_mailbox_custodians(link_id,actor_id,fusionauth_user_id,grant_id,grant_generation,granted_scopes)
         VALUES ($1,$2,$3,$4,1,'{}')",
    )
    .bind(newer)
    .bind(leaving.macro_id.as_ref())
    .bind(&leaving.credential_owner)
    .bind(Uuid::now_v7())
    .execute(&db)
    .await
    .unwrap();

    let bindings = repo
        .bindings_for_deleted_user("leaving-owner")
        .await
        .unwrap();
    assert!(!bindings.is_empty());
    assert!(bindings.iter().all(|binding| binding.link_id == link));
}

/// The owner's own deletion disconnects the inbox whether the deletion
/// message is handled before or after the account row is removed.
async fn assert_deleted_owner_is_removed_once(db: &PgPool, account_already_deleted: bool) {
    let (repo, link) = super::super::test::fixture(db).await;
    let owner = user(db, "self").await.to_string();
    let grant = Uuid::now_v7();
    sqlx::query!(
        "UPDATE email_links SET macro_id = 'macro|self@example.com',fusionauth_user_id = $3,grant_id = $2 WHERE id = $1",
        link,
        grant,
        owner
    ).execute(db).await.unwrap();
    sqlx::query!(
        "INSERT INTO email_mailbox_custodians(link_id,actor_id,fusionauth_user_id,grant_id,grant_generation,granted_scopes) VALUES ($1,'macro|self@example.com',$3,$2,1,'{}')",
        link,
        grant,
        owner
    ).execute(db).await.unwrap();
    if account_already_deleted {
        sqlx::query!(r#"DELETE FROM "User" WHERE id = 'macro|self@example.com'"#)
            .execute(db)
            .await
            .unwrap();
    }
    let bindings = repo.bindings_for_deleted_user(&owner).await.unwrap();
    assert_eq!(bindings.len(), 2);
    assert!(bindings.iter().all(|binding| binding.link_id == link
        && binding.actor.macro_id.as_ref() == "macro|self@example.com"));
    let mut kinds: Vec<_> = bindings.iter().map(|binding| binding.kind).collect();
    kinds.sort();
    assert_eq!(
        kinds,
        vec![
            DeletedUserBindingKind::Custodian,
            DeletedUserBindingKind::Owner
        ]
    );

    let mut expected = repo.snapshot(link).await.unwrap();
    expected.disconnecting = true;
    expected.sync_generation += 1;
    expected.custodians.clear();
    let calls = Arc::new(AtomicUsize::new(0));
    let service = InboxLifecycleService::new(
        CountingRemovals {
            repo: repo.clone(),
            calls: calls.clone(),
        },
        Effects,
    );

    service.deleted_user(&owner).await.unwrap();

    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(repo.snapshot(link).await.unwrap(), expected);
    let row = sqlx::query!(
        "SELECT is_sync_active,needs_reauth FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(db)
    .await
    .unwrap();
    assert!(!row.is_sync_active);
    assert!(!row.needs_reauth);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_projection_outbox WHERE link_id = $1",
            link
        )
        .fetch_one(db)
        .await
        .unwrap(),
        Some(0)
    );
    let effects: Vec<InboxLifecycleEffect> = sqlx::query_scalar!(
        "SELECT payload FROM email_mailbox_lifecycle_outbox WHERE link_id = $1",
        link
    )
    .fetch_all(db)
    .await
    .unwrap()
    .into_iter()
    .map(|payload| serde_json::from_value(payload).unwrap())
    .collect();
    assert_eq!(effects.len(), 3);
    assert_eq!(effects.iter().filter(|effect| matches!(effect, InboxLifecycleEffect::AccessRemoved { viewer } if viewer == "macro|self@example.com")).count(), 1);
    assert_eq!(effects.iter().filter(|effect| matches!(effect, InboxLifecycleEffect::RevokeMicrosoftGrant { grant_id, generation: 1, owner: revoked } if *grant_id == grant && *revoked == owner)).count(), 1);
    assert_eq!(
        effects
            .iter()
            .filter(|effect| matches!(
                effect,
                InboxLifecycleEffect::DeleteMailbox {
                    reason: DeletionReason::UserDeleted
                }
            ))
            .count(),
        1
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleted_user_self_custodian_is_removed_once_with_unchanged_state(db: PgPool) {
    assert_deleted_owner_is_removed_once(&db, false).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleted_user_is_removed_once_after_their_account_row_is_gone(db: PgPool) {
    assert_deleted_owner_is_removed_once(&db, true).await;
}

/// An inbox with no custody record (Gmail, or connected before custody was
/// recorded) is still removed with its owner.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_owner_without_custody_still_disconnects_their_inbox(db: PgPool) {
    let (repo, link) = super::super::test::fixture(&db).await;
    let owner = user(&db, "self").await.to_string();
    sqlx::query!(
        "UPDATE email_links SET macro_id = 'macro|self@example.com',fusionauth_user_id = $2 WHERE id = $1",
        link,
        owner
    )
    .execute(&db)
    .await
    .unwrap();

    InboxLifecycleService::new(repo.clone(), Effects)
        .deleted_user(&owner)
        .await
        .unwrap();

    assert!(repo.snapshot(link).await.unwrap().disconnecting);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn leaving_shared_custodian_rebinds_work_and_rejects_old_health_even_with_equal_grant_numbers(
    db: PgPool,
) {
    let (repo, link, replacement) = shared(&db).await;
    sqlx::query!(
        "UPDATE email_sync_streams SET import_started_at = now() - interval '1 hour', import_completed_at = now() - interval '5 minutes', reader_revision = 1 WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let command = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        r#"INSERT INTO email_mailbox_commands(id,link_id,generation,actor_id,intent,status)
        VALUES ($1,$2,1,'macro|shared@example.com','{"kind":"read","value":true}','confirming')"#,
        command,
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let service = InboxLifecycleService::new(repo.clone(), Effects);
    service.remove(&actor("leaving"), link).await.unwrap();
    let row=sqlx::query!("SELECT macro_id,is_sync_active,needs_reauth,grant_id,grant_generation,sync_generation,fusionauth_user_id FROM email_links WHERE id = $1",link).fetch_one(&db).await.unwrap();
    assert_eq!(row.macro_id, "macro|shared@example.com");
    assert!(row.is_sync_active);
    assert!(!row.needs_reauth);
    assert_eq!(row.grant_id, Some(replacement));
    assert_eq!(row.grant_generation, 1);
    assert_eq!(row.sync_generation, 2);
    assert_eq!(row.fusionauth_user_id, "remaining-owner");
    let rebound = sqlx::query!(
        "SELECT status,generation FROM email_mailbox_commands WHERE id = $1",
        command
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        (rebound.status.as_str(), rebound.generation),
        ("pending", 2),
        "a confirming command is never claimed, so it must resume as pending"
    );
    assert!(matches!(
        repo.record(
            MailboxAccess {
                link_id: link,
                grant_generation: 1,
                sync_generation: 1
            },
            CredentialHealth::ReauthorizationRequired
        )
        .await,
        Err(TokenError::ReauthRequired)
    ));
    let rebound_stream = sqlx::query!(
        r#"SELECT import_started_at < now() - interval '30 minutes' AS "started_before!", import_completed_at IS NOT NULL AS "completed!", reader_revision
        FROM email_sync_streams WHERE link_id = $1 AND generation = 2"#,
        link
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(rebound_stream.len(), 1);
    assert!(
        rebound_stream[0].started_before && rebound_stream[0].completed,
        "the import run continues in the new generation, so it must not report completion again"
    );
    assert_eq!(
        rebound_stream[0].reader_revision,
        Some(1),
        "the round continues too, so it keeps the revision it started at"
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT primary_macro_id FROM macro_user_links WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        "macro|remaining@example.com"
    );
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload->>'kind' = 'delete_mailbox'",link).fetch_one(&db).await.unwrap(),Some(0));
}

async fn sync_work_generations(db: &PgPool, link: Uuid) -> (Vec<i64>, Vec<i64>) {
    let streams = sqlx::query_scalar!(
        "SELECT generation FROM email_sync_streams WHERE link_id = $1 ORDER BY generation",
        link
    )
    .fetch_all(db)
    .await
    .unwrap();
    let messages = sqlx::query_scalar!(
        "SELECT generation FROM email_message_reconciliation WHERE link_id = $1 ORDER BY generation",
        link
    )
    .fetch_all(db)
    .await
    .unwrap();
    (streams, messages)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn generation_bumps_delete_superseded_sync_work(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    sqlx::query!(
        "INSERT INTO email_message_reconciliation(link_id,generation,provider_id,is_import) VALUES ($1,1,'queued',false)",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let service = InboxLifecycleService::new(repo.clone(), Effects);

    service.remove(&actor("leaving"), link).await.unwrap();
    assert_eq!(
        sync_work_generations(&db, link).await,
        (vec![2], vec![2]),
        "rebinding carries the work into the new generation and drops the old copy"
    );
    assert!(
        repo.claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
            .await
            .unwrap()
            .into_lease()
            .is_some()
    );

    service.remove(&actor("remaining"), link).await.unwrap();
    let row = sqlx::query!(
        "SELECT is_sync_active,sync_generation FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!row.is_sync_active);
    assert_eq!(row.sync_generation, 3);
    assert_eq!(sync_work_generations(&db, link).await, (vec![], vec![]));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn no_replacement_preserves_the_inbox_and_notifies_remaining_viewers_to_reconnect(
    db: PgPool,
) {
    let (repo, link, _) = shared(&db).await;
    sqlx::query!("DELETE FROM email_mailbox_custodians WHERE link_id = $1 AND actor_id = 'macro|remaining@example.com'",link).execute(&db).await.unwrap();
    InboxLifecycleService::new(repo, Effects)
        .remove(&actor("leaving"), link)
        .await
        .unwrap();
    let row = sqlx::query!(
        "SELECT is_sync_active,needs_reauth,grant_id FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(row.is_sync_active && row.needs_reauth);
    assert_eq!(row.grant_id, None);
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM email_projection_outbox WHERE link_id = $1 AND payload->>'kind' = 'reauthorization_required'",link).fetch_one(&db).await.unwrap(),Some(1));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn final_shared_disconnect_freezes_ingestion_and_keeps_revocation_after_cascade(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    let service = InboxLifecycleService::new(repo.clone(), Effects);
    service.remove(&actor("remaining"), link).await.unwrap();
    service.remove(&actor("leaving"), link).await.unwrap();
    let row = sqlx::query!(
        "SELECT is_sync_active,disconnect_requested_at FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!row.is_sync_active);
    assert!(row.disconnect_requested_at.is_some());
    assert!(
        repo.claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
            .await
            .unwrap()
            .into_lease()
            .is_none()
    );
    sqlx::query!("DELETE FROM email_links WHERE id = $1", link)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload->>'kind' = 'revoke_microsoft_grant'",link).fetch_one(&db).await.unwrap(),Some(2));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_macro_account_releases_only_its_shared_participation(db: PgPool) {
    let (repo, link, replacement) = shared(&db).await;
    // The authentication account deletion may already have cascaded its edge.
    sqlx::query!(r#"DELETE FROM "User" WHERE id = 'macro|leaving@example.com'"#)
        .execute(&db)
        .await
        .unwrap();
    InboxLifecycleService::new(repo, Effects)
        .deleted_user("leaving-owner")
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar!("SELECT grant_id FROM email_links WHERE id = $1", link)
            .fetch_one(&db)
            .await
            .unwrap(),
        Some(replacement)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn inaccessible_mailbox_cannot_be_removed_or_resynced(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    let service = InboxLifecycleService::new(repo, Effects);
    assert!(matches!(
        service.remove(&actor("outsider"), link).await,
        Err(InboxLifecycleError::Forbidden)
    ));
    assert!(matches!(
        service.resync(&actor("outsider"), link).await,
        Err(InboxLifecycleError::Forbidden)
    ));
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn outlook_resync_fences_page_workers_and_never_creates_a_gmail_backfill(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    let old = repo
        .claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
        .await
        .unwrap()
        .into_lease()
        .unwrap();
    sqlx::query!(
        "UPDATE email_sync_streams SET initial_complete = true,attachments_rechecked=true WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let service = InboxLifecycleService::new(repo.clone(), Effects);
    let first = service.resync(&actor("remaining"), link).await.unwrap();
    assert!(!first.already_in_progress);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_sync_streams WHERE link_id=$1 AND attachments_rechecked",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
    let again = service.resync(&actor("remaining"), link).await.unwrap();
    assert!(again.already_in_progress);
    assert_eq!(first.run_id, again.run_id);
    assert!(matches!(
        repo.commit_page(&old, &super::super::test::page(), POLL_INTERVALS)
            .await,
        Err(MailboxError::Stale)
    ));
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_backfill_jobs WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn outlook_resync_starts_a_new_import_run_once(db: PgPool) {
    let telemetry = email_core::telemetry_capture::Telemetry::default();
    let _guard = telemetry.install();
    let (repo, link, _) = shared(&db).await;
    sqlx::query!(
        r#"INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,import_started_at,import_completed_at)
        VALUES ($1,$2,1,'folder_catalog','mail',true,now() - interval '1 day',now() - interval '23 hours')"#,
        macro_uuid::generate_uuid_v7(),
        link
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_sync_streams SET initial_complete = true WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let service = InboxLifecycleService::new(repo.clone(), Effects);

    service.resync(&actor("remaining"), link).await.unwrap();
    let again = service.resync(&actor("remaining"), link).await.unwrap();

    assert!(again.already_in_progress);
    let started = telemetry.events("outlook import started");
    let [(level, fields)] = started.as_slice() else {
        panic!("expected one start, got {started:?}");
    };
    assert_eq!(*level, tracing::Level::INFO);
    assert_eq!(fields["link_id"], link.to_string());
    assert_eq!(fields["sync_generation"], "1");
    let run = sqlx::query!(
        r#"SELECT import_started_at > now() - interval '1 minute' AS "restarted!", import_completed_at
        FROM email_sync_streams WHERE link_id = $1 AND kind = 'folder_catalog'"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(run.restarted);
    assert!(run.import_completed_at.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gmail_resync_commits_the_backfill_with_durable_publication(db: PgPool) {
    let (repo, link, _) = shared_for_provider(&db, email_core::models::UserProvider::Gmail).await;

    let service = InboxLifecycleService::new(repo, Effects);
    let first = service.resync(&actor("remaining"), link).await.unwrap();
    assert!(!first.already_in_progress);
    let again = service.resync(&actor("remaining"), link).await.unwrap();
    assert!(again.already_in_progress);
    assert_eq!(first.run_id, again.run_id);
    assert_eq!(sqlx::query_scalar!("SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload->>'kind' = 'gmail_backfill'",link).fetch_one(&db).await.unwrap(),Some(1));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn subscription_cleanup_precedes_revoke_and_delete_even_with_parallel_publishers(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    sqlx::query!("INSERT INTO email_provider_subscriptions(link_id,generation,provider_id,client_state_hash,expires_at) VALUES($1,1,'watch',decode('1234','hex'),now()+interval '3 days')",link).execute(&db).await.unwrap();
    InboxLifecycleService::new(repo.clone(), Effects)
        .remove(&actor("shared"), link)
        .await
        .unwrap();
    assert!(!repo.ready_for_delete(link).await.unwrap());
    let cleanup = loop {
        let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
        if matches!(
            lease.effect,
            InboxLifecycleEffect::CleanupMicrosoftWatches { .. }
        ) {
            break lease;
        }
        assert!(matches!(
            lease.effect,
            InboxLifecycleEffect::AccessRemoved { .. }
        ));
        repo.finish_effect(&lease, EffectOutcome::Done)
            .await
            .unwrap();
    };
    while let Some(lease) = repo.claim_effect(Uuid::now_v7()).await.unwrap() {
        assert!(matches!(
            lease.effect,
            InboxLifecycleEffect::AccessRemoved { .. }
        ));
        repo.finish_effect(&lease, EffectOutcome::Done)
            .await
            .unwrap();
    }
    repo.finish_effect(&cleanup, EffectOutcome::Done)
        .await
        .unwrap();
    while let Some(lease) = repo.claim_effect(Uuid::now_v7()).await.unwrap() {
        if matches!(lease.effect, InboxLifecycleEffect::DeleteMailbox { .. }) {
            assert!(repo.ready_for_delete(link).await.unwrap());
            return;
        }
        assert!(matches!(
            lease.effect,
            InboxLifecycleEffect::RevokeMicrosoftGrant { .. }
        ));
        assert!(!repo.ready_for_delete(link).await.unwrap());
        repo.finish_effect(&lease, EffectOutcome::Done)
            .await
            .unwrap();
    }
    panic!("disconnect must eventually publish deletion");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn effect_claims_take_due_mailbox_effects_before_gmail_history_and_skip_backed_off_rows(
    db: PgPool,
) {
    let (repo, link) = super::super::test::fixture(&db).await;
    let history = InboxLifecycleEffect::GmailHistory {
        work: email_core::mailbox::gmail_history::HistoryWork::Delete {
            provider_id: "history-due".into(),
        },
    };
    let batch = InboxLifecycleEffect::GmailHistoryBatch {
        work: vec![email_core::mailbox::gmail_history::HistoryWork::Upsert {
            provider_id: "batch-due".into(),
        }],
    };
    let later = InboxLifecycleEffect::AccessRemoved {
        viewer: "later".into(),
    };
    let due = InboxLifecycleEffect::AccessRemoved {
        viewer: "due".into(),
    };
    for (effect, delay) in [
        (later, 3600.0),
        (history, -120.0),
        (batch, -90.0),
        (due, -60.0),
    ] {
        sqlx::query!("INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload,available_at) VALUES($1,$2,$3,now() + make_interval(secs => $4))",Uuid::now_v7(),link,serde_json::to_value(effect).unwrap(),delay).execute(&db).await.unwrap();
    }
    let mut claimed = Vec::new();
    while let Some(lease) = repo.claim_effect(Uuid::now_v7()).await.unwrap() {
        claimed.push(match lease.effect {
            InboxLifecycleEffect::AccessRemoved { viewer } => viewer,
            InboxLifecycleEffect::GmailHistory { .. } => "history".into(),
            InboxLifecycleEffect::GmailHistoryBatch { .. } => "history_batch".into(),
            other => panic!("unexpected effect {other:?}"),
        });
    }
    assert_eq!(claimed, ["due", "history", "history_batch"]);
}

#[test]
fn every_effect_kind_is_understood() {
    let effects = [
        InboxLifecycleEffect::GmailHistory {
            work: email_core::mailbox::gmail_history::HistoryWork::Delete {
                provider_id: "message".into(),
            },
        },
        InboxLifecycleEffect::GmailHistoryBatch {
            work: vec![email_core::mailbox::gmail_history::HistoryWork::Delete {
                provider_id: "message".into(),
            }],
        },
        InboxLifecycleEffect::CleanupMicrosoftWatches {
            grant_generation: 1,
            sync_generation: 1,
            attempt_ids: Vec::new(),
            provider_ids: Vec::new(),
        },
        InboxLifecycleEffect::RevokeMicrosoftGrant {
            grant_id: Uuid::nil(),
            generation: 1,
            owner: "owner".into(),
        },
        InboxLifecycleEffect::DisconnectImap {
            sync_generation: 1,
            grant_generation: 1,
        },
        InboxLifecycleEffect::DeleteMailbox {
            reason: DeletionReason::ManuallyDisabled,
        },
        InboxLifecycleEffect::GmailBackfill {
            job_id: Uuid::nil(),
        },
        InboxLifecycleEffect::AccessRemoved {
            viewer: "viewer".into(),
        },
    ];
    // Exhaustive: a new effect kind fails to compile here until it is named,
    // and the list below must then grow with it.
    fn named(effect: &InboxLifecycleEffect) -> &'static str {
        match effect {
            InboxLifecycleEffect::GmailHistory { .. } => "gmail_history",
            InboxLifecycleEffect::GmailHistoryBatch { .. } => "gmail_history_batch",
            InboxLifecycleEffect::CleanupMicrosoftWatches { .. } => "cleanup_microsoft_watches",
            InboxLifecycleEffect::RevokeMicrosoftGrant { .. } => "revoke_microsoft_grant",
            InboxLifecycleEffect::DisconnectImap { .. } => "disconnect_imap",
            InboxLifecycleEffect::DeleteMailbox { .. } => "delete_mailbox",
            InboxLifecycleEffect::GmailBackfill { .. } => "gmail_backfill",
            InboxLifecycleEffect::AccessRemoved { .. } => "access_removed",
        }
    }
    assert_eq!(
        effects.iter().map(named).collect::<Vec<_>>(),
        UNDERSTOOD_EFFECT_KINDS
    );
    let kinds: Vec<String> = effects
        .iter()
        .map(|effect| {
            serde_json::to_value(effect).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(kinds, UNDERSTOOD_EFFECT_KINDS);
}

/// A newer binary's effect this one cannot decode.
async fn queue_unknown_effect(db: &PgPool, link: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload,available_at) VALUES($1,$2,$3,now() - interval '2 minutes')",
        id,
        link,
        serde_json::json!({ "kind": "a_future_effect" })
    )
    .execute(db)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn effect_claims_never_lease_a_kind_this_binary_does_not_understand(db: PgPool) {
    let (repo, link) = super::super::test::fixture(&db).await;
    let unknown = queue_unknown_effect(&db, link).await;
    let known = InboxLifecycleEffect::AccessRemoved {
        viewer: "known".into(),
    };
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload) VALUES($1,$2,$3)",
        Uuid::now_v7(),
        link,
        serde_json::to_value(known).unwrap()
    )
    .execute(&db)
    .await
    .unwrap();

    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert!(matches!(
        lease.effect,
        InboxLifecycleEffect::AccessRemoved { ref viewer } if viewer == "known"
    ));
    assert!(repo.claim_effect(Uuid::now_v7()).await.unwrap().is_none());
    let untouched = sqlx::query!(
        "SELECT lease_id,attempts FROM email_mailbox_lifecycle_outbox WHERE id = $1",
        unknown
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(untouched.lease_id, None);
    assert_eq!(untouched.attempts, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_mailbox_delete_waits_for_an_effect_this_binary_does_not_understand(db: PgPool) {
    let (repo, link) = super::super::test::fixture(&db).await;
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = false,disconnect_requested_at = now() WHERE id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let unknown = queue_unknown_effect(&db, link).await;
    let delete = InboxLifecycleEffect::DeleteMailbox {
        reason: DeletionReason::ManuallyDisabled,
    };
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload) VALUES($1,$2,$3)",
        Uuid::now_v7(),
        link,
        serde_json::to_value(delete).unwrap()
    )
    .execute(&db)
    .await
    .unwrap();

    assert!(!repo.ready_for_delete(link).await.unwrap());
    assert!(repo.claim_effect(Uuid::now_v7()).await.unwrap().is_none());

    sqlx::query!(
        "DELETE FROM email_mailbox_lifecycle_outbox WHERE id = $1",
        unknown
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(repo.ready_for_delete(link).await.unwrap());
    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert!(matches!(
        lease.effect,
        InboxLifecycleEffect::DeleteMailbox { .. }
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn outlook_resync_drops_the_live_passes_of_the_rounds_it_restarts(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    sqlx::query!(
        "INSERT INTO email_sync_streams (id,link_id,generation,kind,scope_id,initial_complete,position) VALUES ($1,$2,1,'mail_folder_live','folder',true,'live-delta')",
        macro_uuid::generate_uuid_v7(),
        link
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_sync_streams SET initial_complete = true WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let service = InboxLifecycleService::new(repo.clone(), Effects);

    service.resync(&actor("remaining"), link).await.unwrap();

    let kinds = sqlx::query_scalar!(
        "SELECT kind FROM email_sync_streams WHERE link_id = $1 AND scope_id = 'folder'",
        link
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(kinds, ["mail_folder"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_disconnect_behind_a_share_locked_link_fails_fast_then_disconnects(db: PgPool) {
    let (repo, link, _) = shared(&db).await;
    let service = InboxLifecycleService::new(repo, Effects);
    service.remove(&actor("remaining"), link).await.unwrap();
    let queued = sqlx::query_scalar!(
        "SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();

    // A CRM contact population holds the link this way for its whole transaction.
    let mut population = db.begin().await.unwrap();
    sqlx::query!("SELECT id FROM email_links WHERE id=$1 FOR SHARE", link)
        .fetch_one(&mut *population)
        .await
        .unwrap();

    let blocked = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        service.remove(&actor("leaving"), link),
    )
    .await;
    assert!(
        matches!(blocked, Ok(Err(InboxLifecycleError::Contended))),
        "{blocked:?}"
    );
    let row = sqlx::query!(
        "SELECT is_sync_active,disconnect_requested_at FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(row.is_sync_active);
    assert!(row.disconnect_requested_at.is_none());
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1",
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        queued
    );

    population.rollback().await.unwrap();
    service.remove(&actor("leaving"), link).await.unwrap();
    let row = sqlx::query!(
        "SELECT is_sync_active,disconnect_requested_at FROM email_links WHERE id = $1",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!row.is_sync_active);
    assert!(row.disconnect_requested_at.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_imap_resync_reports_and_preserves_the_provider_pause(db: PgPool) {
    let (repo, link, _) = shared_for_provider(&db, email_core::models::UserProvider::Imap).await;

    sqlx::query!(
        r#"
        UPDATE email_sync_streams
        SET provider_retry_at = now() + interval '1 hour',
            next_run_at = now() + interval '1 hour',
            initial_complete = true
        WHERE link_id = $1
        "#,
        link,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_folders (link_id, provider_id, display_name, role, catalog_generation)
        VALUES ($1, 'folder', 'Inbox', 'inbox', 1), ($1, 'archive', 'Archive', 'archive', 1)
        "#,
        link,
    ).execute(&db).await.unwrap();
    sqlx::query!(
        r#"
        INSERT INTO email_sync_streams (
            id, link_id, generation, kind, scope_id, initial_complete, provider_retry_at, next_run_at
        )
        VALUES ($1, $2, 1, 'mail_folder', 'archive', true, now() + interval '2 hours', now() + interval '2 hours')
        "#,
        Uuid::now_v7(),
        link,
    ).execute(&db).await.unwrap();
    let floor = sqlx::query_scalar!(
        "SELECT provider_retry_at FROM email_sync_streams WHERE link_id = $1 AND scope_id = 'folder'",
        link,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(floor.is_some());
    let service = InboxLifecycleService::new(repo.clone(), Effects);
    let requested = service.resync(&actor("remaining"), link).await.unwrap();
    assert_eq!(requested.provider_retry_at, floor);
    let catalog = sqlx::query!(
        r#"
        SELECT provider_retry_at, next_run_at >= provider_retry_at AS "paced!"
        FROM email_sync_streams
        WHERE id = $1
        "#,
        requested.run_id,
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(catalog.provider_retry_at, floor);
    assert!(catalog.paced);
    sqlx::query!(
        "UPDATE email_sync_streams SET provider_retry_at = NULL, initial_complete = true WHERE link_id = $1 AND scope_id <> 'archive'",
        link,
    ).execute(&db).await.unwrap();
    let ready_inbox = service.resync(&actor("remaining"), link).await.unwrap();
    assert!(
        ready_inbox.provider_retry_at.is_none(),
        "a paused Archive must not claim Inbox is paused"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn detaching_last_team_delegate_revokes_shared_crm_consent_only_for_orphaned_team(
    db: PgPool,
) {
    let (repo, link, _) = shared(&db).await;
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    let shared_macro = "macro|shared@example.com";
    let leaving_macro = "macro|leaving@example.com";
    let remaining_macro = "macro|remaining@example.com";

    // Team A has only `leaving`; Team B has `remaining`.
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team A', $3), ($2, 'Team B', $4)",
        team_a,
        team_b,
        leaving_macro,
        remaining_macro
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $3, 'owner'), ($2, $4, 'owner')",
        team_a,
        team_b,
        leaving_macro,
        remaining_macro
    )
    .execute(&db)
    .await
    .unwrap();

    // Enroll the promoted shared inbox in BOTH Team A and Team B with pending work + outbox.
    for team in [team_a, team_b] {
        let inc = Uuid::now_v7();
        let work_id = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled, consent_incarnation)
               VALUES ($1, $2, 'shared', $3, FALSE, $4)"#,
            team,
            shared_macro,
            link,
            inc
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query!(
            "UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND link_id = $2",
            team,
            link
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO crm_email_policy_work
               (team_id, user_id, owner_kind, link_id, consent_incarnation, policy_version, work_id)
               VALUES ($1, $2, 'shared', $3, $4, 1, $5)"#,
            team,
            shared_macro,
            link,
            inc,
            work_id
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO crm_email_backfill_outbox
               (team_id, user_id, owner_kind, mailbox_link_id, link_id, consent_incarnation, policy_version, work_id)
               VALUES ($1, $2, 'shared', $3, $3, $4, 1, $5)"#,
            team,
            shared_macro,
            link,
            inc,
            work_id
        )
        .execute(&db)
        .await
        .unwrap();
    }

    // `leaving` detaches from the shared mailbox (leaving Team A with zero delegates,
    // while `remaining` keeps Team B delegated).
    let service = InboxLifecycleService::new(repo.clone(), Effects);
    service.remove(&actor("leaving"), link).await.unwrap();

    let team_a_enabled = sqlx::query_scalar!(
        "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
        team_a,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let team_b_enabled = sqlx::query_scalar!(
        "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
        team_b,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!team_a_enabled, "orphaned Team A consent must be revoked");
    assert!(
        team_b_enabled,
        "Team B still has a delegate and must stay enabled"
    );

    // An audit entry records the system withdrawal with exact identities for Team A
    // without touching Team B or locking outbox/work rows across SQS publishes.
    let audit = sqlx::query!(
        r#"SELECT actor_kind, actor_user_id, user_id
           FROM crm_email_policy_audit
           WHERE team_id = $1 AND link_id = $2 AND action = 'withdrawn'"#,
        team_a,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(audit.actor_kind, "system");
    assert_eq!(audit.actor_user_id.as_deref(), Some(leaving_macro));
    assert_eq!(audit.user_id, shared_macro);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_email_policy_audit WHERE team_id = $1 AND link_id = $2",
            team_b,
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn detaching_last_team_delegate_revokes_selected_mode_shared_crm_consent_only_for_orphaned_team(
    db: PgPool,
) {
    let (repo, link, _) = shared(&db).await;
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    let shared_macro = "macro|shared@example.com";
    let leaving_macro = "macro|leaving@example.com";
    let remaining_macro = "macro|remaining@example.com";

    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team A', $3), ($2, 'Team B', $4)",
        team_a,
        team_b,
        leaving_macro,
        remaining_macro
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $3, 'owner'), ($2, $4, 'owner')",
        team_a,
        team_b,
        leaving_macro,
        remaining_macro
    )
    .execute(&db)
    .await
    .unwrap();

    for team in [team_a, team_b] {
        let inc = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled, consent_incarnation)
               VALUES ($1, $2, 'shared', $3, FALSE, $4)"#,
            team,
            shared_macro,
            link,
            inc
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO crm_email_rule_revisions
               (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
               VALUES ($1, $2, 'shared', 1, $3, 1, '{"schema_version":1,"include":[]}'::jsonb)"#,
            team,
            shared_macro,
            link
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query!(
            r#"UPDATE crm_email_consent
               SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1
               WHERE team_id = $1 AND link_id = $2"#,
            team,
            link
        )
        .execute(&db)
        .await
        .unwrap();
    }

    let service = InboxLifecycleService::new(repo.clone(), Effects);
    service.remove(&actor("leaving"), link).await.unwrap();

    let team_a_row = sqlx::query!(
        "SELECT enabled, selected_enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
        team_a,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let team_b_row = sqlx::query!(
        "SELECT enabled, selected_enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
        team_b,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!team_a_row.enabled && !team_a_row.selected_enabled);
    assert!(!team_b_row.enabled && team_b_row.selected_enabled);

    let audit = sqlx::query!(
        r#"SELECT actor_kind, actor_user_id, user_id
           FROM crm_email_policy_audit
           WHERE team_id = $1 AND link_id = $2 AND action = 'withdrawn'"#,
        team_a,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(audit.actor_kind, "system");
    assert_eq!(audit.actor_user_id.as_deref(), Some(leaving_macro));
    assert_eq!(audit.user_id, shared_macro);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_email_policy_audit WHERE team_id = $1 AND link_id = $2",
            team_b,
            link
        )
        .fetch_one(&db)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn disconnect_imap_blocks_mailbox_delete_while_non_blocking_effects_do_not(db: PgPool) {
    let (repo, link) =
        super::super::test::fixture_for_provider(&db, email_core::models::UserProvider::Imap).await;
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = false, disconnect_requested_at = now() WHERE id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    for (effect, leased) in [
        (
            InboxLifecycleEffect::DisconnectImap {
                sync_generation: 1,
                grant_generation: 1,
            },
            true,
        ),
        (
            InboxLifecycleEffect::DeleteMailbox {
                reason: DeletionReason::ManuallyDisabled,
            },
            false,
        ),
        (
            InboxLifecycleEffect::GmailHistory {
                work: email_core::mailbox::gmail_history::HistoryWork::Delete {
                    provider_id: "history".into(),
                },
            },
            true,
        ),
        (
            InboxLifecycleEffect::GmailHistoryBatch {
                work: vec![email_core::mailbox::gmail_history::HistoryWork::Delete {
                    provider_id: "history-batch".into(),
                }],
            },
            true,
        ),
        (
            InboxLifecycleEffect::GmailBackfill {
                job_id: Uuid::now_v7(),
            },
            true,
        ),
        (
            InboxLifecycleEffect::AccessRemoved {
                viewer: "macro|viewer@example.com".into(),
            },
            true,
        ),
    ] {
        let lease_id = leased.then(Uuid::now_v7);
        sqlx::query!(
            r#"
            INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload, lease_id, lease_until)
            VALUES ($1, $2, $3, $4, CASE WHEN $4::uuid IS NOT NULL THEN now() + interval '3 minutes' END)
            "#,
            Uuid::now_v7(),
            link,
            serde_json::to_value(effect).unwrap(),
            lease_id,
        )
        .execute(&db)
        .await
        .unwrap();
    }

    assert!(!repo.ready_for_delete(link).await.unwrap());
    assert!(repo.claim_effect(Uuid::now_v7()).await.unwrap().is_none());

    sqlx::query!(
        "DELETE FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload ->> 'kind' = 'disconnect_imap'",
        link
    )
    .execute(&db)
    .await
    .unwrap();

    // Non-blocking effects (gmail_history, gmail_backfill, access_removed) remain
    // on the link but must not block ready_for_delete or claiming delete_mailbox.
    assert!(repo.ready_for_delete(link).await.unwrap());
    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert!(matches!(
        lease.effect,
        InboxLifecycleEffect::DeleteMailbox { .. }
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn effect_claim_and_delete_readiness_stay_index_backed_under_a_gmail_history_backlog(
    db: PgPool,
) {
    let (_, hot_link) =
        super::super::test::fixture_for_provider(&db, email_core::models::UserProvider::Gmail)
            .await;
    let (_, outlook_link) = super::super::test::fixture(&db).await;
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = false, disconnect_requested_at = now() WHERE id = $1",
        hot_link
    )
    .execute(&db)
    .await
    .unwrap();

    // Seed normal queue size first (~10 rows) with blocked Outlook rows and unknown effect.
    for (link, payload, leased) in [
        (
            outlook_link,
            serde_json::to_value(InboxLifecycleEffect::CleanupMicrosoftWatches {
                grant_generation: 1,
                sync_generation: 1,
                attempt_ids: Vec::new(),
                provider_ids: Vec::new(),
            })
            .unwrap(),
            true,
        ),
        (
            outlook_link,
            serde_json::to_value(InboxLifecycleEffect::RevokeMicrosoftGrant {
                grant_id: Uuid::nil(),
                generation: 1,
                owner: "owner".into(),
            })
            .unwrap(),
            false,
        ),
        (
            outlook_link,
            serde_json::to_value(InboxLifecycleEffect::DeleteMailbox {
                reason: DeletionReason::ManuallyDisabled,
            })
            .unwrap(),
            false,
        ),
    ] {
        let lease_id = leased.then(Uuid::now_v7);
        sqlx::query!(
            r#"
            INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload, available_at, lease_id, lease_until)
            VALUES ($1, $2, $3, now() - interval '2 minutes', $4, CASE WHEN $4::uuid IS NOT NULL THEN now() + interval '1 hour' END)
            "#,
            Uuid::now_v7(),
            link,
            payload,
            lease_id,
        )
        .execute(&db)
        .await
        .unwrap();
    }

    // Include normal steady-state gmail_history traffic across other links (~20
    // rows total) before the initial ANALYZE so stale stats match a normal queue.
    let steady_links: Vec<Uuid> = (0..5).map(|_| Uuid::now_v7()).collect();
    let initial_ids: Vec<Uuid> = (0..14).map(|_| Uuid::now_v7()).collect();
    let initial_links: Vec<Uuid> = (0..14)
        .map(|i| steady_links[i % steady_links.len()])
        .collect();
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload, available_at)
        SELECT id, link_id,
            jsonb_build_object('kind', 'gmail_history', 'work', jsonb_build_object('operation', 'upsert', 'provider_id', 'init-' || ord)),
            now() - interval '2 minutes' + make_interval(secs => ord * 0.01)
        FROM unnest($1::uuid[], $2::uuid[]) WITH ORDINALITY AS t(id, link_id, ord)
        "#,
        &initial_ids,
        &initial_links,
    )
    .execute(&db)
    .await
    .unwrap();

    let mut conn = db.acquire().await.unwrap();
    sqlx::raw_sql(
        "ANALYZE email_links; ANALYZE email_mailbox_lifecycle_outbox; \
         ALTER TABLE email_mailbox_lifecycle_outbox SET (autovacuum_enabled = false); \
         SET random_page_cost = 1.1; SET work_mem = '16MB'; SET jit = off; SET statement_timeout = '10s';",
    )
    .execute(&mut *conn)
    .await
    .unwrap();

    // Bulk insert 5,000 mixed gmail_history_batch and legacy gmail_history rows
    // without ANALYZE (stale statistics first).
    let ids: Vec<Uuid> = (0..5000).map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        r#"
        INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload, available_at)
        SELECT id, $1,
            CASE WHEN ord % 10 = 0
                THEN jsonb_build_object('kind', 'gmail_history', 'work', jsonb_build_object('operation', 'delete', 'provider_id', 'm-' || ord))
                ELSE jsonb_build_object('kind', 'gmail_history_batch', 'work', jsonb_build_array(jsonb_build_object('operation', 'delete', 'provider_id', 'b-' || ord)))
            END,
            now() - interval '1 minute' + make_interval(secs => ord * 0.001)
        FROM unnest($2::uuid[]) WITH ORDINALITY AS t(id, ord)
        "#,
        hot_link,
        &ids,
    )
    .execute(&mut *conn)
    .await
    .unwrap();

    let kinds_literal = UNDERSTOOD_EFFECT_KINDS.join(",");
    let claim_exec = format!(
        "EXECUTE claim_plan('{}', '{{{kinds_literal}}}')",
        Uuid::now_v7()
    );
    let ready_exec = format!("EXECUTE ready_plan('{hot_link}', '{{{kinds_literal}}}')");

    for fresh in [false, true] {
        if fresh {
            sqlx::raw_sql("ANALYZE email_mailbox_lifecycle_outbox")
                .execute(&mut *conn)
                .await
                .unwrap();
        }
        sqlx::raw_sql(&format!(
            "PREPARE claim_plan(uuid, text[]) AS {}",
            include_str!("claim_effect.sql")
        ))
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::raw_sql(&format!(
            "PREPARE ready_plan(uuid, text[]) AS {}",
            include_str!("ready_for_delete.sql")
        ))
        .execute(&mut *conn)
        .await
        .unwrap();

        for mode in ["force_custom_plan", "force_generic_plan"] {
            sqlx::query!("SELECT set_config('plan_cache_mode', $1, false)", mode)
                .fetch_one(&mut *conn)
                .await
                .unwrap();

            sqlx::raw_sql("BEGIN").execute(&mut *conn).await.unwrap();
            let claim_plan: serde_json::Value = sqlx::query_scalar(&format!(
                "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {claim_exec}"
            ))
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            sqlx::raw_sql("ROLLBACK").execute(&mut *conn).await.unwrap();

            let claim_root = &claim_plan[0]["Plan"];
            assert!(
                !has_outbox_seq_scan(claim_root),
                "claim_effect seq-scanned outbox (fresh={fresh}, mode={mode}): {claim_plan}"
            );
            assert!(
                !uses_index(claim_root, "email_mailbox_lifecycle_outbox_link"),
                "claim_effect fell back to unfiltered link_id index (fresh={fresh}, mode={mode}): {claim_plan}"
            );
            assert!(
                uses_index(claim_root, "email_mailbox_lifecycle_outbox_claim_v2"),
                "claim_effect did not use v2 claim index (fresh={fresh}, mode={mode}): {claim_plan}"
            );
            let claim_touched = outbox_rows_touched(claim_root);
            assert!(
                claim_touched <= 50,
                "claim_effect touched {claim_touched} rows (fresh={fresh}, mode={mode}): {claim_plan}"
            );

            let ready_plan: serde_json::Value = sqlx::query_scalar(&format!(
                "EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {ready_exec}"
            ))
            .fetch_one(&mut *conn)
            .await
            .unwrap();
            let ready_root = &ready_plan[0]["Plan"];
            assert!(
                !has_outbox_seq_scan(ready_root),
                "ready_for_delete seq-scanned outbox (fresh={fresh}, mode={mode}): {ready_plan}"
            );
            assert!(
                !uses_index(ready_root, "email_mailbox_lifecycle_outbox_link"),
                "ready_for_delete fell back to unfiltered link_id index (fresh={fresh}, mode={mode}): {ready_plan}"
            );
            assert!(
                uses_index(
                    ready_root,
                    "email_mailbox_lifecycle_outbox_prerequisite_links_v2"
                ) || uses_index(ready_root, "email_mailbox_lifecycle_outbox_claim_v2"),
                "ready_for_delete did not use a v2 history-excluding index (fresh={fresh}, mode={mode}): {ready_plan}"
            );
            let ready_touched = outbox_rows_touched(ready_root);
            assert!(
                ready_touched <= 10,
                "ready_for_delete touched {ready_touched} rows (fresh={fresh}, mode={mode}): {ready_plan}"
            );
        }

        sqlx::raw_sql("DEALLOCATE claim_plan; DEALLOCATE ready_plan;")
            .execute(&mut *conn)
            .await
            .unwrap();
    }
}

fn has_outbox_seq_scan(plan: &serde_json::Value) -> bool {
    let is_seq = plan["Node Type"] == "Seq Scan"
        && plan["Relation Name"] == "email_mailbox_lifecycle_outbox";
    is_seq
        || plan["Plans"]
            .as_array()
            .is_some_and(|children| children.iter().any(has_outbox_seq_scan))
}

fn uses_index(plan: &serde_json::Value, name: &str) -> bool {
    plan["Index Name"] == name
        || plan["Plans"]
            .as_array()
            .is_some_and(|children| children.iter().any(|child| uses_index(child, name)))
}

fn outbox_rows_touched(plan: &serde_json::Value) -> u64 {
    let own = if plan["Relation Name"] == "email_mailbox_lifecycle_outbox" {
        (plan["Actual Rows"].as_u64().unwrap_or(0)
            + plan["Rows Removed by Filter"].as_u64().unwrap_or(0))
            * plan["Actual Loops"].as_u64().unwrap_or(0)
    } else {
        0
    };
    own + plan["Plans"].as_array().map_or(0, |children| {
        children.iter().map(outbox_rows_touched).sum::<u64>()
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn effect_claim_sets_bounded_timeouts_and_keeps_lease_on_decode_error(db: PgPool) {
    let (repo, link) = super::super::test::fixture(&db).await;
    sqlx::raw_sql(
        "CREATE FUNCTION require_claim_timeouts() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN \
             IF current_setting('statement_timeout') <> '15s' \
                OR current_setting('lock_timeout') <> '5s' THEN \
                 RAISE EXCEPTION 'unexpected timeouts: statement=%, lock=%', \
                     current_setting('statement_timeout'), current_setting('lock_timeout'); \
             END IF; \
             RETURN NEW; \
         END; \
         $$; \
         CREATE TRIGGER require_claim_timeouts BEFORE UPDATE ON email_mailbox_lifecycle_outbox \
         FOR EACH ROW EXECUTE FUNCTION require_claim_timeouts();",
    )
    .execute(&db)
    .await
    .unwrap();

    let effect = InboxLifecycleEffect::AccessRemoved {
        viewer: "macro|viewer@example.com".into(),
    };
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload) VALUES ($1, $2, $3)",
        id,
        link,
        serde_json::to_value(effect).unwrap()
    )
    .execute(&db)
    .await
    .unwrap();

    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert_eq!(lease.id, id);
    // SET LOCAL must not leak onto pooled connections after commit.
    let session_timeout =
        sqlx::query_scalar!(r#"SELECT current_setting('statement_timeout') AS "timeout!""#)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(session_timeout, "0");

    // A statement timeout (SQLSTATE 57014) surfaces as a retryable database failure
    // and leaves the row unleased so another worker can claim it.
    let timed_out_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload) VALUES ($1, $2, $3)",
        timed_out_id,
        link,
        serde_json::to_value(InboxLifecycleEffect::AccessRemoved {
            viewer: "macro|second@example.com".into(),
        })
        .unwrap()
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::raw_sql(
        "CREATE FUNCTION fail_claim_timeout() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN \
             RAISE EXCEPTION USING ERRCODE = '57014', MESSAGE = 'synthetic statement timeout'; \
         END; \
         $$; \
         CREATE TRIGGER fail_claim_timeout BEFORE UPDATE ON email_mailbox_lifecycle_outbox \
         FOR EACH ROW EXECUTE FUNCTION fail_claim_timeout();",
    )
    .execute(&db)
    .await
    .unwrap();

    let failure = repo.claim_effect(Uuid::now_v7()).await.err();
    assert!(
        matches!(
            &failure,
            Some(MailboxError::Database(DatabaseFailure::Sqlstate(code))) if code == "57014"
        ),
        "{failure:?}"
    );
    let untouched = sqlx::query!(
        "SELECT lease_id, attempts FROM email_mailbox_lifecycle_outbox WHERE id = $1",
        timed_out_id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((untouched.lease_id, untouched.attempts), (None, 0));

    sqlx::raw_sql("DROP TRIGGER fail_claim_timeout ON email_mailbox_lifecycle_outbox")
        .execute(&db)
        .await
        .unwrap();
    let retried = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert_eq!(retried.id, timed_out_id);

    // An understood kind with an undecodable payload commits its lease and attempts
    // before decoding so pollers wait out the 3-minute lease instead of spin-looping.
    let malformed_id = Uuid::now_v7();
    let bad_lease_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload) VALUES ($1, $2, $3)",
        malformed_id,
        link,
        serde_json::json!({ "kind": "gmail_history" })
    )
    .execute(&db)
    .await
    .unwrap();
    assert!(matches!(
        repo.claim_effect(bad_lease_id).await,
        Err(MailboxError::Persistence)
    ));
    let leased = sqlx::query!(
        "SELECT lease_id, lease_until, attempts FROM email_mailbox_lifecycle_outbox WHERE id = $1",
        malformed_id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((leased.lease_id, leased.attempts), (Some(bad_lease_id), 1));
    assert!(leased.lease_until.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn gmail_history_batch_is_skipped_by_older_builds_claimed_by_new_and_cleared_on_disconnect(
    db: PgPool,
) {
    use email_core::mailbox::gmail_history::HistoryWork;

    let (repo, link) =
        super::super::test::fixture_for_provider(&db, email_core::models::UserProvider::Gmail)
            .await;

    let batch_work = vec![
        HistoryWork::Upsert {
            provider_id: "batch-1".into(),
        },
        HistoryWork::Delete {
            provider_id: "batch-2".into(),
        },
    ];
    let batch_id = Uuid::now_v7();
    let legacy_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload, available_at) VALUES ($1, $2, $3, now() - interval '2 minutes')",
        batch_id,
        link,
        serde_json::to_value(InboxLifecycleEffect::GmailHistoryBatch {
            work: batch_work.clone(),
        })
        .unwrap()
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload, available_at) VALUES ($1, $2, $3, now() - interval '1 minute')",
        legacy_id,
        link,
        serde_json::to_value(InboxLifecycleEffect::GmailHistory {
            work: HistoryWork::Labels {
                provider_id: "legacy-1".into(),
            },
        })
        .unwrap()
    )
    .execute(&db)
    .await
    .unwrap();

    // An older build's UNDERSTOOD_EFFECT_KINDS omits gmail_history_batch: it claims
    // the legacy row and leaves gmail_history_batch unleased instead of losing it.
    let older_kinds: [&str; 7] = [
        "gmail_history",
        "cleanup_microsoft_watches",
        "revoke_microsoft_grant",
        "disconnect_imap",
        "delete_mailbox",
        "gmail_backfill",
        "access_removed",
    ];
    let old_claim = sqlx::query_file!(
        "src/mailbox_pg/lifecycle/claim_effect.sql",
        Uuid::now_v7(),
        &older_kinds as &[&str],
    )
    .fetch_optional(&db)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(old_claim.id, legacy_id);
    let old_second = sqlx::query_file!(
        "src/mailbox_pg/lifecycle/claim_effect.sql",
        Uuid::now_v7(),
        &older_kinds as &[&str],
    )
    .fetch_optional(&db)
    .await
    .unwrap();
    assert!(old_second.is_none());
    let untouched = sqlx::query!(
        "SELECT lease_id, attempts FROM email_mailbox_lifecycle_outbox WHERE id = $1",
        batch_id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!((untouched.lease_id, untouched.attempts), (None, 0));

    // The new build claims and decodes the batch cleanly.
    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert_eq!(lease.id, batch_id);
    assert!(
        matches!(lease.effect, InboxLifecycleEffect::GmailHistoryBatch { ref work } if work == &batch_work)
    );
    repo.finish_effect(&lease, EffectOutcome::Done)
        .await
        .unwrap();

    // Disconnect deletes both legacy gmail_history and batched gmail_history_batch rows.
    for effect in [
        InboxLifecycleEffect::GmailHistory {
            work: HistoryWork::Delete {
                provider_id: "frozen-legacy".into(),
            },
        },
        InboxLifecycleEffect::GmailHistoryBatch {
            work: vec![HistoryWork::Delete {
                provider_id: "frozen-batch".into(),
            }],
        },
    ] {
        sqlx::query!(
            "INSERT INTO email_mailbox_lifecycle_outbox (id, link_id, payload) VALUES ($1, $2, $3)",
            Uuid::now_v7(),
            link,
            serde_json::to_value(effect).unwrap(),
        )
        .execute(&db)
        .await
        .unwrap();
    }

    let snapshot = repo.snapshot(link).await.unwrap();
    let owner_actor = InboxActor {
        macro_id: macro_user_id::user_id::MacroUserIdStr::try_from(snapshot.owner.clone()).unwrap(),
        credential_owner: snapshot.credential_owner.clone(),
    };
    repo.remove(
        &owner_actor,
        &snapshot,
        &InboxRemoval::Disconnect,
        DeletionReason::ManuallyDisabled,
    )
    .await
    .unwrap();

    let remaining_history = sqlx::query_scalar!(
        "SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload ->> 'kind' IN ('gmail_history', 'gmail_history_batch')",
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(remaining_history, Some(0));
}

mod recovery;
