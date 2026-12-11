use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn thread_exclusion_is_retroactive_and_population_cannot_restore_it(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let thread =
        insert_interaction(&pool, link, "person@client.example.com", Utc::now(), true).await?;
    deliver(&repo, team, link, "person@client.example.com").await?;
    let company = fetch_company_for_domain(&pool, team, "client.example.com")
        .await?
        .unwrap();
    let history = fetch_company_interactions(&pool, company).await?;
    assert!(allowed(&pool, team, thread).await?);
    for _ in 0..2 {
        repo.change_email_privacy(
            team,
            OWNER,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::SetThreadExclusion {
                thread_id: thread,
                excluded: true,
            },
        )
        .await?;
    }
    assert!(!allowed(&pool, team, thread).await?);
    assert_eq!(
        interaction_parity::scan(&pool, team, link, "person@client.example.com").await?,
        (None, None, None)
    );
    deliver(&repo, team, link, "person@client.example.com").await?;
    assert!(!allowed(&pool, team, thread).await?);
    assert_eq!(count_contacts(&pool, company).await?, 1);
    assert_eq!(fetch_company_hidden(&pool, company).await?, Some(false));
    assert_eq!(fetch_company_interactions(&pool, company).await?, history);
    let listed = repo.excluded_email_threads(team, OWNER, None, None).await?;
    assert_eq!(listed.threads.len(), 1);
    assert_eq!(listed.threads[0].thread_id, thread);
    assert_eq!(listed.threads[0].link_id, link);
    assert!(listed.next_cursor.is_none());
    assert!(
        repo.excluded_email_threads(team, OWNER, Some(thread), None)
            .await?
            .threads
            .is_empty()
    );
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetThreadExclusion {
            thread_id: thread,
            excluded: false,
        },
    )
    .await?;
    assert!(allowed(&pool, team, thread).await?);
    assert!(
        repo.excluded_email_threads(team, OWNER, None, None)
            .await?
            .threads
            .is_empty()
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_email_backfill_outbox WHERE team_id = $1 AND user_id = $2",
            team,
            OWNER
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    // Restoration does not override other privacy rules.
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::AddDomain {
            scope: EmailBlockScope::Personal,
            domain: "client.example.com".into(),
        },
    )
    .await?;
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetThreadExclusion {
            thread_id: thread,
            excluded: false,
        },
    )
    .await?;
    assert!(!allowed(&pool, team, thread).await?);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn thread_exclusion_does_not_affect_teammates_copy_and_is_owner_only(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let other = "macro|member@example.com";
    interaction_parity::insert_member(&pool, team, other).await?;
    let other_link = insert_email_link(&pool, other, "member@example.com").await?;
    consent_to_mailbox(&pool, team, other_link).await?;
    let mine =
        insert_interaction(&pool, link, "person@client.example.com", Utc::now(), true).await?;
    let theirs = insert_interaction(
        &pool,
        other_link,
        "person@client.example.com",
        Utc::now(),
        true,
    )
    .await?;
    // Matching provider IDs do not combine independently owned mailbox copies.
    sqlx::query!(
        "UPDATE email_threads SET provider_id = 'same-conversation' WHERE id = ANY($1)",
        &[mine, theirs]
    )
    .execute(&pool)
    .await?;
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetThreadExclusion {
            thread_id: mine,
            excluded: true,
        },
    )
    .await?;
    assert!(!allowed(&pool, team, mine).await?);
    assert!(allowed(&pool, team, theirs).await?);
    assert!(
        repo.excluded_email_threads(team, other, None, None)
            .await?
            .threads
            .is_empty()
    );
    for excluded in [true, false] {
        assert!(
            repo.change_email_privacy(
                team,
                other,
                &EmailPolicyActor::member(),
                EmailPrivacyChange::SetThreadExclusion {
                    thread_id: mine,
                    excluded
                }
            )
            .await
            .is_err()
        );
        assert!(
            repo.change_email_privacy(
                team,
                OWNER,
                &EmailPolicyActor::member(),
                EmailPrivacyChange::SetThreadExclusion {
                    thread_id: theirs,
                    excluded
                }
            )
            .await
            .is_err()
        );
    }
    assert!(!allowed(&pool, team, mine).await?);
    assert!(allowed(&pool, team, theirs).await?);
    sqlx::query!("DELETE FROM email_threads WHERE id = $1", mine)
        .execute(&pool)
        .await?;
    assert!(
        repo.excluded_email_threads(team, OWNER, None, None)
            .await?
            .threads
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn excluded_threads_are_paged_by_id_and_removed_with_membership(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    let ids: Vec<Uuid> = (0..55).map(|_| Uuid::now_v7()).collect();
    sqlx::query!(
        "INSERT INTO email_threads (id, link_id) SELECT id, $2 FROM unnest($1::uuid[]) id",
        &ids,
        link
    )
    .execute(&pool)
    .await?;
    sqlx::query!("INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id) SELECT $1, $2, $3, id FROM unnest($4::uuid[]) id", team, OWNER, link, &ids).execute(&pool).await?;
    let first = repo.excluded_email_threads(team, OWNER, None, None).await?;
    assert_eq!(first.threads.len(), 50);
    let second = repo
        .excluded_email_threads(team, OWNER, first.next_cursor, None)
        .await?;
    assert_eq!(second.threads.len(), 5);
    let target = second.threads[4].thread_id;
    let exact = repo
        .excluded_email_threads(team, OWNER, None, Some(target))
        .await?;
    assert_eq!(exact.threads.len(), 1);
    assert_eq!(exact.threads[0].thread_id, target);
    assert!(exact.next_cursor.is_none());
    let foreign = repo
        .excluded_email_threads(Uuid::now_v7(), OWNER, None, Some(target))
        .await?;
    assert!(foreign.threads.is_empty());
    assert!(second.next_cursor.is_none());
    let listed: Vec<_> = first
        .threads
        .into_iter()
        .chain(second.threads)
        .map(|thread| thread.thread_id)
        .collect();
    let mut expected = ids;
    expected.sort();
    assert_eq!(listed, expected);
    sqlx::query!(
        "DELETE FROM team_user WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.excluded_email_threads(team, OWNER, None, None)
            .await?
            .threads
            .is_empty()
    );
    Ok(())
}

/// CR r4852282987: `MailboxRemovalRepository::remove` must recheck non-admin
/// ownership against the current consent owner inside its transaction, refusing
/// a plain member if an admin re-enrolled and stopped a promoted former-secondary
/// mailbox as `'shared'`, while keeping self-service removal while the `'member'`
/// grant still owns the link.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mailbox_removal_rechecks_current_consent_owner_inside_transaction_after_shared_reenrollment(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{count_team_contacts, seed_member};
    use crm_core::email_privacy::EmailPrivacyWriteOptions;
    use crm_core::mailbox_removal::{
        RemovalCommand, RemovalError, RemovalPreview, RemovalScope,
        service::MailboxRemovalRepository,
    };

    let (repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|self-remove@org.example";
    seed_member(&pool, team, member, "member").await?;
    let sec_link = insert_email_link(&pool, member, "handoff@sub.example").await?;

    repo.change_email_privacy_with_options(
        team,
        member,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: false,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(sec_link),
        },
    )
    .await?;
    insert_interaction(&pool, sec_link, "prospect@example.org", Utc::now(), true).await?;
    deliver(&repo, team, sec_link, "prospect@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Promote sec_link (revokes member consent while keeping owner_kind = 'member').
    let shared_macro = "macro|handoff@sub.example";
    let shared_uid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'handoff@sub.example', $2)",
    )
    .bind(shared_uid)
    .bind(shared_macro)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'handoff@sub.example', $2)"#,
    )
    .bind(shared_macro)
    .bind(shared_uid)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)")
        .bind(shared_macro)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE email_links SET macro_id = $1 WHERE id = $2")
        .bind(shared_macro)
        .bind(sec_link)
        .execute(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
    )
    .bind(OWNER)
    .bind(shared_macro)
    .bind(sec_link)
    .execute(&pool)
    .await?;

    // Member previews removal while their withdrawn 'member' consent row still owns sec_link.
    let stale_mailbox = repo
        .shared_mailbox(team, sec_link)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
        .expect("member mailbox row");
    assert!(!stale_mailbox.is_shared_inbox);
    let qualified = repo
        .qualify(team, sec_link, false)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let preview = RemovalPreview::new(stale_mailbox.clone(), &qualified);

    // Before `remove` runs, admin OWNER re-enrolls sec_link as 'shared' and stops sharing.
    for enabled in [true, false] {
        repo.change_email_privacy_with_options(
            team,
            OWNER,
            &EmailPolicyActor::member(),
            EmailPrivacyWriteOptions {
                allow_multi_inbox: true,
                caller_is_admin: true,
            },
            EmailPrivacyChange::SetConsent {
                enabled,
                link_id: Some(sec_link),
            },
        )
        .await?;
    }

    let member_scope = RemovalScope {
        team_id: team,
        actor: member.into(),
        admin: false,
    };
    let res = repo
        .remove(
            &member_scope,
            &stale_mailbox,
            &RemovalCommand {
                link_id: sec_link,
                revision: preview.revision,
                request_key: Uuid::now_v7(),
            },
        )
        .await;
    assert!(
        matches!(
            res,
            Err(RemovalError::MailboxUnavailable | RemovalError::PermissionRequired)
        ),
        "non-admin member must be denied after shared re-enrollment replaced consent owner, got {res:?}"
    );
    Ok(())
}

