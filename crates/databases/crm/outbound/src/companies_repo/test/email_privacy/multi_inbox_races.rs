use super::*;
use crm_core::email_privacy::EmailPrivacyWriteOptions;
use crm_core::generic_email_domains::{CONSUMER_EMAIL_DOMAINS, is_personal_email_domain};
use crm_core::mailbox_removal::{
    RemovalCommand, RemovalError, RemovalPreview, RemovalScope, service::MailboxRemovalRepository,
};
use std::time::Duration;

pub(super) async fn count_team_contacts(pool: &PgPool, team: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM crm_contacts WHERE team_id = $1")
        .bind(team)
        .fetch_one(pool)
        .await
}

pub(super) async fn single_conn_pool(pool: &PgPool) -> anyhow::Result<PgPool> {
    let single_url = std::env::var("DATABASE_URL")?;
    let db_name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await?;
    let base = single_url
        .rsplit_once('/')
        .map(|(prefix, _)| prefix)
        .unwrap_or(&single_url);
    Ok(sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .min_connections(1)
        .connect(&format!("{base}/{db_name}"))
        .await?)
}

pub(super) async fn seed_member(
    pool: &PgPool,
    team: Uuid,
    user_id: &str,
    role: &str,
) -> anyhow::Result<()> {
    let macro_uuid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
    )
    .bind(macro_uuid)
    .bind(user_id)
    .execute(pool)
    .await?;
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
        .bind(user_id)
        .bind(macro_uuid)
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, $3::team_role)",
    )
    .bind(team)
    .bind(user_id)
    .bind(role)
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn seed_promoted_shared_inbox(
    pool: &PgPool,
    shared_macro: &str,
    email: &str,
    delegates: &[&str],
) -> anyhow::Result<Uuid> {
    let macro_uuid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2)",
    )
    .bind(macro_uuid)
    .bind(shared_macro)
    .bind(email)
    .execute(pool)
    .await?;
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#)
        .bind(shared_macro)
        .bind(email)
        .bind(macro_uuid)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)")
        .bind(shared_macro)
        .execute(pool)
        .await?;
    let link = insert_email_link(pool, shared_macro, email).await?;
    for delegate in delegates {
        sqlx::query(
            "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
        )
        .bind(delegate)
        .bind(shared_macro)
        .bind(link)
        .execute(pool)
        .await?;
    }
    Ok(link)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sql_crm_is_personal_email_domain_matches_rust_consumer_domains(
    pool: PgPool,
) -> anyhow::Result<()> {
    for domain in CONSUMER_EMAIL_DOMAINS {
        let variants = [
            (*domain).to_string(),
            domain.to_ascii_uppercase(),
            format!("  www.{domain} "),
        ];
        for candidate in variants {
            let sql_res: bool =
                sqlx::query_scalar("SELECT public.crm_is_personal_email_domain($1)")
                    .bind(&candidate)
                    .fetch_one(&pool)
                    .await?;
            assert_eq!(
                sql_res,
                is_personal_email_domain(&candidate),
                "mismatch for {candidate}"
            );
            assert!(sql_res, "expected {candidate} to be personal");
        }
    }
    for corporate in [
        "org.example",
        "sub.example",
        "corp.test",
        "www.org.example",
        "",
    ] {
        let sql_res: bool = sqlx::query_scalar("SELECT public.crm_is_personal_email_domain($1)")
            .bind(corporate)
            .fetch_one(&pool)
            .await?;
        assert_eq!(sql_res, is_personal_email_domain(corporate));
        assert!(!sql_res, "expected {corporate} to be non-personal");
    }
    Ok(())
}

