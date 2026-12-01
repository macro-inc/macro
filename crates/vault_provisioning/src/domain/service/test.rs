use super::{
    fakes::{Call, FakeClock, FakeVault, Fault, Team, stored, trust},
    *,
};
use uuid::Uuid;

const TEAM: TeamId = TeamId(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0272));
const BUDGET: Duration = Duration::from_secs(8);
const NAMESPACE: &str = "team-00000000-0000-7000-8000-000000000272";

fn provisioner_over(vault: &FakeVault) -> TeamVaultProvisioner<FakeVault, FakeClock> {
    TeamVaultProvisioner::new(
        vault.clone(),
        FakeClock::new(),
        TeamVaultSpec::embedded().expect("spec"),
    )
}

/// Leaves one piece of a provisioned team differing from the spec.
type BreakIt = Box<dyn Fn(&mut fakes::Vault)>;

const EVERY_PIECE: [Piece; 9] = [
    Piece::LifecycleRole,
    Piece::Namespace,
    Piece::PasswordsMount,
    Piece::TotpMount,
    Piece::KvConfig,
    Piece::MacroAuth,
    Piece::JwtConfig,
    Piece::ServicePolicy,
    Piece::ServiceRole,
];

#[tokio::test]
async fn a_fresh_team_gets_every_piece_lifecycle_role_first() {
    let vault = FakeVault::new();
    let provisioner = provisioner_over(&vault);

    let provisioned = provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");

    assert_eq!(provisioned.created, EVERY_PIECE);
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Ready));
    let snapshot = vault.snapshot();
    let team = &snapshot.teams[NAMESPACE];
    assert_eq!(
        team.kv,
        Some(KvConfig {
            max_versions: 100,
            cas_required: true
        })
    );
    assert_eq!(team.auth["macro"], "jwt");
    let role = &team.role.as_ref().expect("role").role;
    assert_eq!(role.bound_claims["team_id"], TEAM.0.to_string());
    assert_eq!(role.token_policies, ["passwords-service"]);
    assert_eq!(
        snapshot.lifecycle[NAMESPACE].role.token_policies,
        ["passwords-lifecycle"]
    );
    // Trusted keys are sent trimmed, the way OpenBao stores them.
    assert_eq!(
        team.jwt.as_ref().expect("config").trust.public_keys,
        ["-----BEGIN PUBLIC KEY-----\nsynthetic\n-----END PUBLIC KEY-----"]
    );
}

#[tokio::test]
async fn a_healthy_team_gets_no_writes() {
    let vault = FakeVault::new();
    let provisioner = provisioner_over(&vault);
    provisioner.provision(TEAM, BUDGET).await.expect("first");
    let writes = vault.writes().len();
    let before = vault.snapshot();

    let again = provisioner.provision(TEAM, BUDGET).await.expect("again");

    assert_eq!(again, Provisioned { created: vec![] });
    assert!(!again.created_any());
    assert_eq!(vault.writes().len(), writes);
    assert_eq!(vault.snapshot(), before);
}

#[tokio::test]
async fn an_unknown_team_is_absent_even_with_its_lifecycle_role() {
    let vault = FakeVault::new();
    let provisioner = provisioner_over(&vault);
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Absent));

    let spec = TeamVaultSpec::embedded().expect("spec");
    vault.change(|vault| {
        vault
            .lifecycle
            .insert(NAMESPACE.into(), stored(spec.lifecycle_role(TEAM)));
    });

    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Absent));
    assert_eq!(vault.writes(), []);
}

#[tokio::test]
async fn a_partial_setup_inspects_partial_and_resumes() {
    let vault = FakeVault::new();
    let spec = TeamVaultSpec::embedded().expect("spec");
    // A crash after the namespace and its first mount.
    vault.change(|vault| {
        vault
            .lifecycle
            .insert(NAMESPACE.into(), stored(spec.lifecycle_role(TEAM)));
        vault.tainted.insert(NAMESPACE.into(), false);
        vault.teams.insert(
            NAMESPACE.into(),
            Team {
                mounts: [(
                    "passwords".to_owned(),
                    Engine {
                        kind: "kv".into(),
                        options: [("version".to_owned(), "2".to_owned())].into(),
                    },
                )]
                .into(),
                kv: Some(KvConfig {
                    max_versions: 0,
                    cas_required: false,
                }),
                ..Team::default()
            },
        );
    });
    let provisioner = provisioner_over(&vault);

    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Partial));
    assert_eq!(vault.writes(), []);

    let provisioned = provisioner.provision(TEAM, BUDGET).await.expect("resume");
    assert_eq!(
        provisioned.created,
        [
            Piece::TotpMount,
            Piece::KvConfig,
            Piece::MacroAuth,
            Piece::JwtConfig,
            Piece::ServicePolicy,
            Piece::ServiceRole,
        ]
    );
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Ready));
}

