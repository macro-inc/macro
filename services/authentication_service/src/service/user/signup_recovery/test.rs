use std::sync::Mutex;

use macro_db_client::user::signup_recovery::{ExistingSignupAccount, ExistingSignupProfile};
use upstream_error::{UpstreamError, UpstreamFailure};
use uuid::Uuid;

use super::*;

struct FakePort {
    existing: Option<ExistingSignupAccount>,
    fusionauth_result: Option<Result<FusionAuthUserPresence, UpstreamError>>,
    is_agent: bool,
    rekey_wins: bool,
    cleanup_error: Option<&'static str>,
    calls: Mutex<Vec<String>>,
}

impl Default for FakePort {
    fn default() -> Self {
        Self {
            existing: None,
            fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
            is_agent: false,
            rekey_wins: true,
            cleanup_error: None,
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl FakePort {
    fn record(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl SignupRecoveryPort for FakePort {
    async fn find_existing_account(
        &self,
        email: &str,
    ) -> anyhow::Result<Option<ExistingSignupAccount>> {
        self.record(format!("find:{email}"));
        Ok(self.existing.clone())
    }

    async fn resolve_is_agent(&self, email: &str, requested_agent: bool) -> anyhow::Result<bool> {
        self.record(format!("is_agent:{email}:{requested_agent}"));
        Ok(requested_agent || self.is_agent)
    }

    async fn check_fusionauth_user(
        &self,
        fusionauth_user_id: &Uuid,
    ) -> Result<FusionAuthUserPresence, SignupRecoveryError> {
        self.record(format!("fusionauth:{fusionauth_user_id}"));
        match self.fusionauth_result {
            Some(Ok(presence)) => Ok(presence),
            Some(Err(upstream)) => Err(SignupRecoveryError::FusionAuthUnavailable(upstream)),
            None => panic!("FusionAuth should not have been queried"),
        }
    }

    async fn rekey_unconfirmed_signup(
        &self,
        old_id: &Uuid,
        incoming: &IncomingSignup<'_>,
        existing_user_id: &str,
        is_agent: bool,
    ) -> anyhow::Result<bool> {
        self.record(format!(
            "rekey:{old_id}->{}:{existing_user_id}:v={}:a={is_agent}",
            incoming.fusionauth_user_id, incoming.is_verified
        ));
        Ok(self.rekey_wins)
    }

    async fn cleanup_orphaned_account(&self, account_id: &Uuid) -> anyhow::Result<()> {
        self.record(format!("cleanup:{account_id}"));
        if let Some(err) = self.cleanup_error {
            return Err(anyhow::anyhow!(err));
        }
        Ok(())
    }
}

fn aborted_account(id: Uuid, email: &str) -> ExistingSignupAccount {
    ExistingSignupAccount {
        macro_user_id: id,
        account_email: email.to_string(),
        account_stripe_customer_id: "cus_aborted".to_string(),
        signup_confirmed: false,
        profile_count: 1,
        has_merge_request: false,
        has_non_cascading_fusionauth_refs: false,
        profile: Some(ExistingSignupProfile {
            user_id: format!("macro|{email}"),
            organization_id: Some(7),
            is_agent: false,
            is_deactivated: false,
            is_promoted_shared_mailbox: false,
            is_team_agent: false,
            is_email_verified: true,
        }),
    }
}

#[tokio::test]
async fn new_email_proceeds_without_querying_fusionauth() {
    let new_id = Uuid::now_v7();
    let port = FakePort {
        existing: None,
        fusionauth_result: None,
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "new@example.com",
        username: "new@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let resolution = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap();

    assert_eq!(
        resolution,
        ExistingAccountResolution::ProceedToCreate {
            cleaned_up_orphan: false
        }
    );
    assert_eq!(port.calls(), vec!["find:new@example.com"]);
}

#[tokio::test]
async fn same_fusionauth_id_skips_onboarding_including_promoted_shared_mailbox() {
    let shared_id = Uuid::now_v7();
    let mut existing = aborted_account(shared_id, "team-inbox@example.com");
    existing.signup_confirmed = true;
    existing.account_stripe_customer_id = format!("cus_shared_{shared_id}");
    existing
        .profile
        .as_mut()
        .unwrap()
        .is_promoted_shared_mailbox = true;

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: None,
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &shared_id,
        email: "team-inbox@example.com",
        username: "team-inbox@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let resolution = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap();

    assert_eq!(
        resolution,
        ExistingAccountResolution::AlreadyOnboarded {
            user_id: "macro|team-inbox@example.com".to_string(),
            organization_id: Some(7),
        }
    );
}

#[tokio::test]
async fn stranded_aborted_signup_whose_fusionauth_id_is_gone_is_adopted() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let mut existing = aborted_account(old_id, "retry@example.com");
    existing.profile.as_mut().unwrap().is_email_verified = false;
    existing.profile.as_mut().unwrap().is_agent = true;

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "retry@example.com",
        username: "retry@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let resolution = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap();

    assert_eq!(
        resolution,
        ExistingAccountResolution::AdoptedAbortedSignup(AdoptedSignup {
            user_id: "macro|retry@example.com".to_string(),
            organization_id: Some(7),
            is_agent: false,
            became_verified: true,
            became_human: true,
        })
    );
    assert_eq!(
        port.calls(),
        vec![
            "find:retry@example.com".to_string(),
            format!("fusionauth:{old_id}"),
            "is_agent:retry@example.com:false".to_string(),
            format!("rekey:{old_id}->{new_id}:macro|retry@example.com:v=true:a=false"),
        ]
    );
}

#[tokio::test]
async fn existing_fusionauth_user_active_or_deactivated_is_rejected() {
    for active in [true, false] {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let port = FakePort {
            existing: Some(aborted_account(old_id, "taken@example.com")),
            fusionauth_result: Some(Ok(FusionAuthUserPresence::Present { active })),
            ..Default::default()
        };
        let incoming = IncomingSignup {
            fusionauth_user_id: &new_id,
            email: "taken@example.com",
            username: "taken@example.com",
            is_verified: true,
            requested_agent: false,
        };

        let err = resolve_existing_signup_account(&port, &incoming)
            .await
            .unwrap_err();

        assert!(matches!(err, SignupRecoveryError::SecondaryAccountConflict));
        assert_eq!(
            port.calls(),
            vec![
                "find:taken@example.com".to_string(),
                format!("fusionauth:{old_id}"),
            ]
        );
    }
}

#[tokio::test]
async fn fusionauth_outage_fails_closed_without_modifying_account() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let port = FakePort {
        existing: Some(aborted_account(old_id, "outage@example.com")),
        fusionauth_result: Some(Err(UpstreamError {
            service: "The sign-in service",
            failure: UpstreamFailure::Unavailable,
        })),
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "outage@example.com",
        username: "outage@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let err = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap_err();

    assert!(matches!(err, SignupRecoveryError::FusionAuthUnavailable(_)));
    assert_eq!(
        port.calls(),
        vec![
            "find:outage@example.com".to_string(),
            format!("fusionauth:{old_id}"),
        ]
    );
}

#[tokio::test]
async fn protected_non_fusionauth_and_merging_accounts_are_rejected_without_touching_fusionauth() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "protected@example.com",
        username: "protected@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let cases = vec![
        {
            let mut a = aborted_account(old_id, "protected@example.com");
            a.profile.as_mut().unwrap().is_promoted_shared_mailbox = true;
            a
        },
        {
            let mut a = aborted_account(old_id, "protected@example.com");
            a.profile.as_mut().unwrap().is_team_agent = true;
            a
        },
        {
            let mut a = aborted_account(old_id, "protected@example.com");
            a.profile.as_mut().unwrap().is_deactivated = true;
            a
        },
        {
            let mut a = aborted_account(old_id, "protected@example.com");
            a.has_merge_request = true;
            a
        },
        {
            let mut a = aborted_account(old_id, "protected@example.com");
            a.account_stripe_customer_id = format!("cus_shared_{old_id}");
            a
        },
        {
            let mut a = aborted_account(old_id, "protected@example.com");
            a.account_stripe_customer_id = format!("cus_agent_{old_id}");
            a
        },
    ];

    for existing in cases {
        let port = FakePort {
            existing: Some(existing),
            fusionauth_result: None,
            ..Default::default()
        };

        let err = resolve_existing_signup_account(&port, &incoming)
            .await
            .unwrap_err();
        assert!(matches!(err, SignupRecoveryError::SecondaryAccountConflict));
        assert_eq!(port.calls(), vec!["find:protected@example.com"]);
    }
}

#[tokio::test]
async fn failed_account_deletion_is_cleaned_up_never_adopted() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let mut existing = aborted_account(old_id, "deleted@example.com");
    existing.signup_confirmed = true;

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "deleted@example.com",
        username: "deleted@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let resolution = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap();

    assert_eq!(
        resolution,
        ExistingAccountResolution::ProceedToCreate {
            cleaned_up_orphan: true
        }
    );
    assert_eq!(
        port.calls(),
        vec![
            "find:deleted@example.com".to_string(),
            format!("fusionauth:{old_id}"),
            format!("cleanup:{old_id}"),
        ]
    );
}

#[tokio::test]
async fn profileless_orphan_macro_user_is_cleaned_up_when_fusionauth_user_is_gone() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let existing = ExistingSignupAccount {
        macro_user_id: old_id,
        account_email: "orphan@example.com".to_string(),
        account_stripe_customer_id: "cus_orphan".to_string(),
        signup_confirmed: true,
        profile_count: 0,
        has_merge_request: false,
        has_non_cascading_fusionauth_refs: false,
        profile: None,
    };

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "orphan@example.com",
        username: "orphan@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let resolution = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap();

    assert_eq!(
        resolution,
        ExistingAccountResolution::ProceedToCreate {
            cleaned_up_orphan: true
        }
    );
    assert_eq!(
        port.calls(),
        vec![
            "find:orphan@example.com".to_string(),
            format!("fusionauth:{old_id}"),
            format!("cleanup:{old_id}"),
        ]
    );
}

#[tokio::test]
async fn cleanup_failure_blocks_signup_fail_closed() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let mut existing = aborted_account(old_id, "stuck@example.com");
    existing.signup_confirmed = true;

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
        cleanup_error: Some("vault purge unavailable"),
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "stuck@example.com",
        username: "stuck@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let err = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap_err();

