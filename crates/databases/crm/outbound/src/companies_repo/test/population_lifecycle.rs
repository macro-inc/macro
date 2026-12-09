use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use chrono::Utc;
use crm_core::email_policy_api::EmailPolicyActor;
use crm_core::{
    email_policy::{EmailPolicyRepository, EmailPolicyTransaction, OpenEmailPolicy},
    email_policy_work::{EmailHistoryAuthority, EmailHistoryPopulationRepository},
    email_privacy::{EmailPrivacyChange, EmailPrivacyRepository},
    model::CrmError,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn population_defers_when_scanned_message_evidence_is_deleted(
    pool: PgPool,
) -> anyhow::Result<()> {
    for missing in [false, true] {
        for remove_sent in [false, true] {
            let team = Uuid::now_v7();
            let address = format!("owner{missing}{remove_sent}@example.com");
            let owner = format!("macro|{address}");
            seed_team(&pool, team, &owner).await?;
            enable_crm_for_team(&pool, team).await?;
            let link = insert_email_link(&pool, &owner, &address).await?;
            consent_to_mailbox(&pool, team, link).await?;
            let sent_at = Utc::now() - chrono::Duration::days(1);
            let sent =
                insert_interaction(&pool, link, "contact@example.com", sent_at, true).await?;
            let received =
                insert_interaction(&pool, link, "contact@example.com", Utc::now(), false).await?;
            let gate = Arc::new(super::ContactWriteGate::default());
            let mut gated = CompaniesRepositoryImpl::new(pool.clone());
            gated.after_eligible_scan = Some(gate.clone());
            let population = tokio::spawn(async move {
                gated
                    .populate_company_contact(
                        &team,
                        &link,
                        "example.com",
                        "contact@example.com",
                        None,
                        None,
                    )
                    .await
            });
            tokio::time::timeout(Duration::from_secs(10), gate.entered.notified()).await?;

            // Model the provider's absence transaction: it owns the mailbox,
            // removes one boundary message, and commits before the recheck.
            let mut deletion = pool.begin().await?;
            sqlx::query!(
                "SELECT id FROM email_links WHERE id = $1 FOR UPDATE NOWAIT",
                link
            )
            .fetch_one(&mut *deletion)
            .await?;
            let thread = if remove_sent { sent } else { received };
            if missing {
                sqlx::query!("UPDATE email_messages SET mailbox_state = '{\"provider_missing\":true}'::jsonb WHERE thread_id = $1", thread)
                    .execute(&mut *deletion).await?;
            } else {
                sqlx::query!("DELETE FROM email_messages WHERE thread_id = $1", thread)
                    .execute(&mut *deletion)
                    .await?;
            }
            deletion.commit().await?;
            gate.resume.notify_one();
            let outcome = tokio::time::timeout(Duration::from_secs(10), population).await??;
            assert!(
                matches!(outcome, Err(CrmError::Contended)),
                "stale evidence must defer: {outcome:?}"
            );
            assert_eq!(
                sqlx::query_scalar!(
                    "SELECT count(*) FROM crm_companies WHERE team_id = $1",
                    team
                )
                .fetch_one(&pool)
                .await?,
                Some(0)
            );

            // The deferred attempt rescans without a mailbox lock. Remaining
            // received mail cannot create a company; remaining sent mail can.
            CompaniesRepositoryImpl::new(pool.clone())
                .populate_company_contact(
                    &team,
                    &link,
                    "example.com",
                    "contact@example.com",
                    None,
                    None,
                )
                .await?;
            assert_eq!(
                sqlx::query_scalar!(
                    "SELECT count(*) FROM crm_companies WHERE team_id = $1",
                    team
                )
                .fetch_one(&pool)
                .await?,
                Some(i64::from(!remove_sent))
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn history_scan_rejects_a_regranted_policy_generation(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    // Allow unfiled/personal population so `populate_unfiled_contact` runs its
    // history scan and private veto instead of exiting early.
    sqlx::query!(
        "UPDATE team_crm_settings SET exclude_personal_emails = FALSE WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await?;
    let link = insert_email_link(&pool, owner, "owner@example.com").await?;
    consent_to_mailbox(&pool, team, link).await?;
    insert_interaction(&pool, link, "contact@example.com", Utc::now(), true).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let policy = repo
        .open_email_policy(
            team,
            owner,
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            },
        )
        .await?
        .expect("existing consent");
    let generation = policy.state().generation;
    policy.commit().await?;

    let gate = Arc::new(super::ContactWriteGate::default());
    let mut gated = repo.clone();
    gated.after_eligible_scan = Some(gate.clone());
    let scan = tokio::spawn(async move {
        gated
            .history_interactions(
                team,
                link,
                "contact@example.com",
                EmailHistoryAuthority::Policy(generation),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(10), gate.entered.notified()).await?;
    // Admission before enrichment holds no team privacy guard. A complete
    // withdrawal and new grant may commit while its old history is being read.
    for enabled in [false, true] {
        repo.change_email_privacy(
            team,
            owner,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::SetConsent {
                enabled,
                link_id: Some(link),
            },
        )
        .await?;
    }
    gate.resume.notify_one();
    let result = tokio::time::timeout(Duration::from_secs(10), scan).await???;
    assert!(
        result.is_none(),
        "old generation must not authorize enrichment after a new grant"
    );
    let current = sqlx::query!(
        "SELECT enabled, policy_version FROM crm_email_consent WHERE team_id = $1 AND user_id = $2",
        team,
        owner
    )
    .fetch_one(&pool)
    .await?;
    assert!(current.enabled);
    assert!(current.policy_version > generation.policy_version);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn population_rechecks_authority_after_the_unlocked_scan(pool: PgPool) -> anyhow::Result<()> {
    for (index, change) in [
        "primary",
        "deleting",
        "disconnect",
        "reauth",
        "membership",
        "delete",
        "withdraw",
    ]
    .into_iter()
    .enumerate()
    {
        for legacy in [false, true] {
            let team = Uuid::now_v7();
            let address = format!("owner{index}{legacy}@example.com");
            let owner = format!("macro|{address}");
            seed_team(&pool, team, &owner).await?;
            enable_crm_for_team(&pool, team).await?;
            let link = insert_email_link(&pool, &owner, &address).await?;
            consent_to_mailbox(&pool, team, link).await?;
            insert_interaction(&pool, link, "contact@example.com", Utc::now(), true).await?;
            let gate = Arc::new(super::ContactWriteGate::default());
            let mut repo = CompaniesRepositoryImpl::new(pool.clone());
            repo.after_eligible_scan = Some(gate.clone());
            let population = tokio::spawn(async move {
                repo.populate_company_contact(
                    &team,
                    &link,
                    "example.com",
                    "contact@example.com",
                    None,
                    legacy.then_some(EmailHistoryAuthority::Legacy),
                )
                .await
            });
            tokio::time::timeout(Duration::from_secs(10), gate.entered.notified()).await?;

            let mut mutation = pool.begin().await?;
            sqlx::query!("SET LOCAL lock_timeout = '250ms'")
                .execute(&mut *mutation)
                .await?;
            let changed = match change {
                "membership" => sqlx::query!("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2", team, owner)
                    .execute(&mut *mutation).await,
                "delete" => sqlx::query!("DELETE FROM email_links WHERE id = $1", link)
                    .execute(&mut *mutation).await,
                "withdraw" => sqlx::query!("UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND link_id = $2", team, link)
                    .execute(&mut *mutation).await,
                _ => sqlx::query!(
                    "UPDATE email_links SET email_address = CASE WHEN $2 = 'primary' THEN 'other@example.com' ELSE email_address END, deleting_at = CASE WHEN $2 = 'deleting' THEN now() END, disconnect_requested_at = CASE WHEN $2 = 'disconnect' THEN now() END, needs_reauth = $2 = 'reauth' WHERE id = $1",
                    link, change
                ).execute(&mut *mutation).await,
            };
            if changed.is_ok() {
                mutation.commit().await?;
            } else {
                mutation.rollback().await?;
            }
            gate.resume.notify_one();
            tokio::time::timeout(Duration::from_secs(10), population).await???;
            assert!(
                changed.is_ok(),
                "{change}, legacy={legacy}: scan blocked lifecycle write: {changed:?}"
            );
            let contacts =
                sqlx::query_scalar!("SELECT count(*) FROM crm_contacts WHERE team_id = $1", team)
                    .fetch_one(&pool)
                    .await?;
            let companies = sqlx::query_scalar!(
                "SELECT count(*) FROM crm_companies WHERE team_id = $1",
                team
            )
            .fetch_one(&pool)
            .await?;
            assert_eq!(
                contacts,
                Some(0),
                "{change}, legacy={legacy}: stale scan created a contact"
            );
            assert_eq!(
                companies,
                Some(0),
                "{change}, legacy={legacy}: stale scan created a company"
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_records_survive_mailbox_source_removal(pool: PgPool) -> anyhow::Result<()> {
    use crm_core::{
        companies_repo::CompaniesRepository, mailbox_removal::service::MailboxRemovalRepository,
    };

    let owner = "macro|owner@example.com";
    let team = Uuid::now_v7();
    seed_team(&pool, team, owner).await?;
    let link = insert_email_link(&pool, owner, "owner@example.com").await?;
    let company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    let child =
        insert_contact_with_source(&pool, company, "person@private.example.com", link).await?;
    let standalone = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts(id, team_id, email, first_interaction, last_interaction) VALUES ($1, $2, 'private@example.com', now(), now())",
        standalone, team,
    ).execute(&pool).await?;
    sqlx::query!(
        "INSERT INTO crm_contact_sources(contact_id, link_id) VALUES ($1, $2)",
        standalone,
        link
    )
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let before = repo.qualify(team, link, true).await?;
    assert_eq!(before.companies, [company]);
    assert_eq!(before.contacts.len(), 2);
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        company,
        owner
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        standalone,
        owner
    )
    .execute(&pool)
    .await?;
    for include_archived in [false, true] {
        let private = repo.qualify(team, link, include_archived).await?;
        assert!(private.companies.is_empty());
        assert!(private.contacts.is_empty());
    }
    // Single-contact teardown drops the standalone private contact's source
    // without deleting the contact, while leaving the private-company child's
    // source for the bulk teardown check below.
    let single = repo
        .depopulate_contact(&team, &link, "example.com", "private@example.com")
        .await?;
    assert!(single.source_deleted);
    assert!(!single.contact_deleted);
    assert!(!single.company_deleted);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contacts WHERE id = $1",
            standalone
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contact_sources WHERE contact_id = $1 AND link_id = $2",
            standalone,
            link
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contact_sources WHERE contact_id = $1 AND link_id = $2",
            child,
            link
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    repo.depopulate_link_in_team(&team, &link).await?;
    let company_owner = sqlx::query_scalar!(
        "SELECT user_id FROM crm_companies WHERE id = $1 AND visibility = 'private'",
        company
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(company_owner.as_deref(), Some(owner));
    let people = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM crm_contacts WHERE id = ANY($1)",
        &[child, standalone]
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(people, Some(2));
    let sources = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM crm_contact_sources WHERE link_id = $1",
        link
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(sources, Some(0));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_restore_keeps_snapshot_ownership_and_defaults_legacy_rows(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::mailbox_removal::{
        RemovalCommand, RemovalScope, SharedMailbox, service::MailboxRemovalRepository,
    };

    for case in [
        "legacy",
        "private",
        "deleted-creator",
        "deleted-owner",
        "deleted-contact-owner",
    ] {
        let legacy = case == "legacy";
        let email = format!("owner-{case}@example.com");
        let owner = format!("macro|{email}");
        let team = Uuid::now_v7();
        seed_team(&pool, team, &owner).await?;
        sqlx::query!(
            "INSERT INTO team_user(team_id, user_id, team_role) VALUES ($1, $2, 'owner')",
            team,
            owner
        )
        .execute(&pool)
        .await?;
        let link = insert_email_link(&pool, &owner, &email).await?;
        let company = insert_company(&pool, team, true, &["restore.example.com"]).await?;
        let contact =
            insert_contact_with_source(&pool, company, "person@restore.example.com", link).await?;
        let repo = CompaniesRepositoryImpl::new(pool.clone());
        let qualified = repo.qualify(team, link, true).await?;
        let scope = RemovalScope {
            team_id: team,
            actor: owner.clone(),
            admin: true,
        };
        let mailbox = SharedMailbox {
            link_id: link,
            email,
            user_id: owner.clone(),
            sharing: false,
        };
        let command = RemovalCommand {
            link_id: link,
            revision: qualified.revision(link),
            request_key: Uuid::now_v7(),
        };
        let removal = repo.remove(&scope, &mailbox, &command).await?;
        let removal_id = removal.removal_id.unwrap();
        let deleted = format!("macro|former-{case}@example.com");
        let deleted_account = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO macro_user(id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
            deleted_account, deleted, format!("fixture-{deleted_account}"),
        ).execute(&pool).await?;
        sqlx::query!(
            r#"INSERT INTO "User"(id, email, macro_user_id) VALUES ($1, $1, $2)"#,
            deleted,
            deleted_account,
        )
        .execute(&pool)
        .await?;
        let company_owner = if case == "deleted-owner" {
            &deleted
        } else {
            &owner
        };
        let contact_owner = if matches!(case, "deleted-owner" | "deleted-contact-owner") {
            &deleted
        } else {
            &owner
        };
        let creator = if case == "deleted-creator" {
            &deleted
        } else {
            &owner
        };
        // A snapshot carries the record schema at removal time. Exercise both
        // old snapshots and ownership-bearing snapshots without enabling authoring.
        for (kind, field, record_owner) in [
            ("company", "company", company_owner),
            ("contact", "contact", contact_owner),
        ] {
            if legacy {
                sqlx::query!(
                    "UPDATE crm_removed_records SET snapshot = jsonb_set(snapshot, ARRAY[$3], (snapshot->$3) - 'visibility' - 'user_id' - 'created_by') WHERE removal_id = $1 AND record_type = $2",
                    removal_id, kind, field,
                ).execute(&pool).await?;
            } else {
                sqlx::query!(
                    "UPDATE crm_removed_records SET snapshot = jsonb_set(snapshot, ARRAY[$3], (snapshot->$3) || jsonb_build_object('visibility', 'private', 'user_id', $4::text, 'created_by', $5::text)) WHERE removal_id = $1 AND record_type = $2",
                    removal_id, kind, field, record_owner, creator,
                ).execute(&pool).await?;
            }
        }
        sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, deleted)
            .execute(&pool)
            .await?;
        let restored = repo.restore(&scope, removal_id, None).await;
        if matches!(case, "deleted-owner" | "deleted-contact-owner") {
            assert!(
                restored.is_err(),
                "{case}: missing private ownership must fail closed"
            );
            assert_eq!(
                sqlx::query_scalar!("SELECT COUNT(*) FROM crm_companies WHERE id = $1", company)
                    .fetch_one(&pool)
                    .await?,
                Some(0)
            );
            assert_eq!(
                sqlx::query_scalar!("SELECT COUNT(*) FROM crm_contacts WHERE id = $1", contact)
                    .fetch_one(&pool)
                    .await?,
                Some(0)
            );
            assert_eq!(
                sqlx::query_scalar!(
                    "SELECT COUNT(*) FROM crm_removed_records WHERE removal_id = $1",
                    removal_id
                )
                .fetch_one(&pool)
                .await?,
                Some(2),
                "{case}: failed restore must leave snapshots in Trash"
            );
            continue;
        }
        let restored = restored?;
        assert_eq!(restored.restored_companies, [company]);
        assert_eq!(restored.restored_contacts, [contact]);
        let rows = sqlx::query!(
            "SELECT visibility, user_id, created_by FROM crm_companies WHERE id = $1 UNION ALL SELECT visibility, user_id, created_by FROM crm_contacts WHERE id = $2",
            company, contact,
        ).fetch_all(&pool).await?;
        assert_eq!(rows.len(), 2);
        for row in rows {
            assert_eq!(
                row.visibility.as_deref(),
                Some(if legacy { "team" } else { "private" })
            );
            assert_eq!(
                row.user_id.as_deref(),
                if legacy { None } else { Some(owner.as_str()) }
            );
            assert_eq!(
                row.created_by.as_deref(),
                if legacy || case == "deleted-creator" {
                    None
                } else {
                    Some(owner.as_str())
                }
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_population_reserves_domains_and_aliases_without_changing_records(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::companies_repo::CompaniesRepository;

    let owner = "macro|owner@example.com";
    let team = Uuid::now_v7();
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    // Allow unfiled/personal population so `populate_unfiled_contact` runs its
    // history scan and private veto instead of exiting early.
    sqlx::query!(
        "UPDATE team_crm_settings SET exclude_personal_emails = FALSE WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await?;
    let link = insert_email_link(&pool, owner, "owner@example.com").await?;
    consent_to_mailbox(&pool, team, link).await?;
    let company = insert_company(&pool, team, true, &["private.example.com"]).await?;
    let child = insert_contact(&pool, company, "child@private.example.com").await?;
    let person = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts(id, team_id, email, visibility, user_id, first_interaction, last_interaction) VALUES ($1, $2, 'person@personal.example.com', 'private', $3, now(), now())",
        person, team, owner,
    ).execute(&pool).await?;
    sqlx::query!(
        "INSERT INTO crm_contact_emails(contact_id, email) VALUES ($1, 'child-alias@elsewhere.example.com'), ($2, 'person-alias@elsewhere.example.com')",
        child, person,
    ).execute(&pool).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1",
        company,
        owner,
    )
    .execute(&pool)
    .await?;
    let before = sqlx::query_scalar!(
        "SELECT jsonb_agg(to_jsonb(c) ORDER BY c.id) FROM crm_contacts c WHERE team_id = $1",
        team,
    )
    .fetch_one(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let at = Utc::now();
    for email in [
        "unseen@private.example.com",
        "unseen@sub.private.example.com",
        "child@private.example.com",
        "child-alias@elsewhere.example.com",
        "person@personal.example.com",
        "person-alias@elsewhere.example.com",
    ] {
        let domain = email.split_once('@').unwrap().1;
        for sent in [false, true] {
            insert_interaction(&pool, link, email, at, sent).await?;
            repo.populate_contact(
                &team,
                &link,
                domain,
                email,
                Some("[dev-verify] changed"),
                at,
                at,
                sent,
            )
            .await?;
            repo.populate_unfiled_contact(
                &team,
                &link,
                domain,
                email,
                Some("[dev-verify] changed"),
            )
            .await?;
        }
    }
    let after = sqlx::query_scalar!(
        "SELECT jsonb_agg(to_jsonb(c) ORDER BY c.id) FROM crm_contacts c WHERE team_id = $1",
        team,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        before, after,
        "private records must not gain names or interaction dates"
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contact_sources WHERE link_id = $1",
            link
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_companies WHERE team_id = $1",
            team
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM email_threads WHERE link_id = $1",
            link
        )
        .fetch_one(&pool)
        .await?,
        Some(12)
    );
    // Positive control: an ordinary sent personal interaction on the same team
    // and mailbox creates an unfiled contact and source.
    let control_email = "control@personal.example.com";
    insert_interaction(&pool, link, control_email, at, true).await?;
    repo.populate_unfiled_contact(
        &team,
        &link,
        "personal.example.com",
        control_email,
        Some("[dev-verify] Control"),
    )
    .await?;
    let control_id = sqlx::query_scalar!(
        "SELECT id FROM crm_contacts WHERE team_id = $1 AND email = $2 AND company_id IS NULL",
        team,
        control_email,
    )
    .fetch_optional(&pool)
    .await?;
    let control_id = control_id.expect("control unfiled contact should be populated");
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contact_sources WHERE contact_id = $1 AND link_id = $2",
            control_id,
            link,
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_transition_waits_for_population_and_vetoes_retry(
    pool: PgPool,
) -> anyhow::Result<()> {
    let owner = "macro|owner@example.com";
    let team = Uuid::now_v7();
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    // Allow unfiled/personal population so `populate_unfiled_contact` runs its
    // history scan and private veto instead of exiting early.
    sqlx::query!(
        "UPDATE team_crm_settings SET exclude_personal_emails = FALSE WHERE team_id = $1",
        team
    )
    .execute(&pool)
    .await?;
    let link = insert_email_link(&pool, owner, "owner@example.com").await?;
    consent_to_mailbox(&pool, team, link).await?;
    let company = insert_company(&pool, team, true, &["client.example.com"]).await?;
    let email = "person@client.example.com";
    insert_interaction(&pool, link, email, Utc::now(), true).await?;
    assert_eq!(
        sqlx::query_scalar!("SELECT crm_email_team_has_private_records($1)", team)
            .fetch_one(&pool)
            .await?,
        Some(false)
    );
    let gate = Arc::new(super::ContactWriteGate::default());
    let mut repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.after_eligible_scan = Some(gate.clone());
    let population = tokio::spawn(async move {
        repo.populate_company_contact(&team, &link, "client.example.com", email, None, None)
            .await
    });
    tokio::time::timeout(Duration::from_secs(10), gate.entered.notified()).await?;
    // The scan saw no private records. A private transition cannot invalidate
    // that gate while the population transaction is still allowed to write.
    let mut transition = pool.begin().await?;
    sqlx::query!("SET LOCAL lock_timeout = '100ms'")
        .execute(&mut *transition)
        .await?;
    let error = CompaniesRepositoryImpl::lock_email_privacy(&mut transition, team, true)
        .await
        .unwrap_err();
    let CrmError::StorageLayerError(error) = error else {
        panic!("expected privacy-lock contention");
    };
    assert_eq!(
        error
            .downcast_ref::<sqlx::Error>()
            .and_then(sqlx::Error::as_database_error)
            .and_then(|error| error.code())
            .as_deref(),
        Some("55P03")
    );
    transition.rollback().await?;
    gate.resume.notify_one();
    tokio::time::timeout(Duration::from_secs(10), population).await???;

    let mut transition = pool.begin().await?;
    CompaniesRepositoryImpl::lock_email_privacy(&mut transition, team, true).await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility='private', user_id=$2 WHERE id=$1",
        company,
        owner
    )
    .execute(&mut *transition)
    .await?;
    transition.commit().await?;
    let before = sqlx::query_scalar!(
        "SELECT to_jsonb(c) FROM crm_contacts c WHERE company_id=$1",
        company
    )
    .fetch_one(&pool)
    .await?;
    insert_interaction(
        &pool,
        link,
        email,
        Utc::now() + chrono::Duration::days(1),
        true,
    )
    .await?;
    CompaniesRepositoryImpl::new(pool.clone())
        .populate_company_contact(
            &team,
            &link,
            "client.example.com",
            email,
            Some("[dev-verify] retry"),
            None,
        )
        .await?;
    let after = sqlx::query_scalar!(
        "SELECT to_jsonb(c) FROM crm_contacts c WHERE company_id=$1",
        company
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(before, after, "the next scan must engage the private veto");
    Ok(())
}