/// Carbon #3A + CR r4848849210: Concurrent detach of delegate D1 and team
/// departure of delegate D2 serialize on `email_links` before checking
/// remaining delegates, leaving consent disabled with a withdrawal audit row
/// and a queued teardown token (never `enabled = TRUE` with 0 delegates).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_shared_delegate_detach_and_team_departure_serialize_without_write_skew(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, _primary_link) = setup(&pool).await?;
    let d1 = "macro|d1@org.example";
    let d2 = "macro|d2@org.example";
    let shared_macro = "macro|sales@org.example";
    seed_member(&pool, team, d1, "admin").await?;
    seed_member(&pool, team, d2, "admin").await?;
    let shared_link =
        seed_promoted_shared_inbox(&pool, shared_macro, "sales@org.example", &[d1, d2]).await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&pool)
    .await?;

    // Fallback trigger unlocks 992001 even if the departure trigger skips locking email_links.
    sqlx::raw_sql(
        r#"CREATE FUNCTION zzzz_test_unlock_992001() RETURNS trigger LANGUAGE plpgsql AS $$
           BEGIN
               PERFORM pg_advisory_unlock(992001);
               RETURN OLD;
           END $$;
           CREATE TRIGGER team_user_99_test_unlock_992001
               AFTER DELETE ON team_user
               FOR EACH ROW EXECUTE FUNCTION zzzz_test_unlock_992001();"#,
    )
    .execute(&pool)
    .await?;

    let depart_pool = single_conn_pool(&pool).await?;
    {
        let mut c = depart_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(992001)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW email_links AS
               SELECT * FROM public.email_links
               WHERE pg_advisory_unlock(992001) IS NOT NULL"#,
        )
        .execute(&mut *c)
        .await?;
    }

    // Connection 1 (PgMailboxSync::remove detaching D1): holds email_links FOR UPDATE
    // and deletes macro_user_links(D1) before committing.
    let mut tx_detach = pool.begin().await?;
    sqlx::query("SELECT id FROM public.email_links WHERE id = $1 FOR UPDATE")
        .bind(shared_link)
        .fetch_one(&mut *tx_detach)
        .await?;
    sqlx::query("DELETE FROM public.macro_user_links WHERE link_id = $1 AND primary_macro_id = $2")
        .bind(shared_link)
        .bind(d1)
        .execute(&mut *tx_detach)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(992001)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(992001)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let depart_pool_run = depart_pool.clone();
    let depart_task = tokio::spawn(async move {
        sqlx::query("DELETE FROM public.team_user WHERE team_id = $1 AND user_id = $2")
            .bind(team)
            .bind(d2)
            .execute(&depart_pool_run)
            .await
    });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;

    CompaniesRepositoryImpl::revoke_orphaned_shared_consent_for_detached_link(
        &mut tx_detach,
        shared_link,
        d1,
    )
    .await?;
    tx_detach.commit().await?;

    tokio::time::timeout(Duration::from_secs(10), depart_task).await???;
    depart_pool.close().await;

    let enabled: bool = sqlx::query_scalar(
        "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert!(!enabled, "consent must be revoked when 0 delegates remain");

    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert_eq!(queued, 1, "departing last delegate must enqueue teardown");

    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_policy_audit WHERE team_id = $1 AND link_id = $2 AND action = 'withdrawn'",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert_eq!(audits, 1, "must record exactly one withdrawal audit row");
    Ok(())
}

/// Carbon #3B: When the sole remaining delegate detaches concurrently with
/// their removal from `team_user`, the departure trigger still enqueues the
/// teardown token even though detach disabled `enabled` moments earlier,
/// without emitting a duplicate `withdrawn` audit row.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_sole_delegate_detach_and_team_departure_preserves_teardown_queue(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, _primary_link) = setup(&pool).await?;
    let d1 = "macro|sole@org.example";
    let shared_macro = "macro|support@org.example";
    seed_member(&pool, team, d1, "admin").await?;
    let shared_link =
        seed_promoted_shared_inbox(&pool, shared_macro, "support@org.example", &[d1]).await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&pool)
    .await?;

    let depart_pool = single_conn_pool(&pool).await?;
    {
        let mut c = depart_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(992002)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW email_links AS
               SELECT * FROM public.email_links
               WHERE pg_advisory_unlock(992002) IS NOT NULL"#,
        )
        .execute(&mut *c)
        .await?;
    }

    let mut tx_detach = pool.begin().await?;
    sqlx::query("SELECT id FROM public.email_links WHERE id = $1 FOR UPDATE")
        .bind(shared_link)
        .fetch_one(&mut *tx_detach)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(992002)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(992002)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let depart_pool_run = depart_pool.clone();
    let depart_task = tokio::spawn(async move {
        sqlx::query("DELETE FROM public.team_user WHERE team_id = $1 AND user_id = $2")
            .bind(team)
            .bind(d1)
            .execute(&depart_pool_run)
            .await
    });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;

    sqlx::query("DELETE FROM public.macro_user_links WHERE link_id = $1 AND primary_macro_id = $2")
        .bind(shared_link)
        .bind(d1)
        .execute(&mut *tx_detach)
        .await?;
    CompaniesRepositoryImpl::revoke_orphaned_shared_consent_for_detached_link(
        &mut tx_detach,
        shared_link,
        d1,
    )
    .await?;
    tx_detach.commit().await?;

    tokio::time::timeout(Duration::from_secs(10), depart_task).await???;
    depart_pool.close().await;

    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        queued, 1,
        "teardown queue entry must not be lost when detach disables consent first"
    );

    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_policy_audit WHERE team_id = $1 AND link_id = $2 AND action = 'withdrawn'",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert_eq!(audits, 1, "must not duplicate withdrawn audit events");
    Ok(())
}

