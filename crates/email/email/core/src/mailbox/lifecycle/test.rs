use super::*;
use std::sync::Mutex;

fn actor() -> InboxActor {
    InboxActor {
        macro_id: MacroUserIdStr::parse_from_str("macro|leaving@example.com").unwrap(),
        credential_owner: "leaving-owner".into(),
    }
}
fn snapshot() -> InboxLifecycleSnapshot {
    InboxLifecycleSnapshot {
        link_id: Uuid::now_v7(),
        owner: "macro|shared@example.com".into(),
        provider: UserProvider::Outlook,
        promoted: true,
        delegates: vec![
            "macro|leaving@example.com".into(),
            "macro|remaining@example.com".into(),
        ],
        sync_generation: 1,
        grant_id: Some(Uuid::now_v7()),
        grant_generation: 1,
        credential_owner: "leaving-owner".into(),
        disconnecting: false,
        custodians: vec![MailboxCustodian {
            actor_id: "macro|remaining@example.com".into(),
            credential_owner: "remaining-owner".into(),
            grant_id: Uuid::now_v7(),
            grant_generation: 1,
            scopes: vec![],
        }],
    }
}
#[test]
fn custodian_leaving_keeps_shared_mailbox_and_selects_a_consented_replacement() {
    let snapshot = snapshot();
    assert_eq!(
        removal(&snapshot, &actor()),
        InboxRemoval::Detach {
            replace_custodian: true,
            replacement: Some(snapshot.custodians[0].clone())
        }
    );
}
#[test]
fn no_remaining_credential_requires_reconnect_without_destroying_shared_history() {
    let mut snapshot = snapshot();
    snapshot.custodians.clear();
    assert_eq!(
        removal(&snapshot, &actor()),
        InboxRemoval::Detach {
            replace_custodian: true,
            replacement: None
        }
    );
}
#[test]
fn a_removed_delegate_is_not_an_eligible_credential_custodian() {
    let mut snapshot = snapshot();
    snapshot.custodians[0].actor_id = "macro|former@example.com".into();
    assert_eq!(
        removal(&snapshot, &actor()),
        InboxRemoval::Detach {
            replace_custodian: true,
            replacement: None
        }
    );
}
#[test]
fn non_custodian_leaving_does_not_change_credentials() {
    let mut snapshot = snapshot();
    snapshot.credential_owner = "someone-else".into();
    assert_eq!(
        removal(&snapshot, &actor()),
        InboxRemoval::Detach {
            replace_custodian: false,
            replacement: None
        }
    );
}
#[test]
fn last_delegate_removes_a_promoted_mailbox_but_cannot_remove_a_human_owners_mailbox() {
    let mut snapshot = snapshot();
    snapshot.delegates = vec![actor().macro_id.to_string()];
    assert_eq!(removal(&snapshot, &actor()), InboxRemoval::Disconnect);
    snapshot.promoted = false;
    assert!(matches!(
        removal(&snapshot, &actor()),
        InboxRemoval::Detach { .. }
    ));
}
#[test]
fn owner_removes_the_owned_mailbox() {
    let mut snapshot = snapshot();
    snapshot.owner = actor().macro_id.to_string();
    assert_eq!(removal(&snapshot, &actor()), InboxRemoval::Disconnect);
}

struct FakeLifecycleRepository {
    bindings: Vec<DeletedUserBinding>,
    state: Mutex<LifecycleState>,
}

struct LifecycleState {
    snapshots: Vec<InboxLifecycleSnapshot>,
    snapshot_calls: Vec<Uuid>,
    removals: Vec<(InboxLifecycleSnapshot, String, InboxRemoval)>,
}

impl InboxLifecycleRepository for FakeLifecycleRepository {
    async fn snapshot(&self, link: Uuid) -> Result<InboxLifecycleSnapshot, InboxLifecycleError> {
        let mut state = self.state.lock().unwrap();
        state.snapshot_calls.push(link);
        state
            .snapshots
            .iter()
            .find(|snapshot| snapshot.link_id == link)
            .cloned()
            .ok_or(InboxLifecycleError::NotFound)
    }