/// CR r4852283071: When no `crm_email_consent` row currently exists (e.g. a
/// promoted former-secondary mailbox after the original member left the team),
/// `MailboxRemovalRepository::remove` must serialize on `email_links` against
/// first-time shared enrollment and refuse with `StillSharing` if enrollment commits first.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mailbox_removal_serializes_with_first_time_shared_consent_enrollment_when_consent_row_absent(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{count_team_contacts, seed_member, single_conn_pool};
    use crm_core::email_privacy::EmailPrivacyWriteOptions;
    use crm_core::mailbox_removal::{
        RemovalCommand, RemovalError, RemovalPreview, RemovalScope,
        service::MailboxRemovalRepository,
    };
    use std::time::Duration;

    let (repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|left-sec@org.example";
    seed_member(&pool, team, member, "member").await?;
    let sec_link = insert_email_link(&pool, member, "enroll-race@sub.example").await?;

    repo.change_email_privacy_with_options(
        team,
        member,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: false,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(sec_link),
        },
    )
    .await?;
    insert_interaction(&pool, sec_link, "client@example.org", Utc::now(), true).await?;
    deliver(&repo, team, sec_link, "client@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Promote sec_link, attach admin OWNER, and delete `member` from team_user
    // (which cascade-deletes the `crm_email_consent` row while sources remain).
    let shared_macro = "macro|enroll-race@sub.example";
    let shared_uid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'enroll-race@sub.example', $2)",
    )
    .bind(shared_uid)
    .bind(shared_macro)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'enroll-race@sub.example', $2)"#,
    )
    .bind(shared_macro)
    .bind(shared_uid)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)")
        .bind(shared_macro)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE email_links SET macro_id = $1 WHERE id = $2")
        .bind(shared_macro)
        .bind(sec_link)
        .execute(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
    )
    .bind(OWNER)
    .bind(shared_macro)
    .bind(sec_link)
    .execute(&pool)
    .await?;
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(member)
        .execute(&pool)
        .await?;

    let consent_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(sec_link)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        consent_rows, 0,
        "consent row must be absent before first-time shared enrollment"
    );

    let admin_scope = RemovalScope {
        team_id: team,
        actor: OWNER.into(),
        admin: true,
    };
    let mailbox = repo
        .shared_mailbox(team, sec_link)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
        .expect("admin removal mailbox row");
    let qualified = repo
        .qualify(team, sec_link, true)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let preview = RemovalPreview::new(mailbox.clone(), &qualified);

    let remove_pool = single_conn_pool(&pool).await?;
    {
        let mut c = remove_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(993071)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW email_links AS
               SELECT * FROM public.email_links
               WHERE (SELECT count(*) >= 0 FROM pg_advisory_unlock_all())"#,
        )
        .execute(&mut *c)
        .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW crm_companies AS
               SELECT * FROM public.crm_companies
               WHERE (SELECT count(*) >= 0 FROM pg_advisory_unlock_all())"#,
        )
        .execute(&mut *c)
        .await?;
    }
    let remove_repo = CompaniesRepositoryImpl::new(remove_pool.clone());

    let mut tx_enroll = pool.begin().await?;
    sqlx::query("SELECT id FROM public.email_links WHERE id = $1 FOR SHARE")
        .bind(sec_link)
        .fetch_one(&mut *tx_enroll)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(993071)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(993071)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let cmd = RemovalCommand {
        link_id: sec_link,
        revision: preview.revision,
        request_key: Uuid::now_v7(),
    };
    let scope_run = admin_scope.clone();
    let mailbox_run = mailbox.clone();
    let remove_task =
        tokio::spawn(async move { remove_repo.remove(&scope_run, &mailbox_run, &cmd).await });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;
    sqlx::query(
        "INSERT INTO public.crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(sec_link)
    .execute(&mut *tx_enroll)
    .await?;
    tx_enroll.commit().await?;

    let res = tokio::time::timeout(Duration::from_secs(10), remove_task).await??;
    remove_pool.close().await;
    assert!(
        matches!(res, Err(RemovalError::StillSharing)),
        "remove must serialize on email_links and refuse StillSharing after first-time enrollment, got {res:?}"
    );
    Ok(())
}