/// Carbon #6: `revoke_orphaned_shared_inboxes_in_team` locks `email_links`
/// before `crm_email_consent`, preventing a `40P01` deadlock against
/// `PgMailboxSync::remove` (`email_links FOR UPDATE -> crm_email_consent`).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_mailbox_remove_and_revoke_orphaned_shared_inboxes_do_not_deadlock(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, _primary_link) = setup(&pool).await?;
    let shared_macro = "macro|ops@org.example";
    let shared_link =
        seed_promoted_shared_inbox(&pool, shared_macro, "ops@org.example", &[]).await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&pool)
    .await?;

    sqlx::raw_sql(
        r#"CREATE FUNCTION zzzz_test_consent_unlock_992003() RETURNS trigger LANGUAGE plpgsql AS $$
           BEGIN
               PERFORM pg_advisory_unlock(992003);
               RETURN NEW;
           END $$;
           CREATE TRIGGER zzzz_test_consent_unlock_992003
               AFTER UPDATE ON crm_email_consent
               FOR EACH ROW EXECUTE FUNCTION zzzz_test_consent_unlock_992003();"#,
    )
    .execute(&pool)
    .await?;

    let sweep_pool = single_conn_pool(&pool).await?;
    {
        let mut c = sweep_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(992003)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW email_links AS
               SELECT * FROM public.email_links
               WHERE pg_advisory_unlock(992003) IS NOT NULL"#,
        )
        .execute(&mut *c)
        .await?;
    }
    let sweep_repo = CompaniesRepositoryImpl::new(sweep_pool.clone());

    let mut tx_remove = pool.begin().await?;
    sqlx::query("SELECT id FROM public.email_links WHERE id = $1 FOR UPDATE")
        .bind(shared_link)
        .fetch_one(&mut *tx_remove)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(992003)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(992003)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let sweep_task = tokio::spawn(async move {
        sweep_repo
            .revoke_orphaned_shared_inboxes_in_team(&team)
            .await
    });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;

    sqlx::query(
        "UPDATE public.crm_email_consent SET enabled = FALSE, updated_at = now() WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .execute(&mut *tx_remove)
    .await?;
    tx_remove.commit().await?;

    let orphaned = tokio::time::timeout(Duration::from_secs(10), sweep_task).await???;
    sweep_pool.close().await;
    // tx_remove already disabled consent (detach-only, no teardown queue entry),
    // and sweep_repo serialized cleanly behind email_links without 40P01 deadlock.
    assert!(orphaned.is_empty());
    let enabled: bool = sqlx::query_scalar(
        "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert!(!enabled);
    Ok(())
}

/// CR r4848849197 + CR r4848849236: Orphan teardown is fenced by per-revocation
/// token under `email_links FOR NO KEY UPDATE`:
/// 1. Re-enrolling the shared inbox clears the pending token so a stale worker
///    holding `(link, token1)` becomes a no-op (and blocks behind `email_links FOR SHARE`).
/// 2. If the re-enrolled inbox populates new records and is orphaned a second time
///    (`token2 > token1`), stale `token1` neither deletes records nor clears `token2`.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn token_fenced_orphan_teardown_preserves_reenrolled_contacts_and_newer_revocation_token(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, _primary_link) = setup(&pool).await?;
    let admin = "macro|admin-fence@org.example";
    let shared_macro = "macro|hello@org.example";
    seed_member(&pool, team, admin, "admin").await?;
    let shared_link =
        seed_promoted_shared_inbox(&pool, shared_macro, "hello@org.example", &[admin]).await?;

    repo.change_email_privacy_with_options(
        team,
        admin,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: true,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(shared_link),
        },
    )
    .await?;
    insert_interaction(&pool, shared_link, "first@example.org", Utc::now(), true).await?;
    deliver(&repo, team, shared_link, "first@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Admin departs -> revokes shared consent and enqueues token1.
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&pool)
        .await?;
    let pending1 = repo.revoke_orphaned_shared_inboxes_in_team(&team).await?;
    assert_eq!(pending1.len(), 1);
    let (queued_link, token1) = pending1[0];
    assert_eq!(queued_link, shared_link);

    // Admin rejoins and re-enrolls shared_link while stale worker still holds token1.
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'admin')")
        .bind(team)
        .bind(admin)
        .execute(&pool)
        .await?;
    repo.change_email_privacy_with_options(
        team,
        admin,
        &EmailPolicyActor::member(),
        EmailPrivacyWriteOptions {
            allow_multi_inbox: true,
            caller_is_admin: true,
        },
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(shared_link),
        },
    )
    .await?;

    // Hold email_links FOR SHARE on Connection 1 while Connection 2 runs stale
    // depopulate_orphaned_link_in_team(token1), proving mutual exclusion on email_links.
    sqlx::raw_sql(
        r#"CREATE FUNCTION zzzz_test_contact_del_unlock_992004() RETURNS trigger LANGUAGE plpgsql AS $$
           BEGIN
               PERFORM pg_advisory_unlock(992004);
               RETURN OLD;
           END $$;
           CREATE TRIGGER zzzz_test_contact_del_unlock_992004
               BEFORE DELETE ON crm_contacts
               FOR EACH ROW EXECUTE FUNCTION zzzz_test_contact_del_unlock_992004();"#,
    )
    .execute(&pool)
    .await?;
    let worker_pool = single_conn_pool(&pool).await?;
    {
        let mut c = worker_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(992004)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW email_links AS
               SELECT * FROM public.email_links
               WHERE pg_advisory_unlock(992004) IS NOT NULL"#,
        )
        .execute(&mut *c)
        .await?;
    }
    let worker_repo = CompaniesRepositoryImpl::new(worker_pool.clone());

    let mut tx_share = pool.begin().await?;
    sqlx::query("SELECT id FROM public.email_links WHERE id = $1 FOR SHARE")
        .bind(shared_link)
        .fetch_one(&mut *tx_share)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(992004)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(992004)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let stale_task = tokio::spawn(async move {
        worker_repo
            .depopulate_orphaned_link_in_team(&team, &shared_link, token1)
            .await
    });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;
    tx_share.commit().await?;
    tokio::time::timeout(Duration::from_secs(10), stale_task).await???;
    worker_pool.close().await;

    assert_eq!(
        count_team_contacts(&pool, team).await?,
        1,
        "stale token1 teardown must not delete contacts after re-enrollment"
    );

    // Populate a second contact and depart again -> generates token2 > token1.
    insert_interaction(&pool, shared_link, "second@example.net", Utc::now(), true).await?;
    deliver(&repo, team, shared_link, "second@example.net").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 2);
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(admin)
        .execute(&pool)
        .await?;
    let pending2 = repo.revoke_orphaned_shared_inboxes_in_team(&team).await?;
    assert_eq!(pending2.len(), 1);
    let (_, token2) = pending2[0];
    assert!(
        token2 > token1,
        "new revocation must mint a strictly newer token"
    );

    // Stale token1 runs while consent IS disabled: must neither delete records nor clear token2.
    repo.depopulate_orphaned_link_in_team(&team, &shared_link, token1)
        .await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 2);
    assert_eq!(
        repo.revoke_orphaned_shared_inboxes_in_team(&team).await?,
        vec![(shared_link, token2)]
    );

    // Matching token2 tears down both contacts and clears the queue.
    repo.depopulate_orphaned_link_in_team(&team, &shared_link, token2)
        .await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 0);
    assert!(
        repo.revoke_orphaned_shared_inboxes_in_team(&team)
            .await?
            .is_empty()
    );
    Ok(())
}