    async fn remove(
        &self,
        actor: &InboxActor,
        expected: &InboxLifecycleSnapshot,
        decision: &InboxRemoval,
        reason: DeletionReason,
    ) -> Result<(), InboxLifecycleError> {
        assert!(matches!(reason, DeletionReason::UserDeleted));
        let mut state = self.state.lock().unwrap();
        let current = state
            .snapshots
            .iter_mut()
            .find(|snapshot| snapshot.link_id == expected.link_id)
            .unwrap();
        assert_eq!(current, expected);
        if !current.disconnecting {
            current
                .delegates
                .retain(|delegate| delegate != actor.macro_id.as_ref());
            match decision {
                InboxRemoval::Disconnect => {
                    current.disconnecting = true;
                    current.custodians.clear();
                }
                InboxRemoval::Detach {
                    replace_custodian,
                    replacement,
                } => {
                    current
                        .custodians
                        .retain(|custodian| custodian.actor_id != actor.macro_id.as_ref());
                    if *replace_custodian {
                        current.sync_generation += 1;
                        current.grant_id = replacement.as_ref().map(|custodian| custodian.grant_id);
                        if let Some(replacement) = replacement {
                            current.credential_owner = replacement.credential_owner.clone();
                            current.grant_generation = replacement.grant_generation;
                        } else {
                            current.grant_generation += 1;
                        }
                    }
                }
            }
        }
        state.removals.push((
            expected.clone(),
            actor.macro_id.to_string(),
            decision.clone(),
        ));
        Ok(())
    }

    async fn bindings_for_deleted_user(
        &self,
        owner: &str,
    ) -> Result<Vec<DeletedUserBinding>, InboxLifecycleError> {
        assert!(
            self.bindings
                .iter()
                .all(|binding| binding.actor.credential_owner == owner)
        );
        Ok(self.bindings.clone())
    }

    async fn resync(
        &self,
        _: &InboxActor,
        _: &InboxLifecycleSnapshot,
    ) -> Result<InboxResync, InboxLifecycleError> {
        panic!("deleted_user must not resync")
    }

    async fn ready_for_delete(&self, _: Uuid) -> Result<bool, InboxLifecycleError> {
        panic!("deleted_user must not check physical deletion")
    }

    async fn claim_effect(&self, _: Uuid) -> Result<Option<InboxLifecycleLease>, MailboxError> {
        panic!("deleted_user must not publish effects")
    }

    async fn finish_effect(
        &self,
        _: &InboxLifecycleLease,
        _: EffectOutcome,
    ) -> Result<(), MailboxError> {
        panic!("deleted_user must not finish effects")
    }

    async fn resume_stalled_removals(
        &self,
        _: Duration,
        _: u32,
        _: Option<RemovalCursor>,
    ) -> Result<RemovalSweep, MailboxError> {
        panic!("deleted_user must not resume removals")
    }
}

struct UnusedEffects;

impl InboxLifecycleEffects for UnusedEffects {
    async fn apply(&self, _: Uuid, _: &InboxLifecycleEffect) -> Result<(), MailboxError> {
        panic!("deleted_user must not apply effects")
    }
}

async fn assert_double_match_removal(with_replacement: bool) {
    for owner_first in [true, false] {
        let mut before = snapshot();
        before.promoted = false;
        before.owner = "macro|a-owner@example.com".into();
        let replacement = with_replacement.then(|| before.custodians[0].clone());
        before.custodians = vec![MailboxCustodian {
            actor_id: actor().macro_id.to_string(),
            credential_owner: "leaving-owner".into(),
            grant_id: before.grant_id.unwrap(),
            grant_generation: 1,
            scopes: vec![],
        }];
        before.custodians.extend(replacement.clone());
        let custodian = DeletedUserBinding {
            actor: actor(),
            link_id: before.link_id,
            kind: DeletedUserBindingKind::Custodian,
        };
        let owner = DeletedUserBinding {
            actor: InboxActor {
                macro_id: MacroUserIdStr::try_from(before.owner.clone()).unwrap(),
                credential_owner: "leaving-owner".into(),
            },
            link_id: before.link_id,
            kind: DeletedUserBindingKind::Owner,
        };
        let repo = FakeLifecycleRepository {
            bindings: if owner_first {
                vec![owner, custodian]
            } else {
                vec![custodian, owner]
            },
            state: Mutex::new(LifecycleState {
                snapshots: vec![before.clone()],
                snapshot_calls: vec![],
                removals: vec![],
            }),
        };
        let service = InboxLifecycleService::new(repo, UnusedEffects);

        service.deleted_user("leaving-owner").await.unwrap();

        let state = service.repo.state.lock().unwrap();
        let [
            (first, first_actor, first_decision),
            (second, second_actor, second_decision),
        ] = state.removals.as_slice()
        else {
            panic!("both bindings must be processed")
        };
        assert_eq!(first, &before);
        assert_eq!(first_actor, actor().macro_id.as_ref());
        assert_eq!(
            first_decision,
            &InboxRemoval::Detach {
                replace_custodian: true,
                replacement: replacement.clone(),
            }
        );
        assert_eq!(second_actor, &before.owner);
        assert_eq!(second_decision, &InboxRemoval::Disconnect);
        assert!(!second.disconnecting);
        assert_eq!(second.sync_generation, 2);
        assert_eq!(
            second.grant_id,
            replacement.as_ref().map(|custodian| custodian.grant_id)
        );
        assert_eq!(
            second.credential_owner,
            if with_replacement {
                "remaining-owner"
            } else {
                "leaving-owner"
            }
        );
        assert_eq!(
            second.grant_generation,
            if with_replacement { 1 } else { 2 }
        );
        assert_eq!(
            second.custodians,
            replacement.into_iter().collect::<Vec<_>>()
        );
        assert!(!second.delegates.contains(&actor().macro_id.to_string()));
    }
}

