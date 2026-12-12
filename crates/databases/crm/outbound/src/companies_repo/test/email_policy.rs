mod all_mail;
mod correspondents;
mod envelopes;
mod history;
mod source_changes;
mod sources;
mod targets;

use super::helpers::*;
use crate::companies_repo::CompaniesRepositoryImpl;
use crate::company_test_fixtures::{email_thread_allowed, seed_email_policy as setup};
use crm_core::email_policy_api::EmailPolicyActor;
use crm_core::{
    email_policy::*,
    email_privacy::{EmailPrivacyChange, EmailPrivacyRepository},
    email_rules::*,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn legacy_initialization_preserves_grant_version_and_private_access(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    sqlx::query!(
        "UPDATE team_user SET crm_access = FALSE WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    let before = sqlx::query!("SELECT policy_version, consent_incarnation FROM crm_email_consent WHERE team_id = $1 AND user_id = $2", team, OWNER).fetch_one(&pool).await?;
    assert!(before.consent_incarnation.is_none());
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            },
        )
        .await?
        .expect("existing grant");
    let generation = tx.state().generation;
    assert!(tx.state().enabled);
    assert!(!tx.state().selected_enabled);
    assert_eq!(tx.state().mode, EmailContributionMode::All);
    assert_eq!(generation.policy_version, before.policy_version);
    tx.commit().await?;

    // Lifecycle revocation still works, and inspection/withdrawal identity is
    // retained even though a new activation would require a healthy primary.
    sqlx::query!(
        "UPDATE email_links SET needs_reauth = TRUE WHERE id = $1",
        link
    )
    .execute(&pool)
    .await?;
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            },
        )
        .await?
        .expect("disconnected existing consent");
    assert!(!tx.state().enabled);
    assert_eq!(
        tx.state().generation.consent_incarnation,
        generation.consent_incarnation
    );
    assert_eq!(
        tx.state().generation.policy_version,
        generation.policy_version + 1
    );
    tx.commit().await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn absent_consent_requires_a_current_member_and_exact_connected_primary(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Existing {
                link_id: link,
                consent_incarnation: Uuid::now_v7(),
            }
        )
        .await?
        .is_none()
    );
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: None
            }
        )
        .await?
        .is_none()
    );
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(Uuid::now_v7())
            }
        )
        .await?
        .is_none()
    );
    sqlx::query!(
        "UPDATE email_links SET needs_reauth = TRUE WHERE id = $1",
        link
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link)
            }
        )
        .await?
        .is_none()
    );
    sqlx::query!(
        "UPDATE email_links SET needs_reauth = FALSE WHERE id = $1",
        link
    )
    .execute(&pool)
    .await?;
    let other_team = Uuid::now_v7();
    seed_team(&pool, other_team, "macro|other@example.com").await?;
    assert!(
        repo.open_email_policy(
            other_team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link)
            }
        )
        .await?
        .is_none()
    );
    assert!(
        repo.open_email_policy(
            team,
            "macro|other@example.com",
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link)
            }
        )
        .await?
        .is_none()
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM crm_email_consent")
            .fetch_one(&pool)
            .await?,
        Some(0)
    );

    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link),
            },
        )
        .await?
        .expect("fresh disabled consent");
    assert!(!tx.state().enabled);
    assert!(!tx.state().selected_enabled);
    assert_eq!(tx.state().generation.policy_version, 0);
    assert_eq!(tx.state().mode, EmailContributionMode::All);
    assert!(tx.state().active_rule_revision.is_none());
    tx.commit().await?;
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM crm_email_backfill_outbox")
            .fetch_one(&pool)
            .await?,
        Some(0)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_recreate_and_leave_rejoin_never_reuse_a_consent_token(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link),
            },
        )
        .await?
        .expect("initialize");
    let first = tx.state().generation;
    tx.commit().await?;
    sqlx::query!(
        "DELETE FROM crm_email_consent WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Existing {
                link_id: link,
                consent_incarnation: first.consent_incarnation,
            }
        )
        .await?
        .is_none()
    );
    assert_eq!(
        sqlx::query_scalar!("SELECT count(*) FROM crm_email_consent")
            .fetch_one(&pool)
            .await?,
        Some(0)
    );
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link),
            },
        )
        .await?
        .expect("new lifetime");
    let second = tx.state().generation;
    tx.commit().await?;
    assert_ne!(first.consent_incarnation, second.consent_incarnation);
    assert_eq!(first.policy_version, second.policy_version);
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Existing {
                link_id: link,
                consent_incarnation: first.consent_incarnation,
            }
        )
        .await?
        .is_none()
    );
    sqlx::query!(
        "DELETE FROM team_user WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link)
            }
        )
        .await?
        .is_none()
    );
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        team,
        OWNER
    )
    .execute(&pool)
    .await?;
    assert!(
        repo.open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Existing {
                link_id: link,
                consent_incarnation: second.consent_incarnation,
            }
        )
        .await?
        .is_none()
    );
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: Some(link),
            },
        )
        .await?
        .expect("rejoined lifetime");
    assert_ne!(
        tx.state().generation.consent_incarnation,
        first.consent_incarnation
    );
    assert_ne!(
        tx.state().generation.consent_incarnation,
        second.consent_incarnation
    );
    tx.commit().await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn incarnation_initialization_is_atomic_and_immutable(pool: PgPool) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    consent_to_mailbox(&pool, team, link).await?;
    let error = sqlx::query!("UPDATE crm_email_consent SET consent_incarnation = $3, enabled = FALSE WHERE team_id = $1 AND user_id = $2", team, OWNER, Uuid::now_v7()).execute(&pool).await.unwrap_err();
    assert_eq!(
        error.as_database_error().and_then(|e| e.code()).as_deref(),
        Some("55000")
    );
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Initialize {
                primary_link_id: None,
            },
        )
        .await?
        .expect("initialize");
    let generation = tx.state().generation;
    tx.commit().await?;
    for incarnation in [None, Some(Uuid::now_v7())] {
        let error = sqlx::query!("UPDATE crm_email_consent SET consent_incarnation = $3 WHERE team_id = $1 AND user_id = $2", team, OWNER, incarnation).execute(&pool).await.unwrap_err();
        assert_eq!(
            error.as_database_error().and_then(|e| e.code()).as_deref(),
            Some("55000")
        );
    }
    let error = sqlx::query!(
        "UPDATE crm_email_consent SET team_id = $3 WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER,
        Uuid::now_v7()
    )
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().and_then(|e| e.code()).as_deref(),
        Some("55000")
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
    let tx = repo
        .open_email_policy(
            team,
            OWNER,
            OpenEmailPolicy::Existing {
                link_id: link,
                consent_incarnation: generation.consent_incarnation,
            },
        )
        .await?
        .expect("same lifetime");
    assert_eq!(
        tx.state().generation.policy_version,
        generation.policy_version + 1
    );
    assert!(!tx.state().enabled);
    tx.commit().await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_initializers_share_one_identity(pool: PgPool) -> anyhow::Result<()> {
    let (team, link, repo) = setup(&pool).await?;
    let first = async {
        let tx = repo
            .open_email_policy(
                team,
                OWNER,
                OpenEmailPolicy::Initialize {
                    primary_link_id: Some(link),
                },
            )
            .await?
            .expect("first");
        let generation = tx.state().generation;
        tx.commit().await?;
        anyhow::Ok(generation)
    };
    let second = async {
        let tx = repo
            .open_email_policy(
                team,
                OWNER,
                OpenEmailPolicy::Initialize {
                    primary_link_id: Some(link),
                },
            )
            .await?
            .expect("second");
        let generation = tx.state().generation;
        tx.commit().await?;
        anyhow::Ok(generation)
    };
    let (first, second) = tokio::join!(first, second);
    assert_eq!(first?, second?);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selected_primary_reconnect_opts_in_via_set_consent(pool: PgPool) -> anyhow::Result<()> {
    use chrono::Utc;
    use crm_core::email_policy_api::{
        EmailPolicyAuthoringRepository, EmailPolicyAuthoringTransaction, EmailPolicyChange,
    };

    let (team, l1, repo) = setup(&pool).await?;
    let observed = repo.inspect_email_policy(team, OWNER).await?;
    let mut authoring = repo
        .open_email_policy_authoring(
            team,
            OWNER,
            observed.token.as_ref().expect("legacy token"),
            true,
        )
        .await?
        .expect("authoring l1");
    let rules = EmailRuleSet {
        schema_version: 1,
        include: vec![EmailInclusionRule::Address {
            address: "selected@client.example.com".into(),
        }],
    };
    assert!(authoring.authoring_mailbox().await?.is_some());
    let rev1 = authoring.save_rule_revision(&rules).await?;
    authoring
        .set_policy(
            &EmailPolicyChange::ReplaceRules {
                rules: rules.clone(),
            },
            Some(rev1),
        )
        .await?;
    authoring.request_work(Uuid::now_v7(), None).await?;
    authoring.commit().await?;

    // Soft-disconnect L1 (keeping the row in email_links) and connect primary L2.
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = FALSE, disconnect_requested_at = now() WHERE id = $1",
        l1
    )
    .execute(&pool)
    .await?;
    let l2 = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, 'fa-owner-l2', 'owner@example.com', 'OUTLOOK')"#,
        l2,
        OWNER
    )
    .execute(&pool)
    .await?;
    let l1_thread =
        insert_interaction(&pool, l1, "selected@client.example.com", Utc::now(), true).await?;
    let l2_thread =
        insert_interaction(&pool, l2, "anyone@client.example.com", Utc::now(), true).await?;

    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(l2),
        },
    )
    .await?;
    let consent = sqlx::query!(
        r#"SELECT link_id, mode, enabled, selected_enabled, active_rule_revision,
                  consent_incarnation, policy_version
           FROM crm_email_consent WHERE team_id = $1 AND user_id = $2"#,
        team,
        OWNER
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(consent.link_id, l2);
    assert_eq!(consent.mode, "all");
    assert!(consent.enabled);
    assert!(!consent.selected_enabled);
    assert!(consent.active_rule_revision.is_none());
    assert!(consent.consent_incarnation.is_none());
    assert_eq!(consent.policy_version, 0);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM crm_email_policy_work WHERE team_id = $1 AND user_id = $2",
            team,
            OWNER
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT mailbox_link_id FROM crm_email_backfill_outbox WHERE team_id = $1 AND user_id = $2",
            team,
            OWNER
        )
        .fetch_one(&pool)
        .await?,
        l2
    );
    assert!(!email_thread_allowed(&pool, team, l1_thread).await?);
    assert!(email_thread_allowed(&pool, team, l2_thread).await?);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stopped_selected_sharing_shares_all_mail_only_through_enable_all(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::no_op_resolver::NoOpCompanyMetadataResolver;
    use crm_core::email_policy_api::{
        EmailPolicyAuthoringRepository, EmailPolicyAuthoringTransaction, EmailPolicyChange,
        EmailPolicyCommand, EmailPolicyService,
    };
    use crm_core::model::CrmError;
    use crm_core::service::CrmServiceImpl;
    use entity_access_core::models::TeamRole;
    use std::sync::Arc;

    let (team, link, repo) = setup(&pool).await?;
    let observed = repo.inspect_email_policy(team, OWNER).await?;
    let mut authoring = repo
        .open_email_policy_authoring(team, OWNER, observed.token.as_ref().expect("token"), true)
        .await?
        .expect("authoring");
    let rules = EmailRuleSet {
        schema_version: 1,
        include: vec![EmailInclusionRule::Domain {
            domain: "client.example.com".into(),
        }],
    };
    let revision = authoring.save_rule_revision(&rules).await?;
    authoring
        .set_policy(&EmailPolicyChange::ReplaceRules { rules }, Some(revision))
        .await?;
    authoring.commit().await?;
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
    let stopped = sqlx::query!(
        r#"SELECT link_id, mode, enabled, selected_enabled, active_rule_revision,
                  consent_incarnation, policy_version
           FROM crm_email_consent WHERE team_id = $1 AND user_id = $2"#,
        team,
        OWNER
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(stopped.mode, "selected");
    assert!(!stopped.enabled && !stopped.selected_enabled);
    assert_eq!(stopped.active_rule_revision, Some(revision));

    // The legacy consent switch can't turn saved rules into all mail.
    let error = repo
        .change_email_privacy(
            team,
            OWNER,
            &EmailPolicyActor::member(),
            EmailPrivacyChange::SetConsent {
                enabled: true,
                link_id: Some(link),
            },
        )
        .await
        .unwrap_err();
    let CrmError::StorageLayerError(error) = error else {
        panic!("expected the legacy consent guard, got {error:?}");
    };
    let refused = error
        .downcast_ref::<sqlx::Error>()
        .and_then(sqlx::Error::as_database_error)
        .expect("a database error");
    assert_eq!(refused.code().as_deref(), Some("55000"));
    assert_eq!(
        refused.message(),
        "Review current contribution settings before enabling all mail"
    );

    // The policy command the share dialog sends from here.
    let service = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver)
        .with_selective_email_gate(Arc::new(StaticSelectiveGate(true)))
        .with_multi_inbox_email_gate(Arc::new(StaticMultiInboxGate(false)));
    let access = user_team_receipt(team, OWNER, TeamRole::Owner);
    let view = service.email_policy(&access, Some(link)).await?;
    assert!(!view.enabled);
    let outcome = service
        .change_email_policy(
            &access,
            EmailPolicyActor::member(),
            EmailPolicyCommand {
                request_id: Uuid::now_v7(),
                if_policy: view.token.expect("policy token"),
                link_id: Some(link),
                change: EmailPolicyChange::EnableAll {},
            },
        )
        .await?;
    assert!(outcome.enabled);
    let shared = sqlx::query!(
        r#"SELECT link_id, mode, enabled, selected_enabled, active_rule_revision,
                  consent_incarnation, policy_version
           FROM crm_email_consent WHERE team_id = $1 AND user_id = $2"#,
        team,
        OWNER
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(shared.mode, "all");
    assert!(shared.enabled && !shared.selected_enabled);
    assert!(shared.active_rule_revision.is_none());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn selected_primary_reconnect_opts_in_via_policy_authoring(
    pool: PgPool,
) -> anyhow::Result<()> {
    use chrono::Utc;
    use crm_core::email_policy_api::{
        EmailPolicyAuthoringRepository, EmailPolicyAuthoringTransaction, EmailPolicyChange,
        EmailPolicyToken,
    };

    let (team, p1, repo) = setup(&pool).await?;
    let rules = EmailRuleSet {
        schema_version: 1,
        include: vec![EmailInclusionRule::Address {
            address: "selected@client.example.com".into(),
        }],
    };
    let obs_p1 = repo.inspect_email_policy(team, OWNER).await?;
    let mut auth_p1 = repo
        .open_email_policy_authoring(
            team,
            OWNER,
            obs_p1.token.as_ref().expect("p1 legacy token"),
            true,
        )
        .await?
        .expect("authoring p1");
    let p1_rev = auth_p1.save_rule_revision(&rules).await?;
    auth_p1
        .set_policy(
            &EmailPolicyChange::ReplaceRules {
                rules: rules.clone(),
            },
            Some(p1_rev),
        )
        .await?;
    let p1_incarnation = auth_p1.state().generation.consent_incarnation;
    auth_p1.commit().await?;

    sqlx::query!(
        "UPDATE email_links SET is_sync_active = FALSE, disconnect_requested_at = now() WHERE id = $1",
        p1
    )
    .execute(&pool)
    .await?;
    let p2 = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, 'fa-owner-p2', 'owner@example.com', 'IMAP')"#,
        p2,
        OWNER
    )
    .execute(&pool)
    .await?;
    let p1_thread =
        insert_interaction(&pool, p1, "selected@client.example.com", Utc::now(), true).await?;
    let p2_thread =
        insert_interaction(&pool, p2, "selected@client.example.com", Utc::now(), true).await?;

    let obs_p2 = repo.inspect_email_policy(team, OWNER).await?;
    assert_eq!(obs_p2.link_id, Some(p2));
    assert!(!obs_p2.enabled);
    assert_eq!(obs_p2.mode, EmailContributionMode::All);
    assert!(obs_p2.rules.is_none());
    assert!(matches!(
        obs_p2.token,
        Some(EmailPolicyToken::Legacy { .. })
    ));

    let mut auth_p2 = repo
        .open_email_policy_authoring(
            team,
            OWNER,
            obs_p2.token.as_ref().expect("p2 legacy token"),
            true,
        )
        .await?
        .expect("authoring p2");
    assert_eq!(
        auth_p2.authoring_mailbox().await?.as_deref(),
        Some("owner@example.com")
    );
    let p2_rev = auth_p2.save_rule_revision(&rules).await?;
    auth_p2
        .set_policy(
            &EmailPolicyChange::ReplaceRules {
                rules: rules.clone(),
            },
            Some(p2_rev),
        )
        .await?;
    let p2_incarnation = auth_p2.state().generation.consent_incarnation;
    auth_p2.commit().await?;
    assert_ne!(p2_incarnation, p1_incarnation);
    assert!(!email_thread_allowed(&pool, team, p1_thread).await?);
    assert!(email_thread_allowed(&pool, team, p2_thread).await?);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn all_mode_primary_reconnect_keeps_incarnation_and_audit_bound_to_each_mailbox(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::email_policy_api::{
        EmailPolicyAuthoringRepository, EmailPolicyAuthoringTransaction, EmailPolicyChange,
    };

    let (team, l1, repo) = setup(&pool).await?;
    let obs1 = repo.inspect_email_policy(team, OWNER).await?;
    let mut tx1 = repo
        .open_email_policy_authoring(team, OWNER, obs1.token.as_ref().expect("token"), true)
        .await?
        .expect("tx1");
    tx1.set_policy(&EmailPolicyChange::EnableAll {}, None)
        .await?;
    let l1_event = Uuid::now_v7();
    tx1.record_audit(&NewEmailPolicyAudit {
        event_id: l1_event,
        action: EmailPolicyAuditAction::AllMailEnabled,
        actor_kind: EmailPolicyActorKind::Member,
        agent_id: None,
        agent_session_id: None,
        previous_revision: None,
        next_revision: None,
        details: serde_json::json!({"mode": "all", "enabled": true}),
    })
    .await?;
    let l1_incarnation = tx1.state().generation.consent_incarnation;
    tx1.commit().await?;

    // Disconnect L1 and connect replacement primary L2.
    sqlx::query!(
        "UPDATE email_links SET is_sync_active = FALSE, disconnect_requested_at = now() WHERE id = $1",
        l1
    )
    .execute(&pool)
    .await?;
    let l2 = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider)
           VALUES ($1, $2, 'fa-owner-all-l2', 'owner@example.com', 'OUTLOOK')"#,
        l2,
        OWNER
    )
    .execute(&pool)
    .await?;

    // Opting L2 in via SetConsent must NOT transfer L1's incarnation or version onto L2.
    repo.change_email_privacy(
        team,
        OWNER,
        &EmailPolicyActor::member(),
        EmailPrivacyChange::SetConsent {
            enabled: true,
            link_id: Some(l2),
        },
    )
    .await?;
    let l2_consent = sqlx::query!(
        "SELECT link_id, consent_incarnation, policy_version FROM crm_email_consent WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(l2_consent.link_id, l2);
    assert!(l2_consent.consent_incarnation.is_none());
    assert_eq!(l2_consent.policy_version, 0);

    // Withdrawing L2 via SetConsent records a legacy withdrawal on L2 (incarnation NULL), not L1's incarnation.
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

    // Enabling L2 via policy authoring mints a distinct incarnation and keeps L2's transaction audit scoped to L2.
    let obs2 = repo.inspect_email_policy(team, OWNER).await?;
    let mut tx2 = repo
        .open_email_policy_authoring(team, OWNER, obs2.token.as_ref().expect("l2 token"), true)
        .await?
        .expect("tx2");
    tx2.set_policy(&EmailPolicyChange::EnableAll {}, None)
        .await?;
    let l2_event = Uuid::now_v7();
    tx2.record_audit(&NewEmailPolicyAudit {
        event_id: l2_event,
        action: EmailPolicyAuditAction::AllMailEnabled,
        actor_kind: EmailPolicyActorKind::Member,
        agent_id: None,
        agent_session_id: None,
        previous_revision: None,
        next_revision: None,
        details: serde_json::json!({"mode": "all", "enabled": true}),
    })
    .await?;
    let l2_incarnation = tx2.state().generation.consent_incarnation;
    assert_ne!(l2_incarnation, l1_incarnation);
    let l2_tx_audit = tx2.audit_page(None).await?;
    assert!(l2_tx_audit.iter().all(|event| event.link_id == l2));
    tx2.commit().await?;

    let l1_audit = sqlx::query!(
        "SELECT link_id, consent_incarnation FROM crm_email_policy_audit WHERE team_id = $1 AND event_id = $2",
        team,
        l1_event
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(l1_audit.link_id, l1);
    assert_eq!(l1_audit.consent_incarnation, Some(l1_incarnation));

    let withdrawn_audit = sqlx::query!(
        "SELECT link_id, consent_incarnation FROM crm_email_policy_audit WHERE team_id = $1 AND action = 'withdrawn'",
        team
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(withdrawn_audit.link_id, l2);
    assert_eq!(withdrawn_audit.consent_incarnation, None);
    Ok(())
}
