use super::*;

const HOUR: Duration = Duration::from_secs(60 * 60);

/// A link whose removal started `minutes` ago and that the purge has not
/// reached, owned by `owner`.
async fn removing(db: &PgPool, owner: &str, minutes: i32) -> Uuid {
    let link = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider,is_sync_active,disconnect_requested_at)
         VALUES ($1,$2,$3,$4,'GMAIL',false,now() - make_interval(mins => $5))",
        link,
        format!("macro|{owner}@example.com"),
        format!("{owner}-owner-{link}"),
        format!("{owner}-{link}@example.com"),
        minutes
    )
    .execute(db)
    .await
    .unwrap();
    link
}

async fn queue(db: &PgPool, link: Uuid, effect: InboxLifecycleEffect) {
    sqlx::query!(
        "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload) VALUES ($1,$2,$3)",
        macro_uuid::generate_uuid_v7(),
        link,
        serde_json::to_value(effect).unwrap()
    )
    .execute(db)
    .await
    .unwrap();
}

async fn deletes(db: &PgPool, link: Uuid) -> Vec<serde_json::Value> {
    sqlx::query_scalar!(
        "SELECT payload FROM email_mailbox_lifecycle_outbox WHERE link_id = $1 AND payload->>'kind' = 'delete_mailbox'",
        link
    )
    .fetch_all(db)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_resent_delete_comes_due_after_its_wait_and_ends_with_its_link(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    let link = removing(&db, "resent", 5).await;
    queue(
        &db,
        link,
        InboxLifecycleEffect::DeleteMailbox {
            reason: DeletionReason::ManuallyDisabled,
        },
    )
    .await;

    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert_eq!(lease.attempts, 1);
    assert!(lease.queued_for < Duration::from_secs(60));
    repo.finish_effect(&lease, EffectOutcome::Resend { after: HOUR })
        .await
        .unwrap();
    assert_eq!(deletes(&db, link).await.len(), 1);
    assert!(repo.claim_effect(Uuid::now_v7()).await.unwrap().is_none());
    let wait = sqlx::query_scalar!(
        r#"SELECT EXTRACT(EPOCH FROM available_at - now())::float8 AS "wait!" FROM email_mailbox_lifecycle_outbox WHERE link_id = $1"#,
        link
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!((3500.0..=3600.0).contains(&wait), "{wait}");

    sqlx::query!(
        "UPDATE email_mailbox_lifecycle_outbox SET available_at = now() WHERE link_id = $1",
        link
    )
    .execute(&db)
    .await
    .unwrap();
    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert_eq!(lease.attempts, 2);
    sqlx::query!("DELETE FROM email_links WHERE id = $1", link)
        .execute(&db)
        .await
        .unwrap();
    repo.finish_effect(&lease, EffectOutcome::Resend { after: HOUR })
        .await
        .unwrap();
    assert!(deletes(&db, link).await.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_subscription_cleanup_lease_reports_how_long_ago_it_was_queued(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    let link = removing(&db, "cleanup", 45).await;
    queue(
        &db,
        link,
        InboxLifecycleEffect::CleanupMicrosoftWatches {
            grant_generation: 1,
            sync_generation: 2,
            attempt_ids: vec![],
            provider_ids: vec![],
        },
    )
    .await;
    sqlx::query!("UPDATE email_mailbox_lifecycle_outbox SET created_at = now() - interval '40 minutes' WHERE link_id = $1", link)
        .execute(&db)
        .await
        .unwrap();
    let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
    assert!(
        (39 * 60..=41 * 60).contains(&lease.queued_for.as_secs()),
        "{:?}",
        lease.queued_for
    );
    let lease_remaining = sqlx::query_scalar!(
        r#"SELECT EXTRACT(EPOCH FROM lease_until - now())::float8 AS "remaining!" FROM email_mailbox_lifecycle_outbox WHERE id = $1"#,
        lease.id
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(
        lease_remaining >= CLEANUP_ATTEMPT_TIMEOUT.as_secs_f64() + 30.0,
        "claim lease ({lease_remaining}s) must leave headroom past CLEANUP_ATTEMPT_TIMEOUT ({}s)",
        CLEANUP_ATTEMPT_TIMEOUT.as_secs()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stalled_removals_get_one_new_delete_each(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    user(&db, "kept").await;
    let stalled = removing(&db, "kept", 120).await;
    let owner_gone = removing(&db, "gone", 180).await;
    let recent = removing(&db, "recent", 30).await;
    let queued = removing(&db, "queued", 120).await;
    queue(
        &db,
        queued,
        InboxLifecycleEffect::DeleteMailbox {
            reason: DeletionReason::ManuallyDisabled,
        },
    )
    .await;
    let cleaning = removing(&db, "cleaning", 120).await;
    queue(
        &db,
        cleaning,
        InboxLifecycleEffect::CleanupMicrosoftWatches {
            grant_generation: 1,
            sync_generation: 2,
            attempt_ids: vec![],
            provider_ids: vec![],
        },
    )
    .await;
    let imap = removing(&db, "imap", 120).await;
    queue(
        &db,
        imap,
        InboxLifecycleEffect::DisconnectImap {
            sync_generation: 1,
            grant_generation: 1,
        },
    )
    .await;
    let future = removing(&db, "future", 120).await;
    let malformed = removing(&db, "malformed", 120).await;
    for (link, payload) in [
        (future, serde_json::json!({"kind": "future_cleanup"})),
        (malformed, serde_json::json!({"missing_kind": true})),
    ] {
        sqlx::query!(
            "INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload) VALUES ($1,$2,$3)",
            macro_uuid::generate_uuid_v7(),
            link,
            payload
        )
        .execute(&db)
        .await
        .unwrap();
    }
    let syncing = removing(&db, "syncing", 120).await;
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = true WHERE id = $1",
        syncing
    )
    .execute(&db)
    .await
    .unwrap();

    let resumed = repo
        .resume_stalled_removals(HOUR, 100, None)
        .await
        .unwrap()
        .resumed;
    assert_eq!(resumed, vec![owner_gone, stalled]);
    assert_eq!(
        deletes(&db, stalled).await,
        vec![serde_json::json!({"kind": "delete_mailbox", "reason": "ManuallyDisabled"})]
    );
    assert_eq!(
        deletes(&db, owner_gone).await,
        vec![serde_json::json!({"kind": "delete_mailbox", "reason": "UserDeleted"})]
    );
    for link in [recent, cleaning, syncing, imap, future, malformed] {
        assert!(deletes(&db, link).await.is_empty());
    }
    assert_eq!(deletes(&db, queued).await.len(), 1);

    assert!(
        repo.resume_stalled_removals(HOUR, 100, None)
            .await
            .unwrap()
            .resumed
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stalled_removals_resume_one_sweep_at_a_time_and_up_to_the_limit(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    let first = removing(&db, "first", 180).await;
    let second = removing(&db, "second", 120).await;

    let mut sweep = db.begin().await.unwrap();
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended('email_mailbox_lifecycle_resume_stalled_removals',0))")
        .execute(&mut *sweep)
        .await
        .unwrap();
    let after = Some(RemovalCursor {
        requested_at: chrono::DateTime::UNIX_EPOCH,
        link_id: Uuid::nil(),
    });
    let waiting = repo
        .resume_stalled_removals(HOUR, 100, after)
        .await
        .unwrap();
    assert!(waiting.resumed.is_empty());
    assert_eq!(waiting.next, after);
    sweep.rollback().await.unwrap();

    let first_page = repo.resume_stalled_removals(HOUR, 1, None).await.unwrap();
    assert_eq!(first_page.resumed, vec![first]);
    assert_eq!(first_page.next.unwrap().link_id, first);
    let second_page = repo
        .resume_stalled_removals(HOUR, 1, first_page.next)
        .await
        .unwrap();
    assert_eq!(second_page.resumed, vec![second]);
    assert_eq!(second_page.next.unwrap().link_id, second);
    let end = repo
        .resume_stalled_removals(HOUR, 1, second_page.next)
        .await
        .unwrap();
    assert!(end.resumed.is_empty());
    assert!(end.next.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_page_of_retained_deletes_does_not_hide_later_orphans(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    let mut links: Vec<_> = (0..1_002).map(|_| macro_uuid::generate_uuid_v7()).collect();
    links.sort();
    sqlx::query!(
        r#"INSERT INTO email_links(id,macro_id,fusionauth_user_id,email_address,provider,is_sync_active,disconnect_requested_at)
        SELECT id,'macro|' || id || '@example.com',id::text,id || '@example.com','GMAIL',false,'2000-01-01'::timestamptz
        FROM UNNEST($1::uuid[]) AS ids(id)"#,
        &links,
    ).execute(&db).await.unwrap();
    let outbox_ids: Vec<_> = (0..1_000).map(|_| macro_uuid::generate_uuid_v7()).collect();
    sqlx::query!(
        r#"INSERT INTO email_mailbox_lifecycle_outbox(id,link_id,payload)
        SELECT id,link_id,'{"kind":"delete_mailbox","reason":"ManuallyDisabled"}'::jsonb
        FROM UNNEST($1::uuid[],$2::uuid[]) AS queued(id,link_id)"#,
        &outbox_ids,
        &links[..1_000],
    )
    .execute(&db)
    .await
    .unwrap();

    let blocked_page = repo.resume_stalled_removals(HOUR, 100, None).await.unwrap();
    assert!(blocked_page.resumed.is_empty());
    assert_eq!(blocked_page.next.unwrap().link_id, links[999]);

    let recovered = repo
        .resume_stalled_removals(HOUR, 100, blocked_page.next)
        .await
        .unwrap();
    assert_eq!(recovered.resumed, links[1_000..]);
    assert!(recovered.next.is_none());
    assert_eq!(deletes(&db, links[1_000]).await.len(), 1);
    assert_eq!(deletes(&db, links[1_001]).await.len(), 1);

    let revisited = repo.resume_stalled_removals(HOUR, 100, None).await.unwrap();
    assert!(revisited.resumed.is_empty());
    assert_eq!(revisited.next, blocked_page.next);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sweep_skips_a_locked_inbox_and_recovers_it_on_a_later_pass(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    let link = removing(&db, "locked", 120).await;
    let mut held = db.begin().await.unwrap();
    sqlx::query!("SELECT id FROM email_links WHERE id = $1 FOR UPDATE", link)
        .fetch_one(&mut *held)
        .await
        .unwrap();

    let skipped = repo.resume_stalled_removals(HOUR, 100, None).await.unwrap();
    assert!(skipped.resumed.is_empty());
    assert!(skipped.next.is_none());
    assert!(deletes(&db, link).await.is_empty());
    held.rollback().await.unwrap();

    let recovered = repo
        .resume_stalled_removals(HOUR, 100, skipped.next)
        .await
        .unwrap();
    assert_eq!(recovered.resumed, vec![link]);
    assert_eq!(deletes(&db, link).await.len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_expired_or_replaced_cleanup_lease_cannot_report_completion(db: PgPool) {
    let repo = PgMailboxSync::new(db.clone(), email_core::models::UserProvider::Gmail);
    for replaced in [false, true] {
        let link = removing(&db, "stale-cleanup", 45).await;
        queue(
            &db,
            link,
            InboxLifecycleEffect::CleanupMicrosoftWatches {
                grant_generation: 1,
                sync_generation: 1,
                attempt_ids: vec![],
                provider_ids: vec![],
            },
        )
        .await;
        let lease = repo.claim_effect(Uuid::now_v7()).await.unwrap().unwrap();
        sqlx::query!(
            "UPDATE email_mailbox_lifecycle_outbox SET lease_until = CASE WHEN $2 THEN now() + interval '3 minutes' ELSE now() - interval '1 second' END, lease_id = CASE WHEN $2 THEN $3 ELSE lease_id END WHERE id = $1",
            lease.id, replaced, Uuid::now_v7()
        ).execute(&db).await.unwrap();
        assert!(matches!(
            repo.finish_effect(&lease, EffectOutcome::Done).await,
            Err(MailboxError::Stale)
        ));
        assert!(!repo.ready_for_delete(link).await.unwrap());
        assert_eq!(
            sqlx::query_scalar!(
                "SELECT count(*) FROM email_mailbox_lifecycle_outbox WHERE id=$1",
                lease.id
            )
            .fetch_one(&db)
            .await
            .unwrap(),
            Some(1)
        );
        // Retire this fixture so the next case claims its own cleanup.
        sqlx::query!(
            "DELETE FROM email_mailbox_lifecycle_outbox WHERE id=$1",
            lease.id
        )
        .execute(&db)
        .await
        .unwrap();
    }
}