#[tokio::test]
async fn deleted_user_rebinds_custodian_before_owner_in_either_repository_order() {
    assert_double_match_removal(true).await;
}

#[tokio::test]
async fn deleted_user_marks_reauthentication_before_owner_in_either_repository_order() {
    assert_double_match_removal(false).await;
}

#[tokio::test]
async fn deleted_user_single_binding_keeps_existing_removal_decision() {
    for kind in [
        DeletedUserBindingKind::Custodian,
        DeletedUserBindingKind::Owner,
    ] {
        let mut before = snapshot();
        before.promoted = false;
        let leaving = if kind == DeletedUserBindingKind::Custodian {
            actor()
        } else {
            InboxActor {
                macro_id: MacroUserIdStr::try_from(before.owner.clone()).unwrap(),
                credential_owner: "leaving-owner".into(),
            }
        };
        let expected = if kind == DeletedUserBindingKind::Custodian {
            InboxRemoval::Detach {
                replace_custodian: true,
                replacement: Some(before.custodians[0].clone()),
            }
        } else {
            InboxRemoval::Disconnect
        };
        let expected_actor = leaving.macro_id.to_string();
        let repo = FakeLifecycleRepository {
            bindings: vec![DeletedUserBinding {
                actor: leaving,
                link_id: before.link_id,
                kind,
            }],
            state: Mutex::new(LifecycleState {
                snapshots: vec![before.clone()],
                snapshot_calls: vec![],
                removals: vec![],
            }),
        };
        let service = InboxLifecycleService::new(repo, UnusedEffects);

        service.deleted_user("leaving-owner").await.unwrap();

        assert_eq!(
            service.repo.state.lock().unwrap().removals,
            vec![(before, expected_actor, expected)]
        );
    }
}

#[tokio::test]
async fn deleted_user_same_actor_in_both_roles_matches_single_binding_calls() {
    let mut before = snapshot();
    before.promoted = false;
    before.owner = actor().macro_id.to_string();
    before.custodians.push(MailboxCustodian {
        actor_id: before.owner.clone(),
        credential_owner: "leaving-owner".into(),
        grant_id: before.grant_id.unwrap(),
        grant_generation: 1,
        scopes: vec![],
    });
    for kinds in [
        vec![DeletedUserBindingKind::Custodian],
        vec![DeletedUserBindingKind::Owner],
        vec![
            DeletedUserBindingKind::Custodian,
            DeletedUserBindingKind::Owner,
        ],
        vec![
            DeletedUserBindingKind::Owner,
            DeletedUserBindingKind::Custodian,
        ],
    ] {
        let repo = FakeLifecycleRepository {
            bindings: kinds
                .into_iter()
                .map(|kind| DeletedUserBinding {
                    actor: actor(),
                    link_id: before.link_id,
                    kind,
                })
                .collect(),
            state: Mutex::new(LifecycleState {
                snapshots: vec![before.clone()],
                snapshot_calls: vec![],
                removals: vec![],
            }),
        };
        let service = InboxLifecycleService::new(repo, UnusedEffects);

        service.deleted_user("leaving-owner").await.unwrap();

        let state = service.repo.state.lock().unwrap();
        assert_eq!(state.snapshot_calls, vec![before.link_id]);
        assert_eq!(
            state.removals,
            vec![(
                before.clone(),
                before.owner.clone(),
                InboxRemoval::Disconnect
            )]
        );
    }
}