/// CR r4852283000: Ordinary `depopulate_link_in_team` must not delete a newer
/// `crm_email_teardown_queue` token that was minted after teardown began.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ordinary_depopulate_does_not_delete_newer_teardown_token_minted_after_qualify(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::companies_repo::ContactWriteGate;
    use std::sync::Arc;
    use std::time::Duration;

    let (mut repo, team, link) = setup(&pool).await?;
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(link),
        },
    )
    .await?;
    insert_interaction(&pool, link, "c1@example.org", Utc::now(), true).await?;
    deliver(&repo, team, link, "c1@example.org").await?;
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetConsent {
            enabled: false,
            link_id: Some(link),
        },
    )
    .await?;

    let gate = Arc::new(ContactWriteGate::default());
    repo.before_teardown_locks_people = Some(gate.clone());
    let repo_run = repo.clone();
    let task = tokio::spawn(async move { repo_run.depopulate_link_in_team(&team, &link).await });

    tokio::time::timeout(Duration::from_secs(10), gate.entered.notified()).await?;
    // Simulate a newer revocation token inserted while consent is inactive after teardown qualified.
    let newer_token: i64 = sqlx::query_scalar(
        r#"INSERT INTO crm_email_teardown_queue (team_id, link_id)
           VALUES ($1, $2)
           ON CONFLICT (team_id, link_id) DO UPDATE
               SET token = nextval(pg_get_serial_sequence('public.crm_email_teardown_queue', 'token'))
           RETURNING token"#,
    )
    .bind(team)
    .bind(link)
    .fetch_one(&pool)
    .await?;
    gate.resume.notify_one();
    tokio::time::timeout(Duration::from_secs(10), task).await???;

    let remaining: Option<i64> = sqlx::query_scalar(
        "SELECT token FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(link)
    .fetch_optional(&pool)
    .await?;
    assert_eq!(
        remaining,
        Some(newer_token),
        "depopulate_link_in_team must not delete a newer cleanup token it did not process"
    );
    Ok(())
}

