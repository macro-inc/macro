use super::*;
use chrono::{DateTime, Duration, Utc};
use crm_core::{email_correspondents::*, model::CrmError};
use std::{collections::HashSet, time::Instant};

async fn inbound(
    pool: &PgPool,
    link: Uuid,
    email: &str,
    at: DateTime<Utc>,
) -> anyhow::Result<(Uuid, Uuid)> {
    let thread = insert_interaction(pool, link, email, at, false).await?;
    sqlx::query!(
        "UPDATE email_threads SET latest_non_spam_message_ts = $2 WHERE id = $1",
        thread,
        at
    )
    .execute(pool)
    .await?;
    let message = sqlx::query_scalar!("SELECT id FROM email_messages WHERE thread_id = $1", thread)
        .fetch_one(pool)
        .await?;
    Ok((thread, message))
}

async fn scan(
    repo: &CompaniesRepositoryImpl,
    team: Uuid,
    link: Uuid,
) -> Result<CorrespondentScan, CrmError> {
    repo.scan_email_correspondents(CorrespondentScanRequest {
        team_id: team,
        owner_id: OWNER.into(),
        link_id: link,
        since: Utc::now() - Duration::days(CORRESPONDENT_WINDOW_DAYS),
        deadline: Instant::now() + CORRESPONDENT_READ_BUDGET,
    })
    .await
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn scan_reads_recent_mail_and_the_owner_blocks(pool: PgPool) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    let now = Utc::now();
    let day = Duration::days(1);
    let old = now - Duration::days(CORRESPONDENT_WINDOW_DAYS + 30);

    insert_interaction(&pool, link, "alice@acme.example.com", now - day * 2, true).await?;
    let (_, bob) = inbound(&pool, link, "Bob@Acme.example.com", now - day).await?;
    sqlx::query!(
        "UPDATE email_messages SET from_name = 'Bob Example' WHERE id = $1",
        bob
    )
    .execute(&pool)
    .await?;

    insert_interaction(&pool, link, "past@stale.example.com", old, true).await?;
    inbound(&pool, link, "gone@stale.example.com", old).await?;
    let draft = insert_interaction(&pool, link, "draft@draft.example.com", now, true).await?;
    sqlx::query!(
        "UPDATE email_messages SET is_draft = TRUE WHERE thread_id = $1",
        draft
    )
    .execute(&pool)
    .await?;
    let (withheld, _) = inbound(&pool, link, "code@withheld.example.com", now).await?;
    sqlx::query!(
        "UPDATE email_threads SET hidden_reason = 'macro_sign_in' WHERE id = $1",
        withheld
    )
    .execute(&pool)
    .await?;
    let private = insert_interaction(&pool, link, "secret@private.example.com", now, true).await?;
    sqlx::query!(
        "INSERT INTO crm_email_thread_exclusions(team_id,user_id,link_id,thread_id) VALUES($1,$2,$3,$4)",
        team,
        OWNER,
        link,
        private
    )
    .execute(&pool)
    .await?;
    let (spam, _) = inbound(&pool, link, "spam@junk.example.com", now).await?;
    sqlx::query!(
        "UPDATE email_threads SET latest_non_spam_message_ts = NULL, updated_at = now() WHERE id = $1",
        spam
    )
    .execute(&pool)
    .await?;

    sqlx::query!(
        "INSERT INTO crm_blocked_domains(team_id, domain) VALUES($1, 'blocked.example.com')",
        team
    )
    .execute(&pool)
    .await?;
    inbound(&pool, link, "x@eu.blocked.example.com", now).await?;
    sqlx::query!(
        "INSERT INTO crm_personal_email_blocklist(team_id, user_id, domain) VALUES($1, $2, 'mine.example.com')",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    insert_interaction(&pool, link, "y@mine.example.com", now, true).await?;
    insert_company(&pool, team, false, &["off.example.com"]).await?;
    insert_interaction(&pool, link, "z@off.example.com", now, true).await?;

    let read = scan(&repo, team, link).await?;
    let mut blocked = read.blocked_domains.clone();
    blocked.sort();
    assert_eq!(
        blocked,
        ["blocked.example.com", "mine.example.com", "off.example.com"],
        "the team and personal block lists and companies with sharing off"
    );
    let mut facts = read.facts;
    facts.sort_by(|a, b| a.email.cmp(&b.email));
    let summary: Vec<(&str, u32, u32)> = facts
        .iter()
        .map(|fact| (fact.email.as_str(), fact.sent, fact.received))
        .collect();
    assert_eq!(
        summary,
        [
            ("alice@acme.example.com", 1, 0),
            ("bob@acme.example.com", 0, 1),
            ("x@eu.blocked.example.com", 0, 1),
            ("y@mine.example.com", 1, 0),
            ("z@off.example.com", 1, 0),
        ],
        "old mail, drafts, withheld, kept-out and spam threads stay out"
    );
    assert_eq!(facts[1].name.as_deref(), Some("Bob Example"));
    assert_eq!(facts[1].latest_inbound, Some(bob));
    assert!(facts[0].last_sent.is_some() && facts[0].latest_inbound.is_none());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reply_beyond_the_thread_walk_still_makes_the_address_two_way(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    let now = Utc::now();
    let day = Duration::days(1);
    insert_interaction(&pool, link, "pat@partner.example.com", now - day * 40, true).await?;
    let (_, reply) = inbound(&pool, link, "pat@partner.example.com", now - day * 39).await?;
    insert_interaction(
        &pool,
        link,
        "kept@partner.example.com",
        now - day * 40,
        true,
    )
    .await?;
    let (kept_thread, _) = inbound(&pool, link, "kept@partner.example.com", now - day * 39).await?;
    sqlx::query!(
        "INSERT INTO crm_email_thread_exclusions(team_id,user_id,link_id,thread_id) VALUES($1,$2,$3,$4)",
        team,
        OWNER,
        link,
        kept_thread
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE email_threads SET latest_non_spam_message_ts = now() - interval '200 days' WHERE link_id = $1",
        link
    )
    .execute(&pool)
    .await?;
    let mut facts = scan(&repo, team, link).await?.facts;
    facts.sort_by(|a, b| a.email.cmp(&b.email));
    let replies: Vec<(&str, u32, Option<Uuid>)> = facts
        .iter()
        .map(|fact| (fact.email.as_str(), fact.received, fact.latest_inbound))
        .collect();
    assert_eq!(
        replies,
        [
            ("kept@partner.example.com", 0, None),
            ("pat@partner.example.com", 1, Some(reply)),
        ],
        "the thread walk reaches neither; a reply in a kept-out thread doesn't count"
    );
    Ok(())
}

async fn conversation(pool: &PgPool, thread: Uuid, global_id: &str) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE email_messages SET global_id = $2 WHERE thread_id = $1",
        thread,
        global_id
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_conversation_kept_out_in_another_owner_mailbox_stays_out(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    let other = insert_email_link(&pool, OWNER, "owner@sidebiz.example.com").await?;
    let now = Utc::now();
    let sent = insert_interaction(&pool, link, "cc@both.example.com", now, true).await?;
    let (received, _) = inbound(&pool, link, "from@both.example.com", now).await?;
    let open = insert_interaction(&pool, link, "open@open.example.com", now, true).await?;
    for (thread, global_id, kept_out) in [
        (sent, "g-sent", true),
        (received, "g-received", true),
        (open, "g-open", false),
    ] {
        conversation(&pool, thread, global_id).await?;
        let copy = insert_interaction(&pool, other, "copy@copy.example.com", now, false).await?;
        conversation(&pool, copy, global_id).await?;
        if kept_out {
            sqlx::query!(
                "INSERT INTO crm_email_thread_exclusions(team_id,user_id,link_id,thread_id) VALUES($1,$2,$3,$4)",
                team,
                OWNER,
                other,
                copy
            )
            .execute(&pool)
            .await?;
        }
    }
    let emails: Vec<String> = scan(&repo, team, link)
        .await?
        .facts
        .into_iter()
        .map(|fact| fact.email)
        .collect();
    assert_eq!(emails, ["open@open.example.com"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn scan_returns_the_owner_live_mailbox_addresses(pool: PgPool) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    insert_email_link(&pool, OWNER, "Owner@SideBiz.example.com").await?;
    let leaving = insert_email_link(&pool, OWNER, "gone@leaving.example.com").await?;
    sqlx::query!(
        "UPDATE email_links SET deleting_at = now() WHERE id = $1",
        leaving
    )
    .execute(&pool)
    .await?;
    insert_email_link(&pool, "macro|someone@example.com", "someone@example.com").await?;
    let mut own = scan(&repo, team, link).await?.own_addresses;
    own.sort();
    assert_eq!(own, ["owner@example.com", "owner@sidebiz.example.com"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn scan_returns_the_team_mailbox_domains(pool: PgPool) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    let internal = scan(&repo, team, link).await?.internal_domains;
    assert!(
        internal.iter().any(|domain| domain == "example.com"),
        "{internal:?}"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bulk_check_finds_list_headers_on_the_mailbox_messages_only(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_, link, repo) = setup(&pool).await?;
    let other = insert_email_link(&pool, "macro|other@example.com", "other@example.com").await?;
    let now = Utc::now();
    let (_, newsletter) = inbound(&pool, link, "editor@news.example.com", now).await?;
    let (_, person) = inbound(&pool, link, "sam@prospect.example.com", now).await?;
    let (_, elsewhere) = inbound(&pool, other, "editor@news.example.com", now).await?;
    for message in [newsletter, elsewhere] {
        sqlx::query!(
            r#"UPDATE email_messages SET headers_jsonb = '[{"name":"List-Unsubscribe","value":"<mailto:leave@news.example.com>"}]' WHERE id = $1"#,
            message
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        r#"UPDATE email_messages SET headers_jsonb = '[{"name":"Precedence","value":"first-class"}]' WHERE id = $1"#,
        person
    )
    .execute(&pool)
    .await?;
    let bulk = repo
        .bulk_email_messages(
            link,
            vec![newsletter, person, elsewhere],
            Instant::now() + CORRESPONDENT_READ_BUDGET,
        )
        .await?;
    assert_eq!(bulk, HashSet::from([newsletter]));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_spent_deadline_fails_the_read_without_a_partial_list(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    insert_interaction(&pool, link, "alice@acme.example.com", Utc::now(), true).await?;
    let result = repo
        .scan_email_correspondents(CorrespondentScanRequest {
            team_id: team,
            owner_id: OWNER.into(),
            link_id: link,
            since: Utc::now() - Duration::days(CORRESPONDENT_WINDOW_DAYS),
            deadline: Instant::now(),
        })
        .await;
    assert!(matches!(result, Err(CrmError::EmailCorrespondentsDeadline)));
    Ok(())
}