#[tokio::test]
async fn deleted_user_orders_links_then_binding_kind_then_actors() {
    let mut first = snapshot();
    first.link_id = Uuid::from_u128(1);
    let mut second = first.clone();
    second.link_id = Uuid::from_u128(2);
    let bindings = vec![
        (
            second.link_id,
            "macro|leaving@example.com",
            DeletedUserBindingKind::Custodian,
        ),
        (
            first.link_id,
            "macro|shared@example.com",
            DeletedUserBindingKind::Owner,
        ),
        (
            first.link_id,
            "macro|z-custodian@example.com",
            DeletedUserBindingKind::Custodian,
        ),
        (
            first.link_id,
            "macro|leaving@example.com",
            DeletedUserBindingKind::Custodian,
        ),
        (
            first.link_id,
            "macro|leaving@example.com",
            DeletedUserBindingKind::Owner,
        ),
    ]
    .into_iter()
    .map(|(link_id, actor_id, kind)| DeletedUserBinding {
        actor: InboxActor {
            macro_id: MacroUserIdStr::parse_from_str(actor_id).unwrap(),
            credential_owner: "leaving-owner".into(),
        },
        link_id,
        kind,
    })
    .collect();
    let repo = FakeLifecycleRepository {
        bindings,
        state: Mutex::new(LifecycleState {
            snapshots: vec![first, second],
            snapshot_calls: vec![],
            removals: vec![],
        }),
    };
    let service = InboxLifecycleService::new(repo, UnusedEffects);

    service.deleted_user("leaving-owner").await.unwrap();

    let state = service.repo.state.lock().unwrap();
    let order: Vec<_> = state
        .removals
        .iter()
        .map(|(snapshot, actor, _)| (snapshot.link_id, actor.as_str()))
        .collect();
    assert_eq!(
        order,
        vec![
            (Uuid::from_u128(1), "macro|leaving@example.com"),
            (Uuid::from_u128(1), "macro|z-custodian@example.com"),
            (Uuid::from_u128(1), "macro|shared@example.com"),
            (Uuid::from_u128(2), "macro|leaving@example.com"),
        ]
    );
}

/// One claimable effect, and what each run made of it.
#[derive(Default)]
struct PublishRepository {
    lease: Mutex<Option<InboxLifecycleLease>>,
    claimed_at: Mutex<Option<tokio::time::Instant>>,
    lease_ttl: Option<Duration>,
    outcomes: Mutex<Vec<EffectOutcome>>,
    fail_settlement: bool,
    sweeps: Mutex<Vec<(Duration, u32)>>,
}

impl InboxLifecycleRepository for PublishRepository {
    async fn snapshot(&self, _: Uuid) -> Result<InboxLifecycleSnapshot, InboxLifecycleError> {
        unreachable!()
    }
    async fn remove(
        &self,
        _: &InboxActor,
        _: &InboxLifecycleSnapshot,
        _: &InboxRemoval,
        _: DeletionReason,
    ) -> Result<(), InboxLifecycleError> {
        unreachable!()
    }
    async fn bindings_for_deleted_user(
        &self,
        _: &str,
    ) -> Result<Vec<DeletedUserBinding>, InboxLifecycleError> {
        unreachable!()
    }
    async fn resync(
        &self,
        _: &InboxActor,
        _: &InboxLifecycleSnapshot,
    ) -> Result<InboxResync, InboxLifecycleError> {
        unreachable!()
    }
    async fn ready_for_delete(&self, _: Uuid) -> Result<bool, InboxLifecycleError> {
        unreachable!()
    }
    async fn claim_effect(&self, _: Uuid) -> Result<Option<InboxLifecycleLease>, MailboxError> {
        let lease = self.lease.lock().unwrap().take();
        if lease.is_some() {
            *self.claimed_at.lock().unwrap() = Some(tokio::time::Instant::now());
        }
        Ok(lease)
    }
    async fn finish_effect(
        &self,
        _: &InboxLifecycleLease,
        outcome: EffectOutcome,
    ) -> Result<(), MailboxError> {
        if self.fail_settlement {
            return Err(MailboxError::Persistence);
        }
        if outcome == EffectOutcome::Done
            && let (Some(ttl), Some(claimed_at)) =
                (self.lease_ttl, *self.claimed_at.lock().unwrap())
            && claimed_at.elapsed() >= ttl
        {
            return Err(MailboxError::Stale);
        }
        self.outcomes.lock().unwrap().push(outcome);
        Ok(())
    }
    async fn resume_stalled_removals(
        &self,
        stalled_for: Duration,
        limit: u32,
        after: Option<RemovalCursor>,
    ) -> Result<RemovalSweep, MailboxError> {
        self.sweeps.lock().unwrap().push((stalled_for, limit));
        Ok(RemovalSweep {
            resumed: vec![Uuid::now_v7()],
            next: after,
        })
    }
}