/// CR r4852283079: If a member leaves a team, rejoins, and re-enrolls a secondary
/// mailbox (contributing a contact, even if they subsequently stop sharing and
/// choose Keep) before the delayed `DepopulateCrmForUser` cleanup runs, the old
/// departure cleanup must preserve the re-enrolled secondary mailbox's contact,
/// while still tearing down secondary-mailbox contacts on an actual departure.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stale_user_delete_cleanup_preserves_reenrolled_secondary_mailbox_contributions(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{count_team_contacts, seed_member};
    use crm_core::email_privacy::EmailPrivacyWriteOptions;

    let (repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|rejoin-sec@org.example";
    seed_member(&pool, team, member, "member").await?;
    let sec_link = insert_email_link(&pool, member, "sec@sub.example").await?;

    repo.change_email_privacy_with_options(
        team,
        member,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: false,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(sec_link),
        },
    )
    .await?;
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(member)
        .execute(&pool)
        .await?;

    // Before the old departure job runs, member rejoins, re-enrolls sec_link, and contributes a contact!
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')")
        .bind(team)
        .bind(member)
        .execute(&pool)
        .await?;
    repo.change_email_privacy_with_options(
        team,
        member,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: false,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(sec_link),
        },
    )
    .await?;
    insert_interaction(&pool, sec_link, "rejoined@example.org", Utc::now(), true).await?;
    deliver(&repo, team, sec_link, "rejoined@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Delayed departure worker runs for the old departure: must NOT delete the new contribution!
    repo.depopulate_departed_member_link_in_team(&team, member, &sec_link)
        .await?;
    assert_eq!(
        count_team_contacts(&pool, team).await?,
        1,
        "superseded departure job must preserve re-enrolled secondary mailbox contact"
    );

    // Now the member actually departs without rejoining: departure cleanup removes the contact.
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(member)
        .execute(&pool)
        .await?;
    repo.depopulate_departed_member_link_in_team(&team, member, &sec_link)
        .await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 0);
    Ok(())
}

