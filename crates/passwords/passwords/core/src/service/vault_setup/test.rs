use super::super::test::fakes::*;
use super::*;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use std::sync::atomic::Ordering;

struct Fixture {
    repository: Arc<FakeRepository>,
    provider: Arc<FakeProvider>,
    setup: Arc<FakeVaultSetup>,
    service: PasswordService,
    owner: Actor,
    team: TeamId,
}

/// A member of a team whose namespace does not exist yet, with a provisioner.
fn fixture() -> Fixture {
    let repository = Arc::new(FakeRepository::new());
    let provider = Arc::new(FakeProvider::new());
    provider.unprovisioned.store(true, Ordering::SeqCst);
    let setup = Arc::new(FakeVaultSetup::new(provider.clone()));
    let owner = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|owner@example.test")
            .expect("valid fixture")
            .into_owned(),
    };
    let team = TeamId(Uuid::from_u128(1));
    repository
        .memberships
        .lock()
        .unwrap()
        .insert(owner.user_id.to_string(), vec![team]);
    let service = PasswordService {
        repository: repository.clone(),
        provider: provider.clone(),
        availability: Arc::new(FakeAvailability),
        setup: setup.clone(),
        changes: Arc::new(crate::ports::NoVaultChanges),
    };
    Fixture {
        repository,
        provider,
        setup,
        service,
        owner,
        team,
    }
}

fn login(operation_id: Uuid) -> WriteItem {
    WriteItem {
        private: false,
        operation_id,
        name: "Work login".into(),
        kind: ItemKind::Login,
        url: None,
        folder_id: None,
        favorite: false,
        expected_version: None,
        values: SecretValues {
            username: SecretString("login".into()),
            password: SecretString("sensitive-test-marker".into()),
            notes: SecretString(String::new()),
            fields: vec![],
        },
    }
}

fn setup_row(fixture: &Fixture) -> Option<(VaultSetupState, u32)> {
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .get(&fixture.team.0)
        .copied()
}

#[tokio::test]
async fn the_first_write_sets_up_the_vault_and_the_same_save_succeeds() {
    let fixture = fixture();
    let operation = Uuid::now_v7();
    let created = fixture
        .service
        .create(&fixture.owner, fixture.team, login(operation))
        .await
        .expect("the save succeeds once the vault is set up");
    assert_eq!(created.metadata.id, ItemId(operation));
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *fixture.setup.deadlines.lock().unwrap(),
        vec![std::time::Duration::from_secs(8)]
    );
    assert_eq!(setup_row(&fixture), Some((VaultSetupState::Ready, 0)));
    assert!(
        fixture
            .provider
            .stored
            .lock()
            .unwrap()
            .contains_key(&operation)
    );
}

#[tokio::test]
async fn a_timed_out_first_attempt_releases_the_lease_and_keeps_only_the_request() {
    let fixture = fixture();
    *fixture.setup.outcome.lock().unwrap() = Err(SetupError::Unavailable);
    let operation = Uuid::now_v7();
    let result = fixture
        .service
        .create(&fixture.owner, fixture.team, login(operation))
        .await;
    assert_eq!(result.err(), Some(Error::SettingUp));
    assert_eq!(fixture.repository.live_leases.load(Ordering::SeqCst), 0);
    assert_eq!(setup_row(&fixture), Some((VaultSetupState::SettingUp, 1)));
    // Nothing of the save was staged or written: a retry sends it again.
    assert!(fixture.repository.staged.lock().unwrap().is_empty());
    assert!(fixture.provider.stored.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_later_write_while_setting_up_returns_at_once_without_asking_the_provisioner() {
    let fixture = fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 1));
    let result = fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await;
    assert_eq!(result.err(), Some(Error::SettingUp));
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_resume_worker_finishes_a_setup_and_the_retried_save_succeeds() {
    let fixture = fixture();
    *fixture.setup.outcome.lock().unwrap() = Err(SetupError::Unavailable);
    let operation = Uuid::now_v7();
    let first = fixture
        .service
        .create(&fixture.owner, fixture.team, login(operation))
        .await;
    assert_eq!(first.err(), Some(Error::SettingUp));

    *fixture.setup.outcome.lock().unwrap() = Ok(Provisioned { created: true });
    fixture
        .repository
        .setup_due
        .lock()
        .unwrap()
        .push(fixture.team);
    fixture
        .service
        .resume_vault_setup()
        .await
        .expect("resume pass");
    assert_eq!(
        setup_row(&fixture).map(|row| row.0),
        Some(VaultSetupState::Ready)
    );
    assert_eq!(fixture.repository.live_leases.load(Ordering::SeqCst), 0);

    // The same operation, retried: no further provisioning.
    fixture
        .service
        .create(&fixture.owner, fixture.team, login(operation))
        .await
        .expect("retried save");
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 2);
    assert!(
        fixture
            .provider
            .stored
            .lock()
            .unwrap()
            .contains_key(&operation)
    );
}