#[tokio::test]
async fn every_incompatible_piece_is_refused_and_left_unchanged() {
    let kv_v1 = Engine {
        kind: "kv".into(),
        options: [("version".to_owned(), "1".to_owned())].into(),
    };
    let cases: [(Piece, BreakIt); 11] = [
        (
            Piece::LifecycleRole,
            Box::new(|vault| {
                let role = vault.lifecycle.get_mut(NAMESPACE).expect("role");
                role.role.token_policies = vec!["default".into()];
            }),
        ),
        (
            Piece::PasswordsMount,
            Box::new(move |vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.mounts.insert("passwords".into(), kv_v1.clone());
            }),
        ),
        (
            Piece::TotpMount,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                let mount = team.mounts.get_mut("totp").expect("totp");
                mount.kind = "kv".into();
            }),
        ),
        (
            Piece::KvConfig,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.kv = Some(KvConfig {
                    max_versions: 5,
                    cas_required: true,
                });
            }),
        ),
        (
            Piece::MacroAuth,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.auth.insert("macro".into(), "approle".into());
            }),
        ),
        (
            Piece::JwtConfig,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                let config = team.jwt.as_mut().expect("config");
                config.trust.issuer = "someone-else".into();
            }),
        ),
        (
            Piece::JwtConfig,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.jwt.as_mut().expect("config").uses_discovery = true;
            }),
        ),
        (
            Piece::ServicePolicy,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.policy = Some(r#"path "*" { capabilities = ["read"] }"#.into());
            }),
        ),
        (
            Piece::ServiceRole,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                let role = team.role.as_mut().expect("role");
                role.role.bound_audiences = vec!["someone-else".into()];
            }),
        ),
        (
            Piece::ServiceRole,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.role.as_mut().expect("role").token_period = Duration::from_secs(86_400);
            }),
        ),
        (
            Piece::ServiceRole,
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.role.as_mut().expect("role").token_bound_cidrs = vec!["10.0.0.0/8".into()];
            }),
        ),
    ];
    for (piece, break_it) in cases {
        let vault = FakeVault::new();
        let provisioner = provisioner_over(&vault);
        provisioner
            .provision(TEAM, BUDGET)
            .await
            .expect("provision");
        vault.change(|vault| break_it(vault));
        let before = vault.snapshot();
        let writes = vault.writes().len();

        assert_eq!(
            provisioner.provision(TEAM, BUDGET).await,
            Err(ProvisionError::Incompatible(piece)),
            "{piece:?}"
        );
        assert_eq!(vault.snapshot(), before, "{piece:?}");
        assert_eq!(vault.writes().len(), writes, "{piece:?}");
        assert_eq!(
            provisioner.inspect(TEAM).await,
            Ok(Readiness::Incompatible(piece))
        );
    }
}

#[tokio::test]
async fn a_passed_deadline_creates_no_namespace() {
    let vault = FakeVault::new();
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, Duration::ZERO).await,
        Err(ProvisionError::DeadlinePassed)
    );
    let snapshot = vault.snapshot();
    assert!(!snapshot.tainted.contains_key(NAMESPACE));
    assert!(!vault.writes().contains(&Call::CreateNamespace));
    // The lifecycle role is written before the namespace, so a deadline
    // between them leaves a role and no namespace, never the reverse.
    assert!(snapshot.lifecycle.contains_key(NAMESPACE));
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Absent));

    let provisioned = provisioner.provision(TEAM, BUDGET).await.expect("retry");
    assert_eq!(provisioned.created[0], Piece::Namespace);
    assert!(!provisioned.created.contains(&Piece::LifecycleRole));
}