/// CR r4852283100: If physical `email_links` purge commits between candidate
/// collection and `FOR KEY SHARE` inside `team_user_05_enqueue_promoted_member_crm_teardown`,
/// the trigger must insert teardown tokens only for surviving locked links rather
/// than failing `DELETE FROM team_user` on `crm_email_teardown_queue_link_id_fkey`.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_departure_trigger_skips_promoted_link_purged_before_lock_acquisition(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{seed_member, single_conn_pool};
    use crm_core::email_privacy::EmailPrivacyWriteOptions;
    use std::time::Duration;

    let (repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|purge-race@org.example";
    seed_member(&pool, team, member, "member").await?;
    let sec_link = insert_email_link(&pool, member, "purging@sub.example").await?;

    repo.change_email_privacy_with_options(
        team,
        member,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: false,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(sec_link),
        },
    )
    .await?;

    let shared_macro = "macro|purging@sub.example";
    let shared_uid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'purging@sub.example', $2)",
    )
    .bind(shared_uid)
    .bind(shared_macro)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'purging@sub.example', $2)"#,
    )
    .bind(shared_macro)
    .bind(shared_uid)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)")
        .bind(shared_macro)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE email_links SET macro_id = $1 WHERE id = $2")
        .bind(shared_macro)
        .bind(sec_link)
        .execute(&pool)
        .await?;

    let leave_pool = single_conn_pool(&pool).await?;
    {
        let mut c = leave_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(993100)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW crm_email_consent AS
               SELECT * FROM public.crm_email_consent
               WHERE (SELECT count(*) >= 0 FROM pg_advisory_unlock_all())"#,
        )
        .execute(&mut *c)
        .await?;
    }

    let mut tx_purge = pool.begin().await?;
    sqlx::query("DELETE FROM public.email_links WHERE id = $1")
        .bind(sec_link)
        .execute(&mut *tx_purge)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(993100)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(993100)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let leave_pool_run = leave_pool.clone();
    let leave_task = tokio::spawn(async move {
        sqlx::query("DELETE FROM public.team_user WHERE team_id = $1 AND user_id = $2")
            .bind(team)
            .bind(member)
            .execute(&leave_pool_run)
            .await
    });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;
    tx_purge.commit().await?;

    let res = tokio::time::timeout(Duration::from_secs(10), leave_task).await??;
    leave_pool.close().await;
    assert!(
        res.is_ok(),
        "DELETE FROM team_user must succeed even when promoted link is purged mid-trigger, got {res:?}"
    );
    Ok(())
}