/// CR r4848849223: If the selected shared-inbox delegate detaches right after
/// `lock_population_authority` locks their `team_user` row while another team
/// delegate remains attached, population retries via `SAVEPOINT` onto the
/// remaining delegate and populates the contact.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn populate_contact_retries_when_selected_shared_delegate_detaches_with_remaining_delegate(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, _primary_link) = setup(&pool).await?;
    let d1 = "macro|aaa-first@org.example";
    let d2 = "macro|zzz-second@org.example";
    let shared_macro = "macro|teambox@org.example";
    seed_member(&pool, team, d1, "member").await?;
    seed_member(&pool, team, d2, "member").await?;
    let shared_link =
        seed_promoted_shared_inbox(&pool, shared_macro, "teambox@org.example", &[d1, d2]).await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&pool)
    .await?;

    insert_interaction(&pool, shared_link, "lead@example.org", Utc::now(), true).await?;
    // Signal 992005 only when email_links is probed AFTER lock_population_authority
    // has acquired RowShareLock (FOR KEY SHARE) on promoted_shared_mailboxes + D1.
    sqlx::raw_sql(
        r#"CREATE FUNCTION zzzz_test_pop_after_delegate_lock() RETURNS boolean LANGUAGE plpgsql AS $$
           BEGIN
               IF EXISTS (
                   SELECT 1 FROM pg_locks
                   WHERE pid = pg_backend_pid()
                     AND relation = 'public.promoted_shared_mailboxes'::regclass
                     AND mode = 'RowShareLock'
               ) THEN
                   PERFORM pg_advisory_unlock(992005);
               END IF;
               RETURN TRUE;
           END $$;"#,
    )
    .execute(&pool)
    .await?;

    let pop_pool = single_conn_pool(&pool).await?;
    {
        let mut c = pop_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(992005)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW email_links AS
               SELECT * FROM public.email_links
               WHERE public.zzzz_test_pop_after_delegate_lock()"#,
        )
        .execute(&mut *c)
        .await?;
    }
    let pop_repo = CompaniesRepositoryImpl::new(pop_pool.clone());

    // Connection 1 holds email_links FOR UPDATE and deletes D1's delegation uncommitted,
    // so populate_contact's initial delegate query still selects D1 ('aaa-first') and
    // then blocks on email_links FOR SHARE.
    let mut tx_detach = pool.begin().await?;
    sqlx::query("SELECT id FROM public.email_links WHERE id = $1 FOR UPDATE")
        .bind(shared_link)
        .fetch_one(&mut *tx_detach)
        .await?;
    sqlx::query("DELETE FROM public.macro_user_links WHERE link_id = $1 AND primary_macro_id = $2")
        .bind(shared_link)
        .bind(d1)
        .execute(&mut *tx_detach)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(992005)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(992005)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let pop_task =
        tokio::spawn(
            async move { deliver(&pop_repo, team, shared_link, "lead@example.org").await },
        );

    tokio::time::timeout(Duration::from_secs(10), entered).await???;
    tx_detach.commit().await?;

    tokio::time::timeout(Duration::from_secs(10), pop_task).await???;
    pop_pool.close().await;

    assert_eq!(
        count_team_contacts(&pool, team).await?,
        1,
        "population must retry onto remaining delegate D2 and write the contact"
    );
    Ok(())
}