#[tokio::test]
async fn a_namespace_that_stays_tainted_is_busy_after_the_bound() {
    let vault = FakeVault::new();
    vault.change(|vault| {
        vault.tainted.insert(NAMESPACE.into(), true);
    });
    let clock = FakeClock::new();
    let provisioner = TeamVaultProvisioner::new(
        vault.clone(),
        clock,
        TeamVaultSpec::embedded().expect("spec"),
    );

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::NamespaceBusy)
    );
    assert!(!vault.writes().contains(&Call::CreateNamespace));
    // One read before the loop and one per backoff step.
    let reads = vault
        .calls
        .lock()
        .expect("calls")
        .iter()
        .filter(|call| **call == Call::Namespace)
        .count();
    assert_eq!(reads, 9);
    assert_eq!(
        *provisioner.clock.slept.lock().expect("slept"),
        Duration::from_millis(2_750)
    );
    assert_eq!(
        provisioner.inspect(TEAM).await,
        Err(ProvisionError::NamespaceBusy)
    );
}

#[tokio::test]
async fn a_racing_create_waits_for_the_winner_and_does_not_claim_it() {
    let vault = FakeVault::new();
    vault.fault(Call::CreateNamespace, Fault::Racing);
    // Reads: before the loop, first loop step (missing, create races), then
    // the winner's namespace is ready.
    vault.fault(Call::Namespace, Fault::Before(Box::new(|_| {})));
    vault.fault(Call::Namespace, Fault::Before(Box::new(|_| {})));
    vault.fault(
        Call::Namespace,
        Fault::Before(Box::new(|vault| {
            vault.tainted.insert(NAMESPACE.into(), false);
            vault.teams.insert(NAMESPACE.into(), Team::default());
        })),
    );
    let provisioner = provisioner_over(&vault);

    let provisioned = provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");

    assert!(!provisioned.created.contains(&Piece::Namespace));
    assert!(provisioned.created.contains(&Piece::PasswordsMount));
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Ready));
}

#[tokio::test]
async fn a_mount_a_concurrent_caller_won_with_another_type_is_incompatible() {
    let vault = FakeVault::new();
    vault.fault(
        Call::EnableMount("totp"),
        Fault::Before(Box::new(|vault| {
            let team = vault.teams.get_mut(NAMESPACE).expect("team");
            team.mounts.insert(
                "totp".into(),
                Engine {
                    kind: "kv".into(),
                    options: Default::default(),
                },
            );
        })),
    );
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Incompatible(Piece::TotpMount))
    );
}

#[tokio::test]
async fn macro_auth_a_concurrent_caller_enabled_is_kept() {
    let vault = FakeVault::new();
    vault.fault(
        Call::EnableMacroAuth,
        Fault::Before(Box::new(|vault| {
            let team = vault.teams.get_mut(NAMESPACE).expect("team");
            team.auth.insert("macro".into(), "jwt".into());
        })),
    );
    let provisioner = provisioner_over(&vault);

    let provisioned = provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");

    assert!(!provisioned.created.contains(&Piece::MacroAuth));
    assert!(provisioned.created.contains(&Piece::ServiceRole));
}

#[tokio::test]
async fn an_initializing_kv_engine_is_retried_within_the_bound() {
    let vault = FakeVault::new();
    for _ in 0..3 {
        vault.fault(Call::KvConfig, Fault::Fail(AdminError::Initializing));
    }
    vault.fault(Call::WriteKvConfig, Fault::Fail(AdminError::Initializing));
    let provisioner = provisioner_over(&vault);

    let provisioned = provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");
    assert!(provisioned.created.contains(&Piece::KvConfig));

    let vault = FakeVault::new();
    for _ in 0..8 {
        vault.fault(Call::KvConfig, Fault::Fail(AdminError::Initializing));
    }
    let provisioner = provisioner_over(&vault);
    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(UnavailableCause::Vault))
    );
}

#[tokio::test]
async fn an_initializing_answer_outside_the_kv_engine_is_not_retried() {
    let vault = FakeVault::new();
    vault.fault(Call::JwtConfig, Fault::Fail(AdminError::Initializing));
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(UnavailableCause::Vault))
    );
    assert!(!vault.writes().contains(&Call::WriteJwtConfig));
}

#[tokio::test]
async fn a_write_lost_to_a_5xx_rereads_and_keeps_a_match() {
    let vault = FakeVault::new();
    vault.fault(
        Call::WriteJwtConfig,
        Fault::FailAfterApplying(AdminError::Unavailable),
    );
    let provisioner = provisioner_over(&vault);

    let provisioned = provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");

    assert!(!provisioned.created.contains(&Piece::JwtConfig));
    let writes = vault
        .writes()
        .iter()
        .filter(|call| **call == Call::WriteJwtConfig)
        .count();
    assert_eq!(writes, 1);
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Ready));
}