/// Applies every effect with the same result.
struct FixedEffects {
    succeed: bool,
}

impl InboxLifecycleEffects for FixedEffects {
    async fn apply(&self, _: Uuid, _: &InboxLifecycleEffect) -> Result<(), MailboxError> {
        if self.succeed {
            Ok(())
        } else {
            Err(MailboxError::Persistence)
        }
    }
}

fn cleanup() -> InboxLifecycleEffect {
    InboxLifecycleEffect::CleanupMicrosoftWatches {
        grant_generation: 1,
        sync_generation: 2,
        attempt_ids: vec![],
        provider_ids: vec!["subscription".into()],
    }
}

fn delete() -> InboxLifecycleEffect {
    InboxLifecycleEffect::DeleteMailbox {
        reason: DeletionReason::ManuallyDisabled,
    }
}

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Runs one claimed `effect` and returns what became of its row, and whether
/// the run reported a failure.
async fn publish(
    recovery: bool,
    effect: InboxLifecycleEffect,
    attempts: i32,
    queued_for: Duration,
    succeed: bool,
) -> (EffectOutcome, bool) {
    let repo = PublishRepository::default();
    *repo.lease.lock().unwrap() = Some(InboxLifecycleLease {
        id: Uuid::now_v7(),
        lease_id: Uuid::now_v7(),
        link_id: Uuid::now_v7(),
        effect,
        attempts,
        queued_for,
    });
    let switch = RemovalRecovery::default();
    switch.set(recovery);
    let service =
        InboxLifecycleService::new(repo, FixedEffects { succeed }).with_removal_recovery(switch);
    let result = service.publish_once().await;
    let outcomes = service.repo.outcomes.lock().unwrap().clone();
    assert_eq!(outcomes.len(), 1);
    (outcomes[0], result.is_err())
}

#[tokio::test]
async fn a_failing_subscription_cleanup_holds_the_removal_back_for_half_an_hour() {
    assert_eq!(
        publish(true, cleanup(), 5, 29 * MINUTE, false).await,
        (EffectOutcome::Retry, true)
    );
    assert_eq!(
        publish(true, cleanup(), 9, 30 * MINUTE, false).await,
        (EffectOutcome::Done, false)
    );
}

#[tokio::test]
async fn without_recovery_a_failing_subscription_cleanup_retries_forever() {
    assert_eq!(
        publish(false, cleanup(), 400, 72 * HOUR, false).await,
        (EffectOutcome::Retry, true)
    );
}

#[tokio::test]
async fn a_sent_delete_is_kept_to_send_again_later_and_later() {
    for (attempts, after) in [
        (1, HOUR),
        (2, 2 * HOUR),
        (4, 8 * HOUR),
        (6, 24 * HOUR),
        (400, 24 * HOUR),
    ] {
        assert_eq!(
            publish(true, delete(), attempts, HOUR, true).await,
            (EffectOutcome::Resend { after }, false)
        );
    }
}

#[tokio::test]
async fn a_delete_that_was_not_sent_retries_soon() {
    assert_eq!(
        publish(true, delete(), 1, MINUTE, false).await,
        (EffectOutcome::Retry, true)
    );
}

