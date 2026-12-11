//! The set-based interaction scan must return what filtering the same threads
//! with `crm_email_thread_allowed` returns.
use super::*;
use chrono::DateTime;
use email_types::sign_in_email::SIGN_IN_SENDERS;

mod cap_fallbacks;
mod private_records;
mod witness_cases;

type Scan = (Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<bool>);

pub(super) async fn scan(
    pool: &PgPool,
    team: Uuid,
    link: Uuid,
    email: &str,
) -> anyhow::Result<Scan> {
    let set_based = sqlx::query_file!(
        "src/companies_repo/email_privacy/interactions.sql",
        team,
        link,
        email
    )
    .fetch_one(pool)
    .await?;
    let reference = sqlx::query_file!(
        "src/companies_repo/test/email_privacy/reference_interactions.sql",
        team,
        link,
        email
    )
    .fetch_one(pool)
    .await?;
    let set_based = (set_based.first_at, set_based.last_at, set_based.is_sent);
    assert_eq!(
        set_based,
        (reference.first_at, reference.last_at, reference.is_sent),
        "set-based scan diverged from crm_email_thread_allowed for {email}"
    );
    Ok(set_based)
}

async fn add_participant(
    pool: &PgPool,
    link: Uuid,
    thread: Uuid,
    email: &str,
    recipient_type: &str,
    drafts: bool,
) -> anyhow::Result<()> {
    let contact = sqlx::query_scalar!(
        r#"INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)
           ON CONFLICT (link_id, email_address) DO UPDATE SET email_address = EXCLUDED.email_address RETURNING id"#,
        Uuid::now_v7(),
        link,
        email
    )
    .fetch_one(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) SELECT id, $2, $3::text::email_recipient_type FROM email_messages WHERE thread_id = $1 AND is_draft = $4",
        thread,
        contact,
        recipient_type,
        drafts
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn insert_draft(pool: &PgPool, link: Uuid, thread: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO email_messages (id, thread_id, link_id, internal_date_ts, is_sent, is_draft) VALUES ($1, $2, $3, now(), TRUE, TRUE)",
        Uuid::now_v7(),
        thread,
        link
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn insert_member(pool: &PgPool, team: Uuid, user: &str) -> anyhow::Result<()> {
    let macro_user = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_user,
        user
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        user,
        macro_user
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        team,
        user
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn at(month: u32) -> DateTime<Utc> {
    format!("2025-{month:02}-01T00:00:00Z").parse().unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mail_deleted_at_the_provider_is_no_interaction(pool: PgPool) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    insert_interaction(&pool, link, "kept@acme.example.com", at(1), true).await?;
    let deleted = [
        insert_interaction(&pool, link, "kept@acme.example.com", at(2), true).await?,
        insert_interaction(&pool, link, "gone@acme.example.com", at(3), false).await?,
    ];
    // Outlook's sync keeps a message deleted at the provider as a tombstone.
    sqlx::query!(
        r#"UPDATE email_messages SET mailbox_state = '{"provider_missing":true}'::jsonb
           WHERE thread_id = ANY($1)"#,
        &deleted[..]
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        scan(&pool, team, link, "kept@acme.example.com").await?,
        (Some(at(1)), Some(at(1)), Some(true)),
        "the deleted later message no longer extends the range"
    );
    assert_eq!(
        scan(&pool, team, link, "gone@acme.example.com").await?,
        (None, None, None)
    );
    Ok(())
}

/// Macro's sign-in mail is no interaction, even when it names the record
/// only as a recipient: its thread is flagged as the mail lands
/// (`email_threads.hidden_reason`) and the scan skips it, like
/// `crm_email_thread_allowed`. When this fails a record's last contact
/// comes from a sign-in code.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn macro_sign_in_mail_is_no_interaction(pool: PgPool) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    insert_interaction(&pool, link, "kept@acme.example.com", at(1), true).await?;
    let sign_in = insert_interaction(&pool, link, "kept@acme.example.com", at(2), true).await?;
    add_participant(&pool, link, sign_in, SIGN_IN_SENDERS[0], "CC", false).await?;

    assert_eq!(
        scan(&pool, team, link, "kept@acme.example.com").await?,
        (Some(at(1)), Some(at(1)), Some(true))
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_based_scan_applies_every_privacy_rule_like_thread_allowed(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    insert_interaction(&pool, link, "kept@acme.example.com", at(1), true).await?;
    let team_blocked =
        insert_interaction(&pool, link, "kept@acme.example.com", at(2), true).await?;
    add_participant(
        &pool,
        link,
        team_blocked,
        "cc@mail.blocked.example",
        "CC",
        false,
    )
    .await?;
    let personal =
        insert_interaction(&pool, link, "personal@acme.example.com", at(3), false).await?;
    add_participant(&pool, link, personal, "bcc@private.example", "BCC", false).await?;
    let sync_off = insert_interaction(&pool, link, "quiet@acme.example.com", at(4), true).await?;
    add_participant(&pool, link, sync_off, "cc@Sales.Quiet.Example", "TO", false).await?;
    let draft = insert_interaction(&pool, link, "draft@acme.example.com", at(5), true).await?;
    insert_draft(&pool, link, draft).await?;
    add_participant(&pool, link, draft, "cc@blocked.example", "CC", true).await?;
    let lookalike =
        insert_interaction(&pool, link, "lookalike@acme.example.com", at(6), true).await?;
    add_participant(&pool, link, lookalike, "cc@notblocked.example", "CC", false).await?;

    assert_eq!(
        scan(&pool, team, link, "kept@acme.example.com").await?,
        (Some(at(1)), Some(at(2)), Some(true))
    );
    assert_eq!(
        scan(&pool, team, link, "personal@acme.example.com").await?,
        (Some(at(3)), Some(at(3)), Some(false))
    );

    for (scope, domain) in [
        (EmailBlockScope::Team, "blocked.example"),
        (EmailBlockScope::Personal, "private.example"),
    ] {
        repo.change_email_privacy(
            team,
            OWNER,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::AddDomain {
                scope,
                domain: domain.into(),
            },
        )
        .await?;
    }
    let quiet = insert_company(&pool, team, false, &["Quiet.Example"]).await?;
    // Another member's personal blocklist never applies to this mailbox.
    let colleague = "macro|colleague@example.com";
    insert_member(&pool, team, colleague).await?;
    sqlx::query!(
        "INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, 'acme.example.com')",
        team,
        colleague
    )
    .execute(&pool)
    .await?;

    assert_eq!(
        scan(&pool, team, link, "kept@acme.example.com").await?,
        (Some(at(1)), Some(at(1)), Some(true)),
        "a blocked subdomain participant removes only its own thread"
    );
    assert_eq!(
        scan(&pool, team, link, "personal@acme.example.com").await?,
        (None, None, None)
    );
    assert_eq!(
        scan(&pool, team, link, "quiet@acme.example.com").await?,
        (None, None, None),
        "a company with email sync off blocks its mixed-case subdomains"
    );
    assert_eq!(
        scan(&pool, team, link, "draft@acme.example.com").await?,
        (Some(at(5)), Some(at(5)), Some(true)),
        "drafts are not participants"
    );
    assert_eq!(
        scan(&pool, team, link, "lookalike@acme.example.com").await?,
        (Some(at(6)), Some(at(6)), Some(true))
    );

    sqlx::query!(
        "UPDATE crm_companies SET email_sync = TRUE WHERE id = $1",
        quiet
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        scan(&pool, team, link, "quiet@acme.example.com").await?,
        (Some(at(4)), Some(at(4)), Some(true))
    );

    let other_team = Uuid::now_v7();
    seed_team(&pool, other_team, "macro|other-owner@example.com").await?;
    assert_eq!(
        scan(&pool, other_team, link, "kept@acme.example.com").await?,
        (None, None, None),
        "consent is per team"
    );
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetConsent {
            enabled: false,
            link_id: None,
        },
    )
    .await?;
    for email in [
        "kept@acme.example.com",
        "draft@acme.example.com",
        "lookalike@acme.example.com",
        "quiet@acme.example.com",
    ] {
        assert_eq!(
            scan(&pool, team, link, email).await?,
            (None, None, None),
            "revoked consent hides {email}"
        );
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn set_based_domain_matching_agrees_with_domain_blocked_on_edge_cases(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_repo, team, link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let participants = [
        "p@a.example",
        "p@sub.a.example",
        "p@a.example.test",
        "p@xa.example",
        "p@A.Example",
        "p@",
        "no-at-sign",
        "p@trailing.",
        "p@double..dots.test",
        "p@x@y.example",
    ];
    for (index, participant) in participants.iter().enumerate() {
        let thread = insert_interaction(
            &pool,
            link,
            &format!("c{index}@corr.invalid"),
            at(1 + index as u32),
            true,
        )
        .await?;
        add_participant(&pool, link, thread, participant, "CC", false).await?;
    }
    let raw_entries = [
        "a.example",
        "A.EXAMPLE",
        "example",
        "",
        ".dots.test",
        "dots.test",
        "trailing.",
        "y.example",
        "test",
    ];
    for entry in raw_entries {
        let lowered = entry.to_lowercase();
        let mut scopes = vec!["sync_off"];
        if entry == lowered {
            scopes.push("team");
            if !entry.is_empty() {
                scopes.push("personal");
            }
        }
        for scope in scopes {
            let mut tx = pool.begin().await?;
            match scope {
                "team" => {
                    sqlx::query!(
                        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, $2)",
                        team,
                        entry
                    )
                    .execute(&mut *tx)
                    .await?;
                }
                "personal" => {
                    sqlx::query!(
                        "INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, $3)",
                        team,
                        OWNER,
                        entry
                    )
                    .execute(&mut *tx)
                    .await?;
                }
                _ => {
                    let company = Uuid::now_v7();
                    sqlx::query!(
                        "INSERT INTO crm_companies (id, team_id, email_sync, first_interaction, last_interaction) VALUES ($1, $2, FALSE, now(), now())",
                        company,
                        team
                    )
                    .execute(&mut *tx)
                    .await?;
                    sqlx::query!(
                        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)",
                        company,
                        team,
                        entry
                    )
                    .execute(&mut *tx)
                    .await?;
                }
            }
            for (index, participant) in participants.iter().enumerate() {
                let email = format!("c{index}@corr.invalid");
                let set_based = sqlx::query_file!(
                    "src/companies_repo/email_privacy/interactions.sql",
                    team,
                    link,
                    email
                )
                .fetch_one(&mut *tx)
                .await?;
                let blocked = sqlx::query_scalar!(
                    r#"SELECT crm_email_domain_blocked($1, $2, split_part($3, '@', 2)) AS "blocked!""#,
                    team,
                    OWNER,
                    participant
                )
                .fetch_one(&mut *tx)
                .await?;
                assert_eq!(
                    set_based.first_at.is_none(),
                    blocked,
                    "{scope} entry {entry:?} vs participant {participant:?}"
                );
            }
            tx.rollback().await?;
        }
    }
    Ok(())
}

#[derive(Debug)]
struct StaticSelectiveGate(bool);

#[async_trait::async_trait]
impl crm_core::email_policy_api::SelectiveEmailGate for StaticSelectiveGate {
    async fn enabled_for(&self, _user: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

#[derive(Debug)]
struct StaticMultiInboxGate(bool);

#[async_trait::async_trait]
impl crm_core::email_privacy::MultiInboxEmailGate for StaticMultiInboxGate {
    async fn enabled_for(&self, _user: macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

fn user_team_receipt(
    team_id: Uuid,
    user_id: &str,
    role: entity_access_core::models::TeamRole,
) -> crm_core::auth::CrmTeamReceipt<entity_access_core::models::MemberTeamRole> {
    use macro_user_id::cowlike::CowLike;
    let parsed = macro_user_id::user_id::MacroUserIdStr::parse_from_str(user_id)
        .unwrap()
        .into_owned();
    crm_core::auth::CrmTeamReceipt::from_team_receipt(
        entity_access_core::models::EntityAccessReceipt::<
            entity_access_core::models::MemberTeamRole,
        >::try_new_authenticated_user(
            parsed,
            entity_access_core::models::Entity {
                entity_id: team_id.to_string(),
                entity_type: entity_access_core::models::EntityType::Team,
            },
            entity_access_core::models::EntityPermission::TeamRole { role },
        )
        .unwrap(),
    )
    .unwrap()
}

/// CR r4852283062: If a selected-mode shared inbox matches an interaction ONLY
/// through a hidden contact or hidden company while an admin delegate is attached,
/// and the last admin delegate detaches after the unlocked scan (leaving only a
/// plain member delegate attached), the write-time authority recheck must not
/// populate the hidden-rule match, while visible-rule matches still proceed.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_inbox_hidden_contact_rule_write_stops_when_last_admin_delegate_detaches_mid_scan(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{seed_member, seed_promoted_shared_inbox};
    use crate::companies_repo::ContactWriteGate;
    use std::sync::Arc;
    use std::time::Duration;

    let (mut repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|plain-delegate@org.example";
    seed_member(&pool, team, member, "member").await?;

    let shared_macro = "macro|deals-sel@org.example";
    let shared_link = seed_promoted_shared_inbox(
        &pool,
        shared_macro,
        "deals-sel@org.example",
        &[OWNER, member],
    )
    .await?;

    // Hidden company `example.org` with existing visible/hidden target company rule.
    let hidden_co = insert_company(&pool, team, true, &["example.org"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(hidden_co)
        .execute(&pool)
        .await?;

    let inc = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO crm_email_rule_revisions
           (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
           VALUES ($1, $2, 'shared', 1, $3, 1, '{"schema_version":1,"include":[]}'::jsonb)"#,
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO crm_email_rule_companies (team_id, user_id, revision, company_id) VALUES ($1, $2, 1, $3)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(hidden_co)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation) VALUES ($1, $2, 'shared', $3, $4)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .bind(inc)
    .execute(&pool)
    .await?;
    sqlx::query(
        "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1 WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(shared_link)
    .execute(&pool)
    .await?;

    insert_interaction(&pool, shared_link, "secret@example.org", Utc::now(), true).await?;

    let gate = Arc::new(ContactWriteGate::default());
    repo.after_eligible_scan = Some(gate.clone());
    let repo_run = repo.clone();
    let pop =
        tokio::spawn(
            async move { deliver(&repo_run, team, shared_link, "secret@example.org").await },
        );

    tokio::time::timeout(Duration::from_secs(10), gate.entered.notified()).await?;
    // Detach admin OWNER while plain `member` delegate stays attached.
    sqlx::query("DELETE FROM macro_user_links WHERE link_id = $1 AND primary_macro_id = $2")
        .bind(shared_link)
        .bind(OWNER)
        .execute(&pool)
        .await?;
    gate.resume.notify_one();

    tokio::time::timeout(Duration::from_secs(10), pop).await???;
    let populated: i64 = sqlx::query_scalar("SELECT count(*) FROM crm_contacts WHERE team_id = $1")
        .bind(team)
        .fetch_one(&pool)
        .await?;
    assert_eq!(
        populated, 0,
        "hidden-company selected rule must not write after the last admin delegate detaches"
    );
    Ok(())
}

/// CR r4852283006: `open_email_policy` on an `owner_kind = 'shared'` mailbox must
/// not return `Ok(None)` (dropping history work) when the first candidate delegate
/// leaves the team right before its `team_user` lock while another team delegate
/// remains attached.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn shared_history_work_claim_retries_when_one_delegate_leaves_with_remaining_delegate(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{seed_member, seed_promoted_shared_inbox, single_conn_pool};
    use crm_core::email_policy::{EmailPolicyRepository, EmailPolicyTransaction, OpenEmailPolicy};
    use std::time::Duration;

    let (_repo, team, _primary_link) = setup(&pool).await?;
    // `a-first` sorts before `z-second` in `ORDER BY tu.user_id LIMIT 1`.
    let delegate_a = "macro|a-first@org.example";
    let delegate_b = "macro|z-second@org.example";
    seed_member(&pool, team, delegate_a, "admin").await?;
    seed_member(&pool, team, delegate_b, "member").await?;

    let shared_macro = "macro|hist-shared@org.example";
    let shared_link = seed_promoted_shared_inbox(
        &pool,
        shared_macro,
        "hist-shared@org.example",
        &[delegate_a, delegate_b],
    )
    .await?;
    let inc = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, consent_incarnation) VALUES ($1, $2, 'shared', $3, $4)",
    )
    .bind(team)
    .bind(shared_macro)
    .bind(shared_link)
    .bind(inc)
    .execute(&pool)
    .await?;
    sqlx::query("UPDATE crm_email_consent SET enabled = TRUE WHERE team_id = $1 AND link_id = $2")
        .bind(team)
        .bind(shared_link)
        .execute(&pool)
        .await?;

    let policy_pool = single_conn_pool(&pool).await?;
    {
        let mut c = policy_pool.acquire().await?;
        sqlx::query("SELECT pg_advisory_lock(993006)")
            .execute(&mut *c)
            .await?;
        sqlx::query(
            r#"CREATE TEMP VIEW team_user AS
               SELECT * FROM public.team_user
               WHERE (SELECT count(*) >= 0 FROM pg_advisory_unlock_all())"#,
        )
        .execute(&mut *c)
        .await?;
    }
    let policy_repo = CompaniesRepositoryImpl::new(policy_pool.clone());

    let mut tx_leave = pool.begin().await?;
    sqlx::query("DELETE FROM public.team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(delegate_a)
        .execute(&mut *tx_leave)
        .await?;

    let mut waiter = pool.acquire().await?;
    let entered = tokio::spawn(async move {
        sqlx::query("SELECT pg_advisory_lock(993006)")
            .execute(&mut *waiter)
            .await?;
        sqlx::query("SELECT pg_advisory_unlock(993006)")
            .execute(&mut *waiter)
            .await?;
        Ok::<_, sqlx::Error>(())
    });

    let open_task = tokio::spawn(async move {
        policy_repo
            .open_email_policy(
                team,
                shared_macro,
                OpenEmailPolicy::Existing {
                    link_id: shared_link,
                    consent_incarnation: inc,
                },
            )
            .await
    });

    tokio::time::timeout(Duration::from_secs(10), entered).await???;
    tx_leave.commit().await?;

    let opened = tokio::time::timeout(Duration::from_secs(10), open_task).await???;
    assert!(
        opened.is_some(),
        "open_email_policy must retry onto surviving delegate_b instead of returning None"
    );
    opened.unwrap().commit().await?;
    policy_pool.close().await;
    Ok(())
}

/// CR r4852283014: When a member's sharing Gmail primary needs reauthentication
/// (`needs_reauth = TRUE`) and an unshared Outlook primary is connected, omitted-link
/// policy GET and Withdraw must still resolve to the active Gmail primary grant.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn default_policy_route_keeps_active_reauth_primary_ahead_of_unshared_connected_primary(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::no_op_resolver::NoOpCompanyMetadataResolver;
    use crm_core::email_policy_api::{EmailPolicyChange, EmailPolicyCommand, EmailPolicyService};
    use crm_core::service::CrmServiceImpl;
    use entity_access_core::models::TeamRole;
    use std::sync::Arc;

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

    // Seed the invariant edge case where Gmail primary has `needs_reauth = TRUE`
    // while its primary consent row is still enabled (`email_links_revoke_crm_consent`
    // is an AFTER UPDATE trigger, not a table constraint).
    sqlx::query("UPDATE email_links SET needs_reauth = TRUE WHERE id = $1")
        .bind(gmail_primary)
        .execute(&pool)
        .await?;
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'member', $3, TRUE)",
    )
    .bind(team)
    .bind(OWNER)
    .bind(gmail_primary)
    .execute(&pool)
    .await?;

    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
        .with_selective_email_gate(Arc::new(StaticSelectiveGate(true)))
        .with_multi_inbox_email_gate(Arc::new(StaticMultiInboxGate(false)));
    let access = user_team_receipt(team, OWNER, TeamRole::Owner);

    // Omitted-link GET must report the active Gmail grant, not the unshared Outlook primary.
    let view = svc.email_policy(&access, None).await?;
    assert_eq!(view.link_id, Some(gmail_primary));
    assert!(
        view.enabled,
        "omitted-link GET must still show Gmail grant enabled"
    );

    // Explicit link_id still inspects Outlook.
    let outlook_view = svc.email_policy(&access, Some(outlook_primary)).await?;
    assert_eq!(outlook_view.link_id, Some(outlook_primary));
    assert!(!outlook_view.enabled);

    // Omitted-link Withdraw with Gmail's token must succeed and withdraw Gmail.
    let outcome = svc
        .change_email_policy(
            &access,
            EmailPolicyActor::member(),
            EmailPolicyCommand {
                request_id: Uuid::now_v7(),
                if_policy: view.token.expect("gmail policy token"),
                link_id: None,
                change: EmailPolicyChange::Withdraw {},
            },
        )
        .await?;
    assert!(!outcome.enabled);
    assert!(
        !svc.email_policy(&access, Some(gmail_primary))
            .await?
            .enabled
    );
    Ok(())
}

/// CR r4852283029: Submitting `EmailPolicyChange::Withdraw` with a legacy token
/// on an uninitialized shared slot must NOT delete a queued teardown token left
/// behind when a promoted former-secondary mailbox's owner departed the team.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn withdrawing_uninitialized_shared_policy_preserves_queued_teardown_token(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::multi_inbox_races::{count_team_contacts, seed_member};
    use crate::no_op_resolver::NoOpCompanyMetadataResolver;
    use crm_core::email_policy_api::{EmailPolicyChange, EmailPolicyCommand, EmailPolicyService};
    use crm_core::email_privacy::EmailPrivacyWriteOptions;
    use crm_core::service::CrmServiceImpl;
    use entity_access_core::models::TeamRole;
    use std::sync::Arc;

    let (repo, team, _primary_link) = setup(&pool).await?;
    let member = "macro|departing-sec@org.example";
    seed_member(&pool, team, member, "member").await?;
    let sec_link = insert_email_link(&pool, member, "team-shared@sub.example").await?;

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
    insert_interaction(&pool, sec_link, "lead@example.org", Utc::now(), true).await?;
    deliver(&repo, team, sec_link, "lead@example.org").await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 1);

    // Promote sec_link to a shared inbox and connect admin OWNER as delegate.
    let shared_macro = "macro|team-shared@sub.example";
    let shared_uid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'team-shared@sub.example', $2)",
    )
    .bind(shared_uid)
    .bind(shared_macro)
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'team-shared@sub.example', $2)"#,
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

    // Member leaves the team: BEFORE DELETE trigger queues teardown token.
    sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
        .bind(team)
        .bind(member)
        .execute(&pool)
        .await?;

    let token_before: Option<i64> = sqlx::query_scalar(
        "SELECT token FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(sec_link)
    .fetch_optional(&pool)
    .await?;
    let expected_token = token_before.expect("queued teardown token");

    // Admin inspects uninitialized shared policy (legacy token) and sends Withdraw.
    let svc = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
        .with_selective_email_gate(Arc::new(StaticSelectiveGate(true)))
        .with_multi_inbox_email_gate(Arc::new(StaticMultiInboxGate(true)));
    let access = user_team_receipt(team, OWNER, TeamRole::Owner);
    let view = svc.email_policy(&access, Some(sec_link)).await?;
    svc.change_email_policy(
        &access,
        EmailPolicyActor::member(),
        EmailPolicyCommand {
            request_id: Uuid::now_v7(),
            if_policy: view.token.expect("legacy shared token"),
            link_id: Some(sec_link),
            change: EmailPolicyChange::Withdraw {},
        },
    )
    .await?;

    let token_after: Option<i64> = sqlx::query_scalar(
        "SELECT token FROM crm_email_teardown_queue WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(sec_link)
    .fetch_optional(&pool)
    .await?;
    assert_eq!(
        token_after,
        Some(expected_token),
        "Withdraw without re-enrolling must preserve the queued teardown token"
    );

    repo.depopulate_orphaned_link_in_team(&team, &sec_link, expected_token)
        .await?;
    assert_eq!(count_team_contacts(&pool, team).await?, 0);
    Ok(())
}

/// CR r4852283037: While `enable-crm-multi-inbox` is OFF, policy authoring
/// (`EnableAll` / `ReplaceRules`) must refuse enabling a second active primary
/// consent slot when the member already has an active primary grant on another
/// provider, while preserving per-link grants when the flag is ON and keeping
/// `Withdraw` available when the flag is OFF.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn policy_enable_refuses_second_active_primary_when_multi_inbox_flag_is_off(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::no_op_resolver::NoOpCompanyMetadataResolver;
    use crm_core::email_policy_api::{EmailPolicyChange, EmailPolicyCommand, EmailPolicyService};
    use crm_core::model::CrmError;
    use crm_core::service::CrmServiceImpl;
    use entity_access_core::models::TeamRole;
    use std::sync::Arc;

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

    let svc_off = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
        .with_selective_email_gate(Arc::new(StaticSelectiveGate(true)))
        .with_multi_inbox_email_gate(Arc::new(StaticMultiInboxGate(false)));
    let access = user_team_receipt(team, OWNER, TeamRole::Owner);

    // Enable Gmail primary first.
    let gmail_view = svc_off.email_policy(&access, Some(gmail_primary)).await?;
    svc_off
        .change_email_policy(
            &access,
            EmailPolicyActor::member(),
            EmailPolicyCommand {
                request_id: Uuid::now_v7(),
                if_policy: gmail_view.token.expect("gmail token"),
                link_id: Some(gmail_primary),
                change: EmailPolicyChange::EnableAll {},
            },
        )
        .await?;

    // With multi-inbox OFF, enabling Outlook primary via policy endpoint must be refused!
    let outlook_view = svc_off.email_policy(&access, Some(outlook_primary)).await?;
    let err = svc_off
        .change_email_policy(
            &access,
            EmailPolicyActor::member(),
            EmailPolicyCommand {
                request_id: Uuid::now_v7(),
                if_policy: outlook_view.token.expect("outlook token"),
                link_id: Some(outlook_primary),
                change: EmailPolicyChange::EnableAll {},
            },
        )
        .await
        .expect_err("second active primary must be refused when multi-inbox flag is off");
    assert!(
        matches!(err, CrmError::InvalidRequest(_)),
        "expected InvalidRequest, got {err:?}"
    );
    Ok(())
}

/// CR r4852283052: Omitted-link consent read and omitted-link withdrawal must
/// use the same primary selector, and omitted-link `SetConsent { enabled: false }`
/// must refuse ambiguous multi-primary active state rather than withdrawing a
/// different primary or sequentially stopping both primaries on retry.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn omitted_link_consent_withdrawal_matches_consent_read_and_is_idempotent_on_retry(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::email_privacy::EmailPrivacyWriteOptions;
    use crm_core::model::CrmError;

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

    // Enable both primaries under allow_multi_inbox = true, then make Gmail have
    // newer email_links.updated_at while Outlook has newer crm_email_consent.updated_at.
    for link in [gmail_primary, outlook_primary] {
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
                link_id: Some(link),
            },
        )
        .await?;
    }
    sqlx::query("UPDATE email_links SET updated_at = now() + interval '5 minutes' WHERE id = $1")
        .bind(gmail_primary)
        .execute(&pool)
        .await?;
    sqlx::query(
        "UPDATE crm_email_consent SET updated_at = now() + interval '10 minutes' WHERE team_id = $1 AND link_id = $2",
    )
    .bind(team)
    .bind(outlook_primary)
    .execute(&pool)
    .await?;

    // With two active primaries, omitted-link withdrawal must refuse ambiguously
    // (and repeat that refusal idempotently on retry without disabling either primary).
    for _retry in 0..2 {
        let res = repo
            .change_email_privacy(
                team,
                OWNER,
                &EmailPolicyActor::member(),
                EmailPrivacyChange::SetConsent {
                    enabled: false,
                    link_id: None,
                },
            )
            .await;
        assert!(
            matches!(res, Err(CrmError::InvalidRequest(_))),
            "expected InvalidRequest when two primaries are active, got {res:?}"
        );
    }
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_email_consent WHERE team_id = $1 AND user_id = $2 AND enabled",
    )
    .bind(team)
    .bind(OWNER)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        active_count, 2,
        "neither primary may be stopped on ambiguous omitted-link withdrawal"
    );

    // Once Outlook is explicitly stopped (leaving only Gmail active), omitted-link
    // read shows Gmail, omitted-link withdrawal withdraws Gmail, and a retry is a no-op!
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetConsent {
            enabled: false,
            link_id: Some(outlook_primary),
        },
    )
    .await?;
    let shown = repo.email_consent(team, OWNER, None).await?;
    assert_eq!(shown.mailbox_link_id, Some(gmail_primary));
    assert!(shown.enabled);

    for _retry in 0..2 {
        repo.change_email_privacy(
            team,
            OWNER,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::SetConsent {
                enabled: false,
                link_id: None,
            },
        )
        .await?;
    }
    let after = repo.email_consent(team, OWNER, None).await?;
    assert!(!after.enabled);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_participants_withhold_every_contributed_copy(pool: PgPool) -> anyhow::Result<()> {
    let (repo, team, owner_link) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, owner_link).await?;
    let company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    let inherited = insert_contact(&pool, company, "original@private.example.com").await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'inherited-alias@other.example.com')",
        inherited,
    ).execute(&pool).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        company,
        OWNER,
    )
    .execute(&pool)
    .await?;
    let person = repo
        .create_contact_for_team(
            &team,
            Some("standalone@example.com"),
            "[dev-verify] Private person",
            Utc::now(),
        )
        .await?;
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        person.id,
        OWNER,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'standalone-alias@other.example.com')",
        person.id,
    ).execute(&pool).await?;

    let mut links = vec![owner_link];
    for (user, role) in [
        ("macro|member@example.com", "member"),
        ("macro|admin@example.com", "admin"),
    ] {
        insert_member(&pool, team, user).await?;
        sqlx::query!(
            "UPDATE team_user SET team_role = $3::text::team_role WHERE team_id = $1 AND user_id = $2",
            team,
            user,
            role
        )
        .execute(&pool)
        .await?;
        let link = insert_email_link(&pool, user, user.strip_prefix("macro|").unwrap()).await?;
        consent_to_mailbox(&pool, team, link).await?;
        links.push(link);
    }
    let mut exposed = Vec::new();
    for (case, private_address, draft) in [
        ("unseen-domain", "unseen@private.example.com", false),
        ("subdomain", "unseen@sub.private.example.com", false),
        (
            "inherited-alias",
            "INHERITED-ALIAS@other.example.com",
            false,
        ),
        ("standalone", "standalone@example.com", false),
        (
            "standalone-alias",
            "standalone-alias@other.example.com",
            false,
        ),
        ("draft", "standalone@example.com", true),
        ("padded-domain", " unseen@private.example.com ", false),
        ("padded-alias", " inherited-alias@other.example.com ", false),
        ("padded-draft", " standalone@example.com ", true),
    ] {
        for (copy, link) in links.iter().copied().enumerate() {
            let public_address = format!("public-{case}@public.example.com");
            let thread = insert_interaction(&pool, link, &public_address, at(1), true).await?;
            sqlx::query!(
                "UPDATE email_threads SET provider_id = $2 WHERE id = $1",
                thread,
                case
            )
            .execute(&pool)
            .await?;
            if draft {
                insert_draft(&pool, link, thread).await?;
            }
            add_participant(&pool, link, thread, private_address, "BCC", draft).await?;
            if allowed(&pool, team, thread).await? {
                exposed.push(format!("{case}/copy-{copy}"));
            }
        }
    }
    assert!(
        exposed.is_empty(),
        "private participants remained shared: {exposed:?}"
    );
    for link in &links {
        for case in [
            "unseen-domain",
            "subdomain",
            "inherited-alias",
            "standalone",
            "standalone-alias",
            "draft",
            "padded-domain",
            "padded-alias",
            "padded-draft",
        ] {
            assert_eq!(
                scan(
                    &pool,
                    team,
                    *link,
                    &format!("public-{case}@public.example.com")
                )
                .await?,
                (None, None, None)
            );
        }
        // A private person's domain does not block unrelated people there.
        let ordinary =
            insert_interaction(&pool, *link, "unrelated@example.com", at(2), true).await?;
        assert!(allowed(&pool, team, ordinary).await?);
        assert_eq!(
            scan(&pool, team, *link, "unrelated@example.com").await?,
            (Some(at(2)), Some(at(2)), Some(true))
        );
    }
    // Withholding affects CRM eligibility only; every mailbox copy remains stored.
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM email_threads WHERE link_id = ANY($1)",
            &links
        )
        .fetch_one(&pool)
        .await?,
        Some(30)
    );
    Ok(())
}