/// CR r4848849256: `MailboxRemovalRepository::remove` rechecks live shared-inbox
/// delegation in a separate statement after acquiring `crm_email_consent FOR SHARE`,
/// catching a concurrent re-enrollment + delegation that commits during the lock wait.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mailbox_removal_refuses_when_shared_inbox_resumes_sharing_mid_lock_wait(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, _primary_link) = setup(&pool).await?;
    let shared_macro = "macro|billing@org.example";
    let shared_link =
        seed_promoted_shared_inbox(&pool, shared_macro, "billing@org.example", &[OWNER]).await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&pool)
    .await?;
    insert_interaction(&pool, shared_link, "ap@example.org", Utc::now(), true).await?;
    deliver(&repo, team, shared_link, "ap@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Stop sharing and detach OWNER so removal preview sees sharing = false and 0 delegates.
    sqlx::query("UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND link_id = $2")
        .bind(team)
        .bind(shared_link)
        .execute(&pool)
        .await?;
    sqlx::query("DELETE FROM macro_user_links WHERE link_id = $1")
        .bind(shared_link)
        .execute(&pool)
        .await?;

    let scope = RemovalScope {
        team_id: team,
        actor: OWNER.into(),
        admin: true,
    };
    let mailbox = repo
        .shared_mailbox(team, shared_link)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
        .expect("shared mailbox removal row");
    let qualified = repo
        .qualify(team, shared_link, true)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let preview = RemovalPreview::new(mailbox, &qualified);
    assert_eq!(preview.contacts, 1);

    let remove_pool = single_conn_pool(&pool).await?;
    {
        let mut c = remove_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(992006)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW crm_email_consent AS
               SELECT * FROM public.crm_email_consent
               WHERE pg_advisory_unlock(992006) IS NOT NULL"#,
        )
        .execute(&mut *c)
        .await?;
    }
    let remove_repo = CompaniesRepositoryImpl::new(remove_pool.clone());

    // Connection 1 re-attaches OWNER and re-enables consent while holding the consent row lock.
    let mut tx_resume = pool.begin().await?;
    sqlx::query(
        "SELECT 1 FROM public.crm_email_consent WHERE team_id = $1 AND link_id = $2 FOR NO KEY UPDATE",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&mut *tx_resume)
    .await?;
    sqlx::query(
        "INSERT INTO public.macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
    )
    .bind(OWNER)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&mut *tx_resume)
    .await?;
    sqlx::query(
        "UPDATE public.crm_email_consent SET enabled = TRUE, updated_at = now() WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .execute(&mut *tx_resume)
    .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(992006)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(992006)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let scope_run = scope.clone();
    let mailbox_run = preview.mailbox.clone();
    let cmd = RemovalCommand {
        link_id: shared_link,
        revision: preview.revision.clone(),
        request_key: Uuid::now_v7(),
    };
    let remove_task =
        tokio::spawn(async move { remove_repo.remove(&scope_run, &mailbox_run, &cmd).await });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;
    tx_resume.commit().await?;

    let res = tokio::time::timeout(Duration::from_secs(10), remove_task).await??;
    remove_pool.close().await;
    assert!(
        matches!(res, Err(RemovalError::StillSharing)),
        "expected StillSharing after mid-lock resume, got {res:?}"
    );
    assert_eq!(count_team_contacts(&pool, team).await?, 1);
    Ok(())
}

