use super::*;
use crate::outbound::backfill_jobs::outbox::PgBackfillOutbox;
use crm_core::email_policy::*;
use {
    email_core::backfill_jobs::outbox::BackfillOutboxRepository,
    email_core::backfill_jobs::outbox::CrmOutboxTransaction,
    email_core::backfill_jobs::outbox::OutboxTransaction,
};

async fn schedule(
    repo: &CompaniesRepositoryImpl,
    team: Uuid,
) -> anyhow::Result<(Uuid, EmailPolicyGeneration)> {
    let mut tx = repo
        .open_email_policy(
            team,
            USER,
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            },
        )
        .await?
        .unwrap();
    let id = Uuid::now_v7();
    let generation = tx.state().generation;
    tx.request_work(id, None).await?;
    tx.commit().await?;
    Ok((id, generation))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn publication_keeps_captured_identity_and_a_recovery_signal_until_completion(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = consent(&pool).await?;
    let (id, generation) = schedule(&repo, team).await?;
    let queue = TestQueue::start().await?;
    drain(&pool, &queue.sqs).await?;
    assert!(
        queue.messages().is_empty(),
        "history pages leave the backfill queue"
    );
    let pages = queue.history_pages();
    assert_eq!(pages.len(), 1);
    let payload = &pages[0];
    assert_eq!(payload.team_id, team);
    assert_eq!(payload.link_id, link);
    assert_eq!(payload.macro_id.as_ref(), USER);
    assert_eq!(payload.work_id, id);
    assert_eq!(payload.consent_incarnation, generation.consent_incarnation);
    assert_eq!(payload.policy_version, generation.policy_version);
    assert_eq!(pending(&pool).await?, 1);
    assert!(sqlx::query_scalar!(r#"SELECT requested_at>now() AS "deferred!" FROM crm_email_backfill_outbox WHERE team_id=$1 AND user_id=$2"#,team,USER).fetch_one(&pool).await?);
    drain(&pool, &queue.sqs).await?;
    assert_eq!(queue.history_pages().len(), 1, "no busy re-publication");
    // Deterministic lost-delivery recovery, without wall-clock sleeps.
    sqlx::query!(
        "UPDATE crm_email_backfill_outbox SET requested_at=now() WHERE team_id=$1 AND user_id=$2",
        team,
        USER
    )
    .execute(&pool)
    .await?;
    drain(&pool, &queue.sqs).await?;
    let pages = queue.history_pages();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0], pages[1]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stale_same_lifetime_work_is_delivered_for_durable_transfer_and_old_ack_cannot_delete_replacement(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, _) = consent(&pool).await?;
    let (old, generation) = schedule(&repo, team).await?;
    let db = PgBackfillOutbox(pool.clone());
    let mut tx = db.crm().await?;
    let captured = CrmOutboxTransaction::next(&mut tx).await?.unwrap();
    tx.commit().await?;
    // A version can change without a new job: the existing unfinished job must
    // still reach the worker that performs the same-lifetime hand-off.
    for enabled in [false, true] {
        sqlx::query!(
            "UPDATE crm_email_consent SET enabled=$3 WHERE team_id=$1 AND user_id=$2",
            team,
            USER,
            enabled
        )
        .execute(&pool)
        .await?;
    }
    let queue = TestQueue::start().await?;
    drain(&pool, &queue.sqs).await?;
    let pages = queue.history_pages();
    let payload = &pages[0];
    assert_eq!(payload.work_id, old);
    assert_eq!(payload.policy_version, generation.policy_version);
    let (replacement, _) = schedule(&repo, team).await?;
    let mut tx = db.crm().await?;
    CrmOutboxTransaction::delete(&mut tx, &captured).await?;
    tx.commit().await?;
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT work_id FROM crm_email_backfill_outbox WHERE team_id=$1 AND user_id=$2",
            team,
            USER
        )
        .fetch_one(&pool)
        .await?,
        Some(replacement)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn legacy_outbox_cannot_acquire_an_initialized_lifetime(pool: PgPool) -> anyhow::Result<()> {
    let (repo, team, _) = consent(&pool).await?;
    let tx = repo
        .open_email_policy(
            team,
            USER,
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            },
        )
        .await?
        .unwrap();
    tx.commit().await?;
    let queue = TestQueue::start().await?;
    drain(&pool, &queue.sqs).await?;
    assert!(queue.messages().is_empty());
    assert!(queue.history_pages().is_empty());
    assert_eq!(pending(&pool).await?, 0);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_email_consent WHERE mode='selected' OR selected_enabled"
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn publishes_secondary_and_promoted_shared_inbox_policy_work_and_discards_orphaned_shared_inbox(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, primary_link) = consent(&pool).await?;
    // Clear primary's legacy outbox entry so only secondary & shared entries are tested.
    sqlx::query!(
        "DELETE FROM crm_email_backfill_outbox WHERE team_id = $1 AND mailbox_link_id = $2",
        team,
        primary_link
    )
    .execute(&pool)
    .await?;

    // 1. Secondary mailbox with initialized policy work publishes PopulateCrmPolicyPayload.
    let secondary_link = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, 'fa-owner', 'side@example.org', 'GMAIL')"#,
        secondary_link,
        USER
    )
    .execute(&pool)
    .await?;
    let sec_inc = Uuid::now_v7();
    let sec_work = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_email_consent
           (team_id, user_id, owner_kind, link_id, enabled, consent_incarnation)
           VALUES ($1, $2, 'member', $3, FALSE, $4)"#,
        team,
        USER,
        secondary_link,
        sec_inc
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND link_id = $2",
        team,
        secondary_link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_policy_work
           (team_id, user_id, owner_kind, link_id, consent_incarnation, policy_version, work_id)
           VALUES ($1, $2, 'member', $3, $4, 1, $5)"#,
        team,
        USER,
        secondary_link,
        sec_inc,
        sec_work
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_backfill_outbox
           (team_id, user_id, owner_kind, mailbox_link_id, link_id, consent_incarnation, policy_version, work_id)
           VALUES ($1, $2, 'member', $3, $3, $4, 1, $5)"#,
        team,
        USER,
        secondary_link,
        sec_inc,
        sec_work
    )
    .execute(&pool)
    .await?;

    // 2. Promoted shared inbox with active team delegate publishes PopulateCrmPolicyPayload.
    let shared_macro = "macro|sales@example.net";
    let shared_uid = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        shared_uid,
        shared_macro
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        shared_macro,
        shared_uid
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    let shared_link = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, 'fa-shared', 'sales@example.net', 'GMAIL')"#,
        shared_link,
        shared_macro
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
           VALUES ($1, $2, $3)"#,
        USER,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await?;
    let shared_inc = Uuid::now_v7();
    let shared_work = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO crm_email_consent
           (team_id, user_id, owner_kind, link_id, enabled, consent_incarnation)
           VALUES ($1, $2, 'shared', $3, FALSE, $4)"#,
        team,
        shared_macro,
        shared_link,
        shared_inc
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND link_id = $2",
        team,
        shared_link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_policy_work
           (team_id, user_id, owner_kind, link_id, consent_incarnation, policy_version, work_id)
           VALUES ($1, $2, 'shared', $3, $4, 1, $5)"#,
        team,
        shared_macro,
        shared_link,
        shared_inc,
        shared_work
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_backfill_outbox
           (team_id, user_id, owner_kind, mailbox_link_id, link_id, consent_incarnation, policy_version, work_id)
           VALUES ($1, $2, 'shared', $3, $3, $4, 1, $5)"#,
        team,
        shared_macro,
        shared_link,
        shared_inc,
        shared_work
    )
    .execute(&pool)
    .await?;

    let queue = TestQueue::start().await?;
    drain(&pool, &queue.sqs).await?;
    let pages = queue.history_pages();
    assert_eq!(
        pages.len(),
        2,
        "both secondary and shared policy work must publish"
    );
    assert!(
        pages
            .iter()
            .any(|p| p.link_id == secondary_link && p.work_id == sec_work)
    );
    assert!(
        pages
            .iter()
            .any(|p| p.link_id == shared_link && p.work_id == shared_work)
    );

    // 3. Once the shared inbox loses its last team delegate, its due outbox row is discarded.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE link_id = $1",
        shared_link
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_backfill_outbox SET requested_at = now() WHERE team_id = $1 AND mailbox_link_id = $2",
        team,
        shared_link
    )
    .execute(&pool)
    .await?;
    drain(&pool, &queue.sqs).await?;
    assert_eq!(
        queue.history_pages().len(),
        2,
        "orphaned shared inbox must not publish"
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_email_backfill_outbox WHERE team_id = $1 AND mailbox_link_id = $2",
            team,
            shared_link
        )
        .fetch_one(&pool)
        .await?,
        Some(0),
        "orphaned shared inbox outbox row must be discarded"
    );
    Ok(())
}