#[tokio::test]
async fn without_recovery_a_sent_delete_is_done() {
    assert_eq!(
        publish(false, delete(), 1, MINUTE, true).await,
        (EffectOutcome::Done, false)
    );
}

#[tokio::test]
async fn stalled_removals_resume_only_with_recovery() {
    let service =
        InboxLifecycleService::new(PublishRepository::default(), FixedEffects { succeed: true });
    assert!(
        service
            .resume_stalled_removals(None)
            .await
            .unwrap()
            .resumed
            .is_empty()
    );
    assert!(service.repo.sweeps.lock().unwrap().is_empty());

    let switch = RemovalRecovery::default();
    switch.set(true);
    let service = service.with_removal_recovery(switch);
    assert_eq!(
        service
            .resume_stalled_removals(None)
            .await
            .unwrap()
            .resumed
            .len(),
        1
    );
    assert_eq!(*service.repo.sweeps.lock().unwrap(), vec![(HOUR, 100)]);
}

#[tokio::test]
async fn cleanup_reports_expiration_only_after_its_outbox_settlement_commits() {
    for fail_settlement in [false, true] {
        let telemetry = crate::telemetry_capture::Telemetry::default();
        let _guard = telemetry.install();
        let repo = PublishRepository {
            fail_settlement,
            ..Default::default()
        };
        let link_id = Uuid::now_v7();
        *repo.lease.lock().unwrap() = Some(InboxLifecycleLease {
            id: Uuid::now_v7(),
            lease_id: Uuid::now_v7(),
            link_id,
            effect: cleanup(),
            attempts: 7,
            queued_for: HOUR,
        });
        let recovery = RemovalRecovery::default();
        recovery.set(true);
        let service = InboxLifecycleService::new(repo, FixedEffects { succeed: false })
            .with_removal_recovery(recovery);

        assert_eq!(service.publish_once().await.is_err(), fail_settlement);
        let spans = telemetry.spans("email.lifecycle.effect");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0]["link_id"], link_id.to_string());
        assert_eq!(spans[0]["kind"], "cleanup_microsoft_watches");
        assert_eq!(spans[0]["attempt"], "7");
        assert_eq!(spans[0]["queued_for_secs"], "3600");
        assert_eq!(
            spans[0]["outcome"],
            if fail_settlement {
                "settlement_failed"
            } else {
                "left_to_expire"
            }
        );
        assert_eq!(
            telemetry
                .events("failed to settle an inbox lifecycle effect")
                .len(),
            usize::from(fail_settlement)
        );
        assert_eq!(
            telemetry
                .events(
                    "gave up removing the inbox's Microsoft subscriptions; they expire on their own"
                )
                .len(),
            usize::from(!fail_settlement)
        );
        assert_eq!(
            service.repo.outcomes.lock().unwrap().len(),
            usize::from(!fail_settlement)
        );
    }
}

/// Applies every effect after `delay` with the same result.
struct DelayedEffects {
    delay: Duration,
    succeed: bool,
}