/// Carbon #4: When a plain member's opted-in secondary mailbox is promoted to a
/// shared inbox (revoking consent while keeping `owner_kind = 'member'`), the
/// member retains self-service removal access, and if they depart `team_user`
/// instead, the `BEFORE DELETE` trigger enqueues link teardown so their records
/// are not orphaned.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn promoted_former_secondary_mailbox_retains_member_self_removal_and_departing_teardown(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|member-sec@org.example";
    seed_member(&pool, team, member, "member").await?;
    let sec_link = insert_email_link(&pool, member, "alias@sub.example").await?;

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
    insert_interaction(&pool, sec_link, "deal@example.org", Utc::now(), true).await?;
    deliver(&repo, team, sec_link, "deal@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Promote sec_link to a shared inbox (another user connects alias@sub.example).
    let promoted_macro = "macro|alias@sub.example";
    let prom_uuid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'alias@sub.example', $2)",
    )
    .bind(prom_uuid)
    .bind(promoted_macro)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'alias@sub.example', $2)"#,
    )
    .bind(promoted_macro)
    .bind(prom_uuid)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)")
        .bind(promoted_macro)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE email_links SET macro_id = $1 WHERE id = $2")
        .bind(promoted_macro)
        .bind(sec_link)
        .execute(&pool)
        .await?;

    // 1. Plain member can still preview and pass self-service removal authorization
    //    (is_shared_inbox == false, user_id == member).
    let member_scope = RemovalScope {
        team_id: team,
        actor: member.into(),
        admin: false,
    };
    let mailbox = repo
        .shared_mailbox(team, sec_link)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?
        .expect("promoted former-secondary mailbox row");
    assert!(!mailbox.is_shared_inbox);
    assert_eq!(mailbox.user_id, member);
    let qualified = repo
        .qualify(team, sec_link, false)
        .await
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let preview = RemovalPreview::new(mailbox.clone(), &qualified);
    assert_eq!(preview.contacts, 1);
    assert!(
        !mailbox.is_shared_inbox && mailbox.user_id.eq_ignore_ascii_case(&member_scope.actor),
        "MailboxRemovalService self-service guard must accept the original member"
    );

    // 2. If the member departs the team before removing, BEFORE DELETE trigger enqueues
    //    teardown before crm_email_consent cascade-deletes, and worker teardown removes the contact.
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(member)
        .execute(&pool)
        .await?;
    let pending = repo.revoke_orphaned_shared_inboxes_in_team(&team).await?;
    assert_eq!(pending.len(), 1);
    let (queued_link, token) = pending[0];
    assert_eq!(queued_link, sec_link);

    repo.depopulate_orphaned_link_in_team(&team, &sec_link, token)
        .await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 0);
    Ok(())
}