#[tokio::test]
async fn an_incompatible_vault_fails_and_is_never_retried() {
    let fixture = fixture();
    *fixture.setup.outcome.lock().unwrap() = Err(SetupError::Incompatible);
    let first = fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await;
    assert_eq!(first.err(), Some(Error::SetupFailed));
    assert_eq!(
        setup_row(&fixture).map(|row| row.0),
        Some(VaultSetupState::Failed)
    );

    fixture
        .repository
        .setup_due
        .lock()
        .unwrap()
        .push(fixture.team);
    fixture
        .service
        .resume_vault_setup()
        .await
        .expect("resume pass");
    let second = fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await;
    assert_eq!(second.err(), Some(Error::SetupFailed));
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_vault_missing_after_it_was_ready_is_drift_not_a_new_vault() {
    let fixture = fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::Ready, 0));
    let result = fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await;
    assert_eq!(result.err(), Some(Error::NeedsRecovery));
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        setup_row(&fixture).map(|row| row.0),
        Some(VaultSetupState::NeedsRecovery)
    );
}

#[tokio::test]
async fn a_vault_missing_with_items_from_before_setup_existed_is_drift() {
    // A team provisioned by hand before setup rows existed: it has items and no row.
    let fixture = fixture();
    fixture
        .provider
        .unprovisioned
        .store(false, Ordering::SeqCst);
    let existing = fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await
        .expect("create while the namespace exists");
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
    fixture.provider.unprovisioned.store(true, Ordering::SeqCst);

    let created = fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await;
    assert_eq!(created.err(), Some(Error::NeedsRecovery));
    let mut update = login(Uuid::now_v7());
    update.expected_version = Some(existing.metadata.version);
    let updated = fixture
        .service
        .update(&fixture.owner, fixture.team, existing.metadata.id, update)
        .await;
    assert_eq!(updated.err(), Some(Error::NeedsRecovery));
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_closed_team_is_never_set_up_again() {
    let fixture = fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 1));
    fixture
        .repository
        .closed_teams
        .lock()
        .unwrap()
        .insert(fixture.team.0);
    fixture
        .repository
        .setup_due
        .lock()
        .unwrap()
        .push(fixture.team);
    fixture
        .service
        .resume_vault_setup()
        .await
        .expect("resume pass");
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_closed_team_never_requests_a_new_vault_setup() {
    let fixture = fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 1));
    fixture
        .setup
        .namespace_unreachable
        .store(true, Ordering::SeqCst);
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("purge");

    // An agent's write admits it without the fence and reaches the vault
    // before staging; it must not provision a namespace that the retried purge,
    // finding the purge finished, would never erase.
    assert!(fixture.service.ensure_vault(fixture.team).await.is_err());
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
    assert_eq!(setup_row(&fixture), None);
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("the retried purge finds it finished");
    assert!(fixture.provider.purged.lock().unwrap().is_empty());
}

#[tokio::test]
async fn purge_skips_erasing_a_namespace_an_unfinished_setup_never_created() {
    let fixture = fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 3));
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("purge");
    assert!(fixture.provider.purged.lock().unwrap().is_empty());
    assert!(
        fixture
            .repository
            .closed_teams
            .lock()
            .unwrap()
            .contains(&fixture.team.0)
    );
    assert_eq!(setup_row(&fixture), None);

    // Once anything exists, purge erases it as before.
    let fixture = self::fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 1));
    fixture.setup.namespace_exists.store(true, Ordering::SeqCst);
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("purge");
    assert_eq!(*fixture.provider.purged.lock().unwrap(), vec![fixture.team]);
}