/// Stores the owner's copy of one conversation in `link`: a sent message to
/// `email` carrying the conversation's `global_id`.
async fn insert_conversation_copy(
    pool: &PgPool,
    link: Uuid,
    email: &str,
    global_id: &str,
    at: chrono::DateTime<Utc>,
) -> anyhow::Result<Uuid> {
    let thread = insert_interaction(pool, link, email, at, true).await?;
    sqlx::query("UPDATE email_messages SET global_id = $2 WHERE thread_id = $1")
        .bind(thread)
        .bind(global_id)
        .execute(pool)
        .await?;
    Ok(thread)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn thread_exclusion_covers_the_owners_copy_of_the_conversation_in_another_mailbox(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::email_privacy::EmailPrivacyWriteOptions;
    let (repo, team, primary) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, primary).await?;
    let secondary = insert_email_link(&pool, OWNER, "owner@sub.example").await?;
    repo.change_email_privacy_with_options(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: true,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(secondary),
        },
    )
    .await?;
    let buyer = "buyer@client.example.com";
    let at = chrono::DateTime::parse_from_rfc3339("2026-03-02T10:00:00Z")?.with_timezone(&Utc);
    let primary_copy =
        insert_conversation_copy(&pool, primary, buyer, "<deal@client.example.com>", at).await?;
    let secondary_copy =
        insert_conversation_copy(&pool, secondary, buyer, "<deal@client.example.com>", at).await?;
    let other_conversation = insert_conversation_copy(
        &pool,
        secondary,
        buyer,
        "<other@client.example.com>",
        at - chrono::Duration::days(1),
    )
    .await?;
    assert!(allowed(&pool, team, secondary_copy).await?);
    assert_eq!(
        interaction_parity::scan(&pool, team, secondary, buyer)
            .await?
            .1,
        Some(at)
    );

    let actor = EmailPolicyActor::member();
    let set_exclusion = |excluded| {
        repo.change_email_privacy(
            team,
            OWNER,
            &actor,
            EmailPrivacyChange::SetThreadExclusion {
                thread_id: primary_copy,
                excluded,
            },
        )
    };
    set_exclusion(true).await?;
    assert!(!allowed(&pool, team, primary_copy).await?);
    assert!(!allowed(&pool, team, secondary_copy).await?);
    assert!(allowed(&pool, team, other_conversation).await?);
    assert_eq!(
        interaction_parity::scan(&pool, team, secondary, buyer)
            .await?
            .1,
        Some(at - chrono::Duration::days(1))
    );

    sqlx::query("DELETE FROM crm_email_backfill_outbox WHERE team_id = $1")
        .bind(team)
        .execute(&pool)
        .await?;
    set_exclusion(false).await?;
    assert!(allowed(&pool, team, secondary_copy).await?);
    let rebackfilled: Vec<Uuid> = sqlx::query_scalar(
        "SELECT mailbox_link_id FROM crm_email_backfill_outbox WHERE team_id = $1 AND user_id = $2 ORDER BY mailbox_link_id",
    )
    .bind(team)
    .bind(OWNER)
    .fetch_all(&pool)
    .await?;
    let mut both = vec![primary, secondary];
    both.sort();
    assert_eq!(rebackfilled, both);
    Ok(())
}