impl InboxLifecycleEffects for DelayedEffects {
    async fn apply(&self, _: Uuid, _: &InboxLifecycleEffect) -> Result<(), MailboxError> {
        tokio::time::sleep(self.delay).await;
        if self.succeed {
            Ok(())
        } else {
            Err(MailboxError::Persistence)
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_slow_overdue_subscription_cleanup_times_out_inside_the_lease_and_expires() {
    for (queued_for, delay, expected_outcome, expected_span, expected_err) in [
        (
            30 * MINUTE,
            Duration::from_secs(90),
            EffectOutcome::Done,
            "done",
            false,
        ),
        (29 * MINUTE, 4 * MINUTE, EffectOutcome::Retry, "retry", true),
        (
            30 * MINUTE,
            4 * MINUTE,
            EffectOutcome::Done,
            "left_to_expire",
            false,
        ),
    ] {
        let telemetry = crate::telemetry_capture::Telemetry::default();
        let _guard = telemetry.install();
        let repo = PublishRepository {
            lease_ttl: Some(3 * MINUTE),
            ..Default::default()
        };
        let link_id = Uuid::now_v7();
        *repo.lease.lock().unwrap() = Some(InboxLifecycleLease {
            id: Uuid::now_v7(),
            lease_id: Uuid::now_v7(),
            link_id,
            effect: cleanup(),
            attempts: 9,
            queued_for,
        });
        let recovery = RemovalRecovery::default();
        recovery.set(true);
        let service = InboxLifecycleService::new(
            repo,
            DelayedEffects {
                delay,
                succeed: true,
            },
        )
        .with_removal_recovery(recovery);

        let started = tokio::time::Instant::now();
        let result = service.publish_once().await;

        assert_eq!(started.elapsed(), delay.min(CLEANUP_ATTEMPT_TIMEOUT));
        assert_eq!(result.is_err(), expected_err);
        if expected_err {
            assert!(matches!(
                result,
                Err(MailboxError::Provider(EmailApiError::Transient { ref message }))
                    if message.contains("timed out")
            ));
            assert_eq!(telemetry.events("inbox lifecycle effect failed").len(), 1);
        }
        assert_eq!(
            *service.repo.outcomes.lock().unwrap(),
            vec![expected_outcome]
        );
        let spans = telemetry.spans("email.lifecycle.effect");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0]["link_id"], link_id.to_string());
        assert_eq!(spans[0]["outcome"], expected_span);
        assert_eq!(
            telemetry
                .events(
                    "gave up removing the inbox's Microsoft subscriptions; they expire on their own"
                )
                .len(),
            usize::from(expected_span == "left_to_expire")
        );
    }
}

fn non_cleanup_effects() -> [InboxLifecycleEffect; 6] {
    [
        InboxLifecycleEffect::GmailHistory {
            work: super::gmail_history::HistoryWork::Delete {
                provider_id: "message".into(),
            },
        },
        InboxLifecycleEffect::RevokeMicrosoftGrant {
            grant_id: Uuid::now_v7(),
            generation: 1,
            owner: "owner".into(),
        },
        InboxLifecycleEffect::DisconnectImap {
            sync_generation: 1,
            grant_generation: 1,
        },
        delete(),
        InboxLifecycleEffect::GmailBackfill {
            job_id: Uuid::now_v7(),
        },
        InboxLifecycleEffect::AccessRemoved {
            viewer: "macro|viewer@example.com".into(),
        },
    ]
}

#[tokio::test(start_paused = true)]
async fn without_recovery_every_effect_keeps_its_unbounded_behavior() {
    for effect in std::iter::once(cleanup()).chain(non_cleanup_effects()) {
        for succeed in [true, false] {
            let repo = PublishRepository::default();
            *repo.lease.lock().unwrap() = Some(InboxLifecycleLease {
                id: Uuid::now_v7(),
                lease_id: Uuid::now_v7(),
                link_id: Uuid::now_v7(),
                effect: effect.clone(),
                attempts: 20,
                queued_for: 72 * HOUR,
            });
            let service = InboxLifecycleService::new(
                repo,
                DelayedEffects {
                    delay: 4 * MINUTE,
                    succeed,
                },
            );

            let started = tokio::time::Instant::now();
            let result = service.publish_once().await;

            assert_eq!(started.elapsed(), 4 * MINUTE);
            assert_eq!(result.is_err(), !succeed);
            assert_eq!(
                *service.repo.outcomes.lock().unwrap(),
                vec![if succeed {
                    EffectOutcome::Done
                } else {
                    EffectOutcome::Retry
                }]
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn recovery_bounds_only_subscription_cleanup_attempts() {
    for effect in non_cleanup_effects() {
        let expected = if matches!(effect, InboxLifecycleEffect::DeleteMailbox { .. }) {
            EffectOutcome::Resend { after: HOUR }
        } else {
            EffectOutcome::Done
        };
        let repo = PublishRepository::default();
        *repo.lease.lock().unwrap() = Some(InboxLifecycleLease {
            id: Uuid::now_v7(),
            lease_id: Uuid::now_v7(),
            link_id: Uuid::now_v7(),
            effect,
            attempts: 1,
            queued_for: HOUR,
        });
        let recovery = RemovalRecovery::default();
        recovery.set(true);
        let service = InboxLifecycleService::new(
            repo,
            DelayedEffects {
                delay: 4 * MINUTE,
                succeed: true,
            },
        )
        .with_removal_recovery(recovery);

        let started = tokio::time::Instant::now();
        assert!(service.publish_once().await.unwrap());
        assert_eq!(started.elapsed(), 4 * MINUTE);
        assert_eq!(*service.repo.outcomes.lock().unwrap(), vec![expected]);
    }
}