#[tokio::test]
async fn purge_deletes_an_empty_unfinished_setup_while_the_provider_is_unreachable() {
    let fixture = fixture();
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 9));
    fixture
        .setup
        .namespace_unreachable
        .store(true, Ordering::SeqCst);
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("an empty vault that was never set up needs no provider");
    assert!(fixture.provider.purged.lock().unwrap().is_empty());
    assert!(
        fixture
            .repository
            .closed_teams
            .lock()
            .unwrap()
            .contains(&fixture.team.0)
    );
    assert_eq!(setup_row(&fixture), None);

    // A later step of the team's deletion can fail and retry the purge: the
    // finished purge needs nothing from the provider.
    fixture.provider.fail_purge.store(true, Ordering::SeqCst);
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("a finished purge needs no provider");
    assert!(fixture.provider.purged.lock().unwrap().is_empty());

    // A setup whose `ready` write was lost lets writes through: once the team
    // holds an item, purge still needs the provider and keeps the metadata.
    let fixture = self::fixture();
    fixture
        .service
        .create(&fixture.owner, fixture.team, login(Uuid::now_v7()))
        .await
        .expect("the first write sets the vault up");
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 9));
    fixture
        .setup
        .namespace_unreachable
        .store(true, Ordering::SeqCst);
    assert_eq!(
        fixture.service.purge_team(fixture.team).await.err(),
        Some(Error::Unavailable)
    );
    assert_eq!(setup_row(&fixture), Some((VaultSetupState::SettingUp, 9)));
}