    assert!(matches!(err, SignupRecoveryError::Infrastructure(_)));
}

#[tokio::test]
async fn concurrent_claim_of_aborted_signup_returns_error() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let port = FakePort {
        existing: Some(aborted_account(old_id, "race@example.com")),
        fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
        rekey_wins: false,
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "race@example.com",
        username: "race@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let err = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap_err();

    assert!(matches!(err, SignupRecoveryError::ConcurrentClaim));
}

#[tokio::test]
async fn unconfirmed_account_with_non_cascading_refs_is_cleaned_up_never_adopted() {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let mut existing = aborted_account(old_id, "linked@example.com");
    existing.has_non_cascading_fusionauth_refs = true;

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: Some(Ok(FusionAuthUserPresence::Absent)),
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "linked@example.com",
        username: "linked@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let resolution = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap();

    assert_eq!(
        resolution,
        ExistingAccountResolution::ProceedToCreate {
            cleaned_up_orphan: true
        }
    );
    assert_eq!(
        port.calls(),
        vec![
            "find:linked@example.com".to_string(),
            format!("fusionauth:{old_id}"),
            format!("cleanup:{old_id}"),
        ]
    );
}

#[tokio::test]
async fn secondary_email_match_is_rejected_without_touching_fusionauth_or_cleanup() {
    let primary_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let mut existing = aborted_account(primary_id, "primary@example.com");
    existing.signup_confirmed = true;
    existing.profile_count = 2;
    existing.profile.as_mut().unwrap().user_id = "macro|secondary@example.com".to_string();

    let port = FakePort {
        existing: Some(existing),
        fusionauth_result: None,
        ..Default::default()
    };
    let incoming = IncomingSignup {
        fusionauth_user_id: &new_id,
        email: "secondary@example.com",
        username: "secondary@example.com",
        is_verified: true,
        requested_agent: false,
    };

    let err = resolve_existing_signup_account(&port, &incoming)
        .await
        .unwrap_err();

    assert!(matches!(err, SignupRecoveryError::SecondaryAccountConflict));
    assert_eq!(port.calls(), vec!["find:secondary@example.com".to_string()]);
}