#[tokio::test]
async fn a_5xx_that_did_not_land_is_written_again() {
    let vault = FakeVault::new();
    vault.fault(
        Call::WriteServicePolicy,
        Fault::Fail(AdminError::Unavailable),
    );
    let provisioner = provisioner_over(&vault);

    let provisioned = provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");

    assert!(provisioned.created.contains(&Piece::ServicePolicy));
    let writes = vault
        .writes()
        .iter()
        .filter(|call| **call == Call::WriteServicePolicy)
        .count();
    assert_eq!(writes, 2);

    let vault = FakeVault::new();
    for _ in 0..8 {
        vault.fault(Call::WriteServiceRole, Fault::Fail(AdminError::Unavailable));
    }
    let provisioner = provisioner_over(&vault);
    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(UnavailableCause::Vault))
    );
}

#[tokio::test]
async fn a_denial_is_never_retried() {
    let vault = FakeVault::new();
    vault.fault(Call::WriteServiceRole, Fault::Fail(AdminError::Forbidden));
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(UnavailableCause::Forbidden))
    );
    let writes = vault
        .writes()
        .iter()
        .filter(|call| **call == Call::WriteServiceRole)
        .count();
    assert_eq!(writes, 1);
}

#[tokio::test]
async fn a_vault_that_does_not_redact_its_audit_log_gets_no_writes() {
    let vault = FakeVault::new();
    vault.change(|vault| vault.audit_redacts = false);
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(
            UnavailableCause::AuditNotRedacting
        ))
    );
    assert_eq!(vault.writes(), []);
}

#[tokio::test]
async fn a_vault_without_lifecycle_trust_is_not_bootstrapped() {
    let vault = FakeVault::new();
    vault.change(|vault| vault.trust = None);
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(
            UnavailableCause::NotBootstrapped
        ))
    );
    // An unknown team needs no trust to be reported absent.
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Absent));
    assert_eq!(vault.writes(), []);
}

#[tokio::test]
async fn a_lost_write_that_finds_someone_elses_value_is_incompatible() {
    let vault = FakeVault::new();
    // Another writer stores a different policy; this call's write is lost to a 5xx.
    vault.fault(
        Call::WriteServicePolicy,
        Fault::Instead(
            Box::new(|vault| {
                let team = vault.teams.get_mut(NAMESPACE).expect("team");
                team.policy = Some(r#"path "*" { capabilities = ["read"] }"#.into());
            }),
            AdminError::Unavailable,
        ),
    );
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Incompatible(Piece::ServicePolicy))
    );
    let snapshot = vault.snapshot();
    assert_eq!(
        snapshot.teams[NAMESPACE].policy.as_deref(),
        Some(r#"path "*" { capabilities = ["read"] }"#)
    );
    let writes = vault
        .writes()
        .iter()
        .filter(|call| **call == Call::WriteServicePolicy)
        .count();
    assert_eq!(writes, 1, "someone else's value is never overwritten");
}

#[tokio::test]
async fn a_signer_failure_is_unavailable() {
    let mut vault = FakeVault::new();
    vault.login_error = Some(AdminError::Signer);
    let provisioner = provisioner_over(&vault);

    assert_eq!(
        provisioner.provision(TEAM, BUDGET).await,
        Err(ProvisionError::Unavailable(UnavailableCause::Signer))
    );
}

#[tokio::test]
async fn the_service_trusts_what_lifecycle_trusts() {
    let vault = FakeVault::new();
    let rotated = ServiceTrust {
        public_keys: vec!["old".into(), "new".into()],
        ..trust()
    };
    vault.change(|vault| vault.trust = Some(rotated.clone()));
    let provisioner = provisioner_over(&vault);

    provisioner
        .provision(TEAM, BUDGET)
        .await
        .expect("provision");

    let snapshot = vault.snapshot();
    let team = &snapshot.teams[NAMESPACE];
    assert_eq!(team.jwt.as_ref().expect("config").trust, rotated);
}

#[tokio::test]
async fn concurrent_first_uses_create_one_namespace() {
    let vault = FakeVault::new();
    let provisioner = provisioner_over(&vault);

    let results =
        futures::future::join_all((0..8).map(|_| provisioner.provision(TEAM, BUDGET))).await;

    assert!(results.iter().all(Result::is_ok));
    let snapshot = vault.snapshot();
    assert_eq!(snapshot.teams.len(), 1);
    assert_eq!(provisioner.inspect(TEAM).await, Ok(Readiness::Ready));
}