#[tokio::test]
async fn without_a_provisioner_a_missing_vault_stays_not_provisioned() {
    let repository = Arc::new(FakeRepository::new());
    let provider = Arc::new(FakeProvider::new());
    provider.unprovisioned.store(true, Ordering::SeqCst);
    let owner = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|owner@example.test")
            .expect("valid fixture")
            .into_owned(),
    };
    let team = TeamId(Uuid::from_u128(1));
    repository
        .memberships
        .lock()
        .unwrap()
        .insert(owner.user_id.to_string(), vec![team]);
    let service = PasswordService {
        repository: repository.clone(),
        provider,
        availability: Arc::new(FakeAvailability),
        setup: Arc::new(crate::test_support::fakes::NoSetup),
        changes: Arc::new(crate::ports::NoVaultChanges),
    };
    let result = service.create(&owner, team, login(Uuid::now_v7())).await;
    assert_eq!(result.err(), Some(Error::NotProvisioned));
    assert!(repository.vault_setups.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_provider_outage_only_reads_as_setting_up_while_a_setup_is_open() {
    let fixture = fixture();
    assert_eq!(
        fixture
            .service
            .while_setting_up(fixture.team, Error::Unavailable)
            .await,
        Error::Unavailable
    );
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(fixture.team.0, (VaultSetupState::SettingUp, 1));
    assert_eq!(
        fixture
            .service
            .while_setting_up(fixture.team, Error::Unavailable)
            .await,
        Error::SettingUp
    );
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn readiness_reports_every_state_without_starting_a_setup() {
    let fixture = fixture();
    let readiness = |state, reason| VaultReadiness { state, reason };
    assert_eq!(
        fixture
            .service
            .vault_readiness(&fixture.owner, fixture.team)
            .await,
        Ok(readiness(VaultReadinessState::NotStarted, None))
    );
    for (state, expected) in [
        (
            VaultSetupState::SettingUp,
            readiness(VaultReadinessState::SettingUp, None),
        ),
        (
            VaultSetupState::Ready,
            readiness(VaultReadinessState::Ready, None),
        ),
        (
            VaultSetupState::Failed,
            readiness(
                VaultReadinessState::Failed,
                Some(VaultFailureReason::Incompatible),
            ),
        ),
        (
            VaultSetupState::NeedsRecovery,
            readiness(
                VaultReadinessState::Failed,
                Some(VaultFailureReason::NeedsRecovery),
            ),
        ),
    ] {
        fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .insert(fixture.team.0, (state, 0));
        assert_eq!(
            fixture
                .service
                .vault_readiness(&fixture.owner, fixture.team)
                .await,
            Ok(expected)
        );
    }
    let stranger = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|stranger@example.test")
            .expect("valid fixture")
            .into_owned(),
    };
    assert_eq!(
        fixture
            .service
            .vault_readiness(&stranger, fixture.team)
            .await,
        Err(Error::NotFound)
    );
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn every_team_without_a_vault_is_set_up_before_its_first_save() {
    let fixture = fixture();
    let closed = TeamId(Uuid::from_u128(2));
    let earlier = TeamId(Uuid::from_u128(3));
    *fixture.repository.live_teams.lock().unwrap() = vec![fixture.team, closed, earlier];
    fixture
        .repository
        .closed_teams
        .lock()
        .unwrap()
        .insert(closed.0);
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(earlier.0, (VaultSetupState::Ready, 0));

    fixture
        .service
        .request_missing_vault_setups()
        .await
        .expect("backfill pass");
    // Only the team that never asked: not a closed one, not one already set up.
    assert_eq!(setup_row(&fixture), Some((VaultSetupState::SettingUp, 0)));
    assert!(
        !fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .contains_key(&closed.0)
    );

    *fixture.setup.outcome.lock().unwrap() = Ok(Provisioned { created: true });
    fixture
        .repository
        .setup_due
        .lock()
        .unwrap()
        .push(fixture.team);
    fixture
        .service
        .resume_vault_setup()
        .await
        .expect("resume pass");
    assert_eq!(
        setup_row(&fixture).map(|row| row.0),
        Some(VaultSetupState::Ready)
    );

    // A second pass requests nothing more.
    fixture
        .service
        .request_missing_vault_setups()
        .await
        .expect("backfill pass");
    assert_eq!(fixture.repository.vault_setups.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_team_with_vault_values_is_never_requested_by_the_backfill() {
    let fixture = fixture();
    *fixture.repository.live_teams.lock().unwrap() = vec![fixture.team];
    // An item proves this team's vault exists already, set up by hand.
    let operation = Uuid::now_v7();
    *fixture.setup.outcome.lock().unwrap() = Ok(Provisioned { created: true });
    fixture
        .service
        .create(&fixture.owner, fixture.team, login(operation))
        .await
        .expect("save");
    fixture.repository.vault_setups.lock().unwrap().clear();

    fixture
        .service
        .request_missing_vault_setups()
        .await
        .expect("backfill pass");
    assert_eq!(setup_row(&fixture), None);
}

#[tokio::test]
async fn resume_pass_caps_attempts_and_reports_remaining_backlog() {
    let fixture = fixture();
    *fixture.setup.outcome.lock().unwrap() = Ok(Provisioned { created: true });
    let teams: Vec<TeamId> = (1u128..=8).map(|n| TeamId(Uuid::from_u128(n))).collect();
    for team in &teams {
        fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .insert(team.0, (VaultSetupState::SettingUp, 0));
        fixture.repository.setup_due.lock().unwrap().push(*team);
    }

    let first = fixture
        .service
        .resume_vault_setup()
        .await
        .expect("first pass");
    assert_eq!(
        first,
        VaultSetupPass {
            attempted: MAX_RESUMES_PER_PASS,
            provider_ok: true,
            unavailable: false,
            backlog_remaining: true,
        }
    );
    assert!(!first.ready_for_backfill());
    assert_eq!(
        fixture.setup.calls.load(Ordering::SeqCst),
        MAX_RESUMES_PER_PASS
    );

    let second = fixture
        .service
        .resume_vault_setup()
        .await
        .expect("second pass");
    assert_eq!(
        second,
        VaultSetupPass {
            attempted: teams.len() - MAX_RESUMES_PER_PASS,
            provider_ok: true,
            unavailable: false,
            backlog_remaining: false,
        }
    );
    assert!(second.ready_for_backfill());
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), teams.len());
}

#[tokio::test]
async fn resume_pass_stops_on_unavailable_but_continues_past_incompatible() {
    let fixture = fixture();
    *fixture.setup.outcome.lock().unwrap() = Err(SetupError::Unavailable);
    for n in 1u128..=4 {
        let team = TeamId(Uuid::from_u128(n));
        fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .insert(team.0, (VaultSetupState::SettingUp, 0));
        fixture.repository.setup_due.lock().unwrap().push(team);
    }

    let pass = fixture
        .service
        .resume_vault_setup()
        .await
        .expect("unavailable pass");
    assert_eq!(
        pass,
        VaultSetupPass {
            attempted: 1,
            provider_ok: false,
            unavailable: true,
            backlog_remaining: false,
        }
    );
    assert!(!pass.ready_for_backfill());
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 1);

    // An incompatible team is team-specific: the pass keeps processing the rest.
    let fixture = self::fixture();
    *fixture.setup.outcome.lock().unwrap() = Err(SetupError::Incompatible);
    for n in 1u128..=3 {
        let team = TeamId(Uuid::from_u128(n));
        fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .insert(team.0, (VaultSetupState::SettingUp, 0));
        fixture.repository.setup_due.lock().unwrap().push(team);
    }

    let pass = fixture
        .service
        .resume_vault_setup()
        .await
        .expect("incompatible pass");
    assert_eq!(
        pass,
        VaultSetupPass {
            attempted: 3,
            provider_ok: true,
            unavailable: false,
            backlog_remaining: false,
        }
    );
    assert!(pass.ready_for_backfill());
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn resume_pass_marks_busy_as_backlog_and_never_sets_provider_ok_on_repository_error() {
    // Busy teams held by another replica keep backlog_remaining=true and do not
    // count as attempted or provider_ok.
    let fixture = fixture();
    let team = TeamId(Uuid::from_u128(10));
    fixture
        .repository
        .vault_setups
        .lock()
        .unwrap()
        .insert(team.0, (VaultSetupState::SettingUp, 0));
    fixture.repository.setup_due.lock().unwrap().push(team);
    *fixture.repository.lock_error.lock().unwrap() = Some(Error::Busy);

    let pass = fixture
        .service
        .resume_vault_setup()
        .await
        .expect("busy pass");
    assert_eq!(
        pass,
        VaultSetupPass {
            attempted: 0,
            provider_ok: false,
            unavailable: false,
            backlog_remaining: true,
        }
    );
    assert!(!pass.ready_for_backfill());

    // A repository/lock error never reports provider_ok=true.
    *fixture.repository.lock_error.lock().unwrap() = Some(Error::Unavailable);
    let pass = fixture
        .service
        .resume_vault_setup()
        .await
        .expect("repo error pass");
    assert_eq!(
        pass,
        VaultSetupPass {
            attempted: 1,
            provider_ok: false,
            unavailable: false,
            backlog_remaining: false,
        }
    );
    assert_eq!(fixture.setup.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn purge_skips_provider_when_folder_only_or_missing_recovery_or_failed_has_no_namespace() {
    // Folder-only team with no setup row and no vault values: skips purge_namespace when absent.
    let fixture = fixture();
    fixture.repository.folders.lock().unwrap().insert(
        (fixture.team, Uuid::now_v7()),
        Folder {
            id: Uuid::now_v7(),
            team_id: fixture.team,
            name: "Ops".into(),
            parent_id: None,
        },
    );
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("purge");
    assert!(fixture.provider.purged.lock().unwrap().is_empty());
    assert!(fixture.repository.folders.lock().unwrap().is_empty());

    // Same team if a hand-provisioned namespace DOES exist: still purges it.
    let fixture = self::fixture();
    fixture.setup.namespace_exists.store(true, Ordering::SeqCst);
    fixture
        .service
        .purge_team(fixture.team)
        .await
        .expect("purge");
    assert_eq!(*fixture.provider.purged.lock().unwrap(), vec![fixture.team]);

    // NeedsRecovery and Failed skip purge_namespace only when confirmed absent.
    for state in [VaultSetupState::NeedsRecovery, VaultSetupState::Failed] {
        let fixture = self::fixture();
        fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .insert(fixture.team.0, (state, 1));
        fixture
            .service
            .purge_team(fixture.team)
            .await
            .expect("purge");
        assert!(fixture.provider.purged.lock().unwrap().is_empty());

        let fixture = self::fixture();
        fixture
            .repository
            .vault_setups
            .lock()
            .unwrap()
            .insert(fixture.team.0, (state, 1));
        fixture.setup.namespace_exists.store(true, Ordering::SeqCst);
        fixture
            .service
            .purge_team(fixture.team)
            .await
            .expect("purge");
        assert_eq!(*fixture.provider.purged.lock().unwrap(), vec![fixture.team]);
    }
}