/// CR r4848849245: While a member's primary corporate mailbox needs
/// reauthentication (`needs_reauth = TRUE`), an opted-in secondary mailbox on
/// another domain must still refuse to populate coworkers on the primary domain.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn primary_needing_reauth_still_blocks_secondary_from_populating_coworkers_on_primary_domain(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, primary_link) = setup(&pool).await?;
    let secondary_link = insert_email_link(&pool, OWNER, "owner@sub.example").await?;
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
            link_id: Some(secondary_link),
        },
    )
    .await?;

    sqlx::query("UPDATE email_links SET needs_reauth = TRUE WHERE id = $1")
        .bind(primary_link)
        .execute(&pool)
        .await?;

    // Primary is owner@example.com; coworker@example.com must remain excluded on secondary_link.
    insert_interaction(
        &pool,
        secondary_link,
        "coworker@example.com",
        Utc::now(),
        true,
    )
    .await?;
    assert!(
        !repo
            .may_contribute_contact(team, secondary_link, "coworker@example.com")
            .await?
    );
    deliver(&repo, team, secondary_link, "coworker@example.com").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 0);

    // Truly external addresses on secondary_link remain eligible.
    insert_interaction(&pool, secondary_link, "buyer@example.org", Utc::now(), true).await?;
    assert!(
        repo.may_contribute_contact(team, secondary_link, "buyer@example.org")
            .await?
    );
    deliver(&repo, team, secondary_link, "buyer@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);
    Ok(())
}

/// M1 multi-inbox coexistence: When a dual-provider member (`GMAIL` primary +
/// `OUTLOOK` primary) opts in both primaries under `allow_multi_inbox = true`,
/// neither `crm_email_consent_20_sync_legacy_outbox` nor `schedule.sql` steals
/// the first primary's outbox row, and the second primary schedules per-link
/// modern policy work (`link_id = Some(outlook_primary)`).
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn dual_primary_multi_inbox_opt_in_preserves_both_outbox_rows_and_uses_per_link_work(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, gmail_primary) = setup(&pool).await?;
    let outlook_primary = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
           VALUES ($1, $2, $3, 'owner@example.com', 'OUTLOOK', TRUE)"#,
    )
    .bind(outlook_primary)
    .bind(OWNER)
    .bind(format!("fa_{outlook_primary}"))
    .execute(&pool)
    .await?;

    // Opt in first primary (legacy slot: link_id IS NULL, mailbox_link_id = gmail_primary).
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
            link_id: Some(gmail_primary),
        },
    )
    .await?;

    // Opt in second primary under allow_multi_inbox = true: must keep gmail_primary's
    // outbox row intact and create a per-link policy-work outbox row for outlook_primary.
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
            link_id: Some(outlook_primary),
        },
    )
    .await?;

    let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT mailbox_link_id, link_id, consent_incarnation FROM crm_email_backfill_outbox WHERE team_id = $1 AND user_id = $2 ORDER BY mailbox_link_id",
    )
    .bind(team)
    .bind(OWNER)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        rows.len(),
        2,
        "both primary outbox rows must coexist: {rows:?}"
    );
    let gmail_row = rows
        .iter()
        .find(|r| r.0 == gmail_primary)
        .expect("gmail outbox row");
    assert_eq!(gmail_row.1, None);
    assert_eq!(gmail_row.2, None);
    let outlook_row = rows
        .iter()
        .find(|r| r.0 == outlook_primary)
        .expect("outlook outbox row");
    assert_eq!(outlook_row.1, Some(outlook_primary));
    assert!(outlook_row.2.is_some());
    Ok(())
}

/// The last team delegate of an active shared inbox, owning a private company,
/// with a pending preview in the team.
async fn seed_last_delegate_with_private_company(
    pool: &PgPool,
    team: Uuid,
) -> anyhow::Result<(&'static str, Uuid, Uuid)> {
    let delegate = "macro|last-delegate@org.example";
    let shared_macro = "macro|frontdesk@org.example";
    seed_member(pool, team, delegate, "admin").await?;
    let shared_link =
        seed_promoted_shared_inbox(pool, shared_macro, "frontdesk@org.example", &[delegate])
            .await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, TRUE)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(pool)
    .await?;
    sqlx::query(
        "INSERT INTO crm_email_policy_previews
         (team_id, user_id, owner_kind, link_id, preview_id, context_id, policy_version, definition,
          observed_token, observed_fingerprint, request_hash, expires_at)
         VALUES ($1, $2, 'shared', $3, $4, $5, 0, '{}', '{}', repeat('0', 64),
                 decode(repeat('00', 32), 'hex'), now() + interval '5 minutes')",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(pool)
    .await?;
    let company = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, first_interaction, last_interaction, visibility, user_id)
         VALUES ($1, $2, now(), now(), 'private', $3)",
    )
    .bind(company)
    .bind(team)
    .bind(delegate)
    .execute(pool)
    .await?;
    Ok((delegate, shared_link, company))
}

