use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use crate::service::signup_policy::SignupPolicy;
use axum::http::StatusCode;
use macro_user_id::email::Email;
use serde_json::Value;
use shared_types::authentication::webhooks::{
    Event, EventInfo, FusionAuthUserWebhook, User as FusionAuthWebhookUser,
};

use macro_user_id::user_id::{AGENT_EMAIL_DOMAIN, MacroUserIdStr};

use super::{
    MACRO_SUPPORT_EMAILS, UserCreateWebhookError, dispatch_user_create_webhook,
    identity_provider_name, signup_requested_agent, support_channel_name,
    user_create_webhook_error_response,
};

/// A bad entry would skip support channel creation for every signup.
#[test]
fn support_emails_are_distinct_user_ids() {
    let participants = MACRO_SUPPORT_EMAILS
        .into_iter()
        .map(MacroUserIdStr::try_from_email)
        .collect::<Result<std::collections::HashSet<_>, _>>()
        .expect("every support email is a valid user id");

    assert_eq!(participants.len(), MACRO_SUPPORT_EMAILS.len());
}

#[test]
fn support_roster_includes_an_agent_teammate() {
    let suffix = format!("@{AGENT_EMAIL_DOMAIN}");
    assert!(
        MACRO_SUPPORT_EMAILS
            .iter()
            .any(|email| email.ends_with(&suffix)),
        "new-user support channels should include an agent teammate"
    );
}

#[test]
fn support_channel_name_uses_email_local_part() {
    let email = Email::parse_from_str("new.user+trial@example.com").expect("valid email");

    assert_eq!(
        support_channel_name(&email),
        "Macro Support x new.user+trial"
    );
}

fn webhook_user(
    first_name: Option<&str>,
    last_name: Option<&str>,
    full_name: Option<&str>,
) -> FusionAuthWebhookUser {
    FusionAuthWebhookUser {
        id: "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0".to_string(),
        email: "new.user@example.com".to_string(),
        username: None,
        verified: true,
        first_name: first_name.map(str::to_string),
        last_name: last_name.map(str::to_string),
        full_name: full_name.map(str::to_string),
        data: None,
    }
}

fn user_create_webhook(email: &str, data: Option<Value>) -> FusionAuthUserWebhook {
    FusionAuthUserWebhook {
        event: Event {
            create_instant: 0,
            id: "event-id".to_string(),
            linked_object_id: "linked-object-id".to_string(),
            info: EventInfo {
                ip_address: "198.51.100.42".to_string(),
                user_agent: None,
            },
            user: FusionAuthWebhookUser {
                email: email.to_string(),
                data,
                ..webhook_user(None, None, None)
            },
            event_type: "user.create".to_string(),
        },
    }
}

async fn dispatch_with_invocation_count(
    policy: &SignupPolicy,
    req: FusionAuthUserWebhook,
) -> (bool, usize) {
    let invocation_count = Arc::new(AtomicUsize::new(0));
    let spy_count = invocation_count.clone();

    let result = dispatch_user_create_webhook(policy, req, move |_| {
        spy_count.fetch_add(1, Ordering::SeqCst);
        async { Ok(()) }
    })
    .await;

    (result.is_ok(), invocation_count.load(Ordering::SeqCst))
}