fn spawn_leave(pool: &PgPool, team: Uuid, user: &'static str) -> tokio::task::JoinHandle<()> {
    let pool = pool.clone();
    tokio::spawn(async move {
        sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
            .bind(team)
            .bind(user)
            .execute(&pool)
            .await
            .expect("the leave commits");
    })
}

async fn company_visibility(pool: &PgPool, company: Uuid) -> anyhow::Result<String> {
    Ok(
        sqlx::query_scalar("SELECT visibility FROM crm_companies WHERE id = $1")
            .bind(company)
            .fetch_one(pool)
            .await?,
    )
}

/// An orphan teardown locks the mailbox and then every company in the team
/// (`depopulate_link_in_team_inner`). The leave must take the shared inbox
/// before the private-records trigger locks the member's companies, or the two
/// deadlock.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn last_delegate_with_private_records_leaving_during_an_orphan_teardown_does_not_deadlock(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, _primary_link) = setup(&pool).await?;
    let (delegate, shared_link, company) =
        seed_last_delegate_with_private_company(&pool, team).await?;

    let mut teardown = pool.begin().await?;
    sqlx::query("SELECT id FROM email_links WHERE id = $1 FOR NO KEY UPDATE")
        .bind(shared_link)
        .execute(&mut *teardown)
        .await?;
    let leaving = spawn_leave(&pool, team, delegate);
    crate::companies_repo::test::member_departure::blocked(&pool, &leaving).await;
    sqlx::query("SELECT id FROM crm_companies WHERE team_id = $1 ORDER BY id FOR UPDATE")
        .bind(team)
        .execute(&mut *teardown)
        .await?;
    teardown.commit().await?;
    tokio::time::timeout(Duration::from_secs(10), leaving).await??;

    assert_eq!(company_visibility(&pool, company).await?, "team");
    let enabled: bool = sqlx::query_scalar(
        "SELECT enabled FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert!(
        !enabled,
        "the last delegate leaving revokes the shared consent"
    );
    Ok(())
}

/// An admin's Stop sharing takes the shared inbox's consent and then the
/// team's previews (`stop_sharing`). The leave must take that consent before
/// the private-records trigger marks the team's previews stale.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn last_delegate_with_private_records_leaving_during_stop_sharing_does_not_deadlock(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, _primary_link) = setup(&pool).await?;
    let (delegate, shared_link, company) =
        seed_last_delegate_with_private_company(&pool, team).await?;

    let mut stopping = pool.begin().await?;
    sqlx::query("SELECT id FROM email_links WHERE id = $1 FOR KEY SHARE")
        .bind(shared_link)
        .execute(&mut *stopping)
        .await?;
    sqlx::query(
        "UPDATE crm_email_consent SET enabled = FALSE, selected_enabled = FALSE
         WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .execute(&mut *stopping)
    .await?;
    let leaving = spawn_leave(&pool, team, delegate);
    crate::companies_repo::test::member_departure::blocked(&pool, &leaving).await;
    sqlx::query(
        "UPDATE crm_email_policy_previews SET status = 'stale'
         WHERE team_id = $1 AND request_hash IS NOT NULL
           AND status IN ('pending', 'running', 'complete', 'partial')",
    )
    .bind(team)
    .execute(&mut *stopping)
    .await?;
    stopping.commit().await?;
    tokio::time::timeout(Duration::from_secs(10), leaving).await??;

    assert_eq!(company_visibility(&pool, company).await?, "team");
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .fetch_one(&pool)
    .await?;
    assert_eq!(queued, 1, "the orphaned inbox is still queued for teardown");
    Ok(())
}

/// Every member departure runs the orphan sweep. A team that shares no inbox
/// and has no teardown queued must not wait for the exclusive privacy lock
/// behind population's shared lock.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn orphan_sweep_skips_the_privacy_lock_when_the_team_shares_no_inbox(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, _primary_link) = setup(&pool).await?;
    let mut population = pool.begin().await?;
    CompaniesRepositoryImpl::lock_email_privacy(&mut population, team, false).await?;

    let revoked = tokio::time::timeout(
        Duration::from_secs(2),
        repo.revoke_orphaned_shared_inboxes_in_team(&team),
    )
    .await
    .expect("the sweep does not wait for population")?;

    assert!(revoked.is_empty());
    population.rollback().await?;
    Ok(())
}