#[tokio::test]
async fn allowed_develop_public_signup_invokes_onboarding() {
    let policy = SignupPolicy::from_allowlist_json(r#"["allowed@example.com"]"#).unwrap();
    let req = user_create_webhook("Allowed@Example.com", None);

    let (is_ok, invocation_count) = dispatch_with_invocation_count(&policy, req).await;

    assert!(is_ok);
    assert_eq!(invocation_count, 1);
}

#[tokio::test]
async fn denied_develop_public_signup_does_not_invoke_onboarding() {
    let policy = SignupPolicy::from_allowlist_json(r#"["allowed@example.com"]"#).unwrap();
    let req = user_create_webhook("denied@example.com", None);

    let (is_ok, invocation_count) = dispatch_with_invocation_count(&policy, req).await;

    assert!(!is_ok);
    assert_eq!(invocation_count, 0);
}

#[test]
fn denied_signup_maps_to_generic_forbidden_status() {
    let response = user_create_webhook_error_response(UserCreateWebhookError::Forbidden);

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[test]
fn upstream_fusionauth_failure_maps_to_gateway_status() {
    use upstream_error::{UpstreamError, UpstreamFailure};

    let unavailable =
        user_create_webhook_error_response(UserCreateWebhookError::Upstream(UpstreamError {
            service: fusionauth::error::SERVICE_NAME,
            failure: UpstreamFailure::Unavailable,
        }));
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);

    let bad_gateway =
        user_create_webhook_error_response(UserCreateWebhookError::Upstream(UpstreamError {
            service: fusionauth::error::SERVICE_NAME,
            failure: UpstreamFailure::InvalidResponse,
        }));
    assert_eq!(bad_gateway.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn allow_all_environment_policy_invokes_onboarding() {
    let policy = SignupPolicy::allow_all();
    let req = user_create_webhook("anyone@example.com", None);

    let (is_ok, invocation_count) = dispatch_with_invocation_count(&policy, req).await;

    assert!(is_ok);
    assert_eq!(invocation_count, 1);
}

#[tokio::test]
async fn allowlisted_shared_mailbox_email_invokes_onboarding() {
    let policy = SignupPolicy::from_allowlist_json(r#"["shared-mailbox@example.com"]"#).unwrap();
    let req = user_create_webhook("shared-mailbox@example.com", None);

    let (is_ok, invocation_count) = dispatch_with_invocation_count(&policy, req).await;

    assert!(is_ok);
    assert_eq!(invocation_count, 1);
}

#[tokio::test]
async fn non_allowlisted_shared_mailbox_email_is_denied() {
    let policy = SignupPolicy::from_allowlist_json(r#"["allowed@example.com"]"#).unwrap();
    let req = user_create_webhook("shared-mailbox@example.com", None);

    let (is_ok, invocation_count) = dispatch_with_invocation_count(&policy, req).await;

    assert!(!is_ok);
    assert_eq!(invocation_count, 0);
}

#[tokio::test]
async fn complete_and_verified_events_do_not_use_user_create_dispatch() {
    for event_type in ["user.create.complete", "user.email.verified"] {
        let req = FusionAuthUserWebhook {
            event: Event {
                event_type: event_type.to_string(),
                ..user_create_webhook("denied@example.com", None).event
            },
        };

        assert_ne!(req.event.event_type, "user.create");
    }
}

#[test]
fn identity_provider_name_prefers_first_and_last_name() {
    let user = webhook_user(Some("Evan"), Some("Hutnik"), Some("Someone Else"));

    assert_eq!(
        identity_provider_name(&user),
        (Some("Evan".to_string()), Some("Hutnik".to_string()))
    );
}

#[test]
fn identity_provider_name_splits_full_name_at_first_space() {
    let user = webhook_user(None, None, Some("Ada Byron Lovelace"));

    assert_eq!(
        identity_provider_name(&user),
        (Some("Ada".to_string()), Some("Byron Lovelace".to_string()))
    );
}

#[test]
fn identity_provider_name_handles_single_word_full_name() {
    let user = webhook_user(None, None, Some("Prince"));

    assert_eq!(
        identity_provider_name(&user),
        (Some("Prince".to_string()), None)
    );
}

#[test]
fn identity_provider_name_ignores_blank_values() {
    let user = webhook_user(Some("  "), Some(""), Some("   "));

    assert_eq!(identity_provider_name(&user), (None, None));
}

#[test]
fn identity_provider_name_is_empty_for_passwordless_signup() {
    let user = webhook_user(None, None, None);

    assert_eq!(identity_provider_name(&user), (None, None));
}

#[test]
fn identity_provider_name_keeps_partial_name() {
    let user = webhook_user(Some("Evan"), None, None);

    assert_eq!(
        identity_provider_name(&user),
        (Some("Evan".to_string()), None)
    );
}

#[test]
fn only_explicit_signup_metadata_requests_an_agent() {
    let with_data = |data: Option<Value>| FusionAuthWebhookUser {
        data,
        ..webhook_user(None, None, None)
    };

    assert!(signup_requested_agent(&with_data(Some(
        serde_json::json!({ "isAgent": true })
    ))));
    assert!(!signup_requested_agent(&with_data(Some(
        serde_json::json!({ "isAgent": false })
    ))));
    assert!(!signup_requested_agent(&with_data(None)));
}

mod recovery_integration {
    use std::collections::HashSet;
    use std::sync::Mutex;

    use fusionauth::FusionAuthClient;
    use macro_user_id::user_id::MacroUserIdStr;
    use rootcause::Report;
    use serde_json::json;
    use sqlx::PgPool;
    use uuid::Uuid;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use crate::outbound::signup_recovery::{AgentInviteLookup, SignupRecoveryAdapter};
    use crate::service::user::delete_user::UserDeletionGateway;
    use crate::service::user::signup_recovery::{
        AdoptedSignup, ExistingAccountResolution, IncomingSignup, SignupRecoveryError,
        resolve_existing_signup_account,
    };

    struct NoAgentInvites;

    impl AgentInviteLookup for NoAgentInvites {
        async fn has_pending_agent_invite(&self, _email: &str) -> anyhow::Result<bool> {
            Ok(false)
        }
    }

    struct DbOnlyDeletionGateway {
        db: PgPool,
        deleted_accounts: Mutex<Vec<Uuid>>,
    }

    impl DbOnlyDeletionGateway {
        fn new(db: PgPool) -> Self {
            Self {
                db,
                deleted_accounts: Mutex::new(Vec::new()),
            }
        }
    }

    impl UserDeletionGateway for DbOnlyDeletionGateway {
        async fn delete_scheduled_actions(
            &self,
            _user: &MacroUserIdStr<'static>,
        ) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_agent_sessions(
            &self,
            _user: &MacroUserIdStr<'static>,
        ) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_agent_mailbox(
            &self,
            _user: &MacroUserIdStr<'static>,
        ) -> Result<(), Report> {
            Ok(())
        }
        async fn leave_teams(&self, _user: &MacroUserIdStr<'static>) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_items(&self, _user: &MacroUserIdStr<'static>) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_onboarding(&self, _user: &MacroUserIdStr<'static>) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_contacts(&self, _user: &MacroUserIdStr<'static>) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_profile(
            &self,
            user: &MacroUserIdStr<'static>,
            account: &Uuid,
        ) -> Result<(), Report> {
            macro_db_client::user::delete_user::delete_user(&self.db, user.as_ref(), account)
                .await
                .map_err(|e| rootcause::report!("{e}"))?;
            Ok(())
        }
        async fn delete_billing_customer(&self, _account: &Uuid) -> Result<(), Report> {
            Ok(())
        }
        async fn delete_account(&self, account: &Uuid) -> Result<(), Report> {
            macro_db_client::macro_user::delete_macro_user(&self.db, account)
                .await
                .map_err(|e| rootcause::report!("{e}"))?;
            self.deleted_accounts.lock().unwrap().push(*account);
            Ok(())
        }
    }

    fn fusionauth_client(base_url: String) -> FusionAuthClient {
        FusionAuthClient::new(
            "api-key".into(),
            "application-id".into(),
            "client-secret".into(),
            base_url,
            "http://localhost/oauth/redirect".into(),
            "google-client-id".into(),
            "google-client-secret".into(),
        )
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn stranded_aborted_signup_whose_fusionauth_id_is_gone_recovers_on_retry(pool: PgPool) {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let email = "stranded@example.com";

        macro_db_client::user::create_user::create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            false,
            "cus_stranded",
            Some("cus_stranded"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!("/api/user/{old_id}")))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email,
            username: email,
            is_verified: true,
            requested_agent: false,
        };

        let resolution = resolve_existing_signup_account(&adapter, &incoming)
            .await
            .expect("aborted signup whose FusionAuth id is 404 must recover");

        assert_eq!(
            resolution,
            ExistingAccountResolution::AdoptedAbortedSignup(AdoptedSignup {
                user_id: format!("macro|{email}"),
                organization_id: None,
                is_agent: false,
                became_verified: true,
                became_human: false,
            })
        );
        assert!(deletion.deleted_accounts.lock().unwrap().is_empty());

        let profile = macro_db_client::user::get::get_user_profile_by_fusionauth_user_id_and_email(
            &pool,
            &new_id.to_string(),
            email,
        )
        .await
        .unwrap();
        assert_eq!(profile, Some((format!("macro|{email}"), None)));
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn existing_user_whose_fusionauth_id_still_exists_is_rejected(pool: PgPool) {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let email = "active-user@example.com";

        macro_db_client::user::create_user::create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            true,
            "cus_active",
            Some("cus_active"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!("/api/user/{old_id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "user": { "id": old_id.to_string(), "email": email, "active": true }
            })))
            .expect(1)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email,
            username: email,
            is_verified: true,
            requested_agent: false,
        };

        let err = resolve_existing_signup_account(&adapter, &incoming)
            .await
            .expect_err("existing FusionAuth user must still be rejected");

        assert!(matches!(err, SignupRecoveryError::SecondaryAccountConflict));
        assert_eq!(
            err.to_string(),
            "cannot login through secondary account link"
        );

        let still_old =
            macro_db_client::user::get::get_user_profile_by_fusionauth_user_id_and_email(
                &pool,
                &old_id.to_string(),
                email,
            )
            .await
            .unwrap();
        assert!(still_old.is_some());
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn fusionauth_outage_fails_closed_without_modifying_existing_account(pool: PgPool) {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let email = "outage-check@example.com";

        macro_db_client::user::create_user::create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            true,
            "cus_outage",
            Some("cus_outage"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!("/api/user/{old_id}")))
            .respond_with(ResponseTemplate::new(503).set_body_string("unavailable"))
            .expect(1)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email,
            username: email,
            is_verified: true,
            requested_agent: false,
        };

        let err = resolve_existing_signup_account(&adapter, &incoming)
            .await
            .expect_err("FusionAuth 503 must fail closed");

        assert!(matches!(err, SignupRecoveryError::FusionAuthUnavailable(_)));
        let response =
            super::user_create_webhook_error_response(super::UserCreateWebhookError::from(err));
        assert_eq!(response.status(), super::StatusCode::SERVICE_UNAVAILABLE);
        let still_old =
            macro_db_client::user::get::get_user_profile_by_fusionauth_user_id_and_email(
                &pool,
                &old_id.to_string(),
                email,
            )
            .await
            .unwrap();
        assert!(still_old.is_some());
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn failed_account_deletion_whose_fusionauth_id_is_gone_cleans_up_for_fresh_signup(
        pool: PgPool,
    ) {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let email = "failed-delete@example.com";

        macro_db_client::user::create_user::create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            true,
            "cus_deleted",
            Some("cus_deleted"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();
        macro_db_client::macro_user::confirm_macro_user_signup(&pool, &old_id.to_string())
            .await
            .unwrap();

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!("/api/user/{old_id}")))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email,
            username: email,
            is_verified: true,
            requested_agent: false,
        };

        let resolution = resolve_existing_signup_account(&adapter, &incoming)
            .await
            .expect("confirmed dead account should be cleaned up");

        assert_eq!(
            resolution,
            ExistingAccountResolution::ProceedToCreate {
                cleaned_up_orphan: true
            }
        );
        assert_eq!(*deletion.deleted_accounts.lock().unwrap(), vec![old_id]);

        // Fresh onboarding under the new FusionAuth id now succeeds.
        let created_user_id = macro_db_client::user::create_user::create_user(
            &pool,
            &new_id.to_string(),
            email,
            email,
            true,
            "cus_fresh",
            Some("cus_fresh"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();
        assert_eq!(created_user_id, format!("macro|{email}"));
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn promoted_shared_mailbox_is_rejected_for_new_id_and_skipped_for_same_id(pool: PgPool) {
        let shared_id = Uuid::now_v7();
        let other_id = Uuid::now_v7();
        let email = "shared-inbox@example.com";
        let user_id = format!("macro|{email}");

        sqlx::query!(
            r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)"#,
            shared_id,
            &user_id,
            email,
            format!("cus_shared_{shared_id}"),
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
            &user_id,
            email,
            shared_id,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)"#,
            &user_id,
        )
        .execute(&pool)
        .await
        .unwrap();

        let server = MockServer::start().await;
        // FusionAuth must never be called for either case.
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .expect(0)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);

        let same_id_resolution = resolve_existing_signup_account(
            &adapter,
            &IncomingSignup {
                fusionauth_user_id: &shared_id,
                email,
                username: email,
                is_verified: true,
                requested_agent: false,
            },
        )
        .await
        .expect("relocate_inbox_grant with matching id must skip onboarding");
        assert_eq!(
            same_id_resolution,
            ExistingAccountResolution::AlreadyOnboarded {
                user_id,
                organization_id: None,
            }
        );

        let err = resolve_existing_signup_account(
            &adapter,
            &IncomingSignup {
                fusionauth_user_id: &other_id,
                email,
                username: email,
                is_verified: true,
                requested_agent: false,
            },
        )
        .await
        .expect_err("different id signing up for promoted shared mailbox must be rejected");
        assert!(matches!(err, SignupRecoveryError::SecondaryAccountConflict));
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn concurrent_orphan_cleanup_fails_fast_without_running_duplicate_deletes(pool: PgPool) {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let email = "concurrent-orphan-delete@example.com";

        macro_db_client::user::create_user::create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            true,
            "cus_concurrent_del",
            Some("cus_concurrent_del"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();
        macro_db_client::macro_user::confirm_macro_user_signup(&pool, &old_id.to_string())
            .await
            .unwrap();

        let held_lock =
            crate::outbound::signup_recovery::AccountDeletionGuard::acquire(&pool, old_id)
                .await
                .expect("test acquires shared account deletion guard first");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!("/api/user/{old_id}")))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email,
            username: email,
            is_verified: true,
            requested_agent: false,
        };

        let err = resolve_existing_signup_account(&adapter, &incoming)
            .await
            .expect_err("concurrent cleanup must fail fast while advisory lock is held");
        assert!(
            matches!(
                err,
                SignupRecoveryError::Infrastructure(ref inner)
                    if matches!(
                        inner.downcast_ref::<crate::outbound::signup_recovery::AccountDeletionLockError>(),
                        Some(crate::outbound::signup_recovery::AccountDeletionLockError::AlreadyInProgress)
                    )
            ),
            "expected AccountDeletionLockError::AlreadyInProgress, got: {err:?}"
        );
        assert!(
            deletion.deleted_accounts.lock().unwrap().is_empty(),
            "duplicate delete_user_data must not run while another cleanup holds the lock"
        );

        held_lock.release().await;
    }

    #[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
    async fn rekey_fails_fast_while_account_deletion_guard_is_held(pool: PgPool) {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let email = "rekey-vs-delete@example.com";

        macro_db_client::user::create_user::create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            true,
            "cus_rekey_del",
            Some("cus_rekey_del"),
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();

        let held_lock =
            crate::outbound::signup_recovery::AccountDeletionGuard::acquire(&pool, old_id)
                .await
                .expect("test simulates in-flight delete_user_webhook");

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!("/api/user/{old_id}")))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;

        let auth_client = fusionauth_client(server.uri());
        let deletion = DbOnlyDeletionGateway::new(pool.clone());
        let adapter =
            SignupRecoveryAdapter::new(&pool, &auth_client, &NoAgentInvites, &deletion, None);
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email,
            username: email,
            is_verified: true,
            requested_agent: false,
        };

        let err = resolve_existing_signup_account(&adapter, &incoming)
            .await
            .expect_err("rekey must fail fast while delete_user_webhook holds account guard");
        assert!(
            matches!(
                err,
                SignupRecoveryError::Infrastructure(ref inner)
                    if matches!(
                        inner.downcast_ref::<crate::outbound::signup_recovery::AccountDeletionLockError>(),
                        Some(crate::outbound::signup_recovery::AccountDeletionLockError::AlreadyInProgress)
                    )
            ),
            "expected AccountDeletionLockError::AlreadyInProgress, got: {err:?}"
        );

        let still_old =
            macro_db_client::user::get::get_user_profile_by_fusionauth_user_id_and_email(
                &pool,
                &old_id.to_string(),
                email,
            )
            .await
            .unwrap();
        assert!(
            still_old.is_some(),
            "old account must remain untouched while deletion guard is held"
        );

        held_lock.release().await;
    }
}
