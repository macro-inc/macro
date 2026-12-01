//! The runtime update pass stamps each step the guest reports as it
//! happens, and a stamp it cannot write never fails the update.

use super::*;
use crate::domain::fakes::StoredRuntimeUpdate;
use crate::domain::lifecycle::Phase;
use crate::domain::runtime_update::{
    RuntimeBundle, RuntimeUpdateDowntime, RuntimeUpdateKind, RuntimeUpdateOutcome,
    RuntimeUpdateProgress, RuntimeUpdates,
};

const UPDATE: Uuid = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0001);
const FROM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TO: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn bundle() -> RuntimeBundle {
    RuntimeBundle {
        version: TO.to_owned(),
        digest: "c".repeat(64),
        url: format!(
            "https://fixture.s3.amazonaws.com/agent-runtime-bundles/{TO}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
        kind: RuntimeUpdateKind::Update,
    }
}

/// A running agent teammate's computer with one pending update.
async fn computer_with_a_pending_update(
    operator: &ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices>,
) -> ComputerId {
    let id = paid_computer(operator).await;
    operator.repo.agents.lock().unwrap().insert(
        id,
        MacroUserIdStr::try_from("macro|ada-1@agents.macro.invalid".to_owned()).unwrap(),
    );
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.state.phase = Phase::Running;
        computer.state.macrod_connected = true;
    }
    operator
        .repo
        .runtime_updates
        .lock()
        .unwrap()
        .push(StoredRuntimeUpdate::pending(UPDATE, id, bundle()));
    id
}

#[tokio::test]
async fn the_restart_is_stamped_before_the_update_finishes_so_the_online_report_pairs_with_it() {
    let (release, released) = tokio::sync::oneshot::channel();
    let operator = operator(FakeFleet {
        runtime_progress: vec![
            RuntimeUpdateProgress::Replacing(FROM.to_owned()),
            RuntimeUpdateProgress::Fenced,
            RuntimeUpdateProgress::Restarted,
        ],
        runtime_release: Mutex::new(Some(released)),
        ..FakeFleet::default()
    })
    .await;
    let id = computer_with_a_pending_update(&operator).await;

    let (pass, downtime) = tokio::join!(operator.advance_runtime_update(), async {
        // The guest holds the update open until the agent is back.
        while operator.repo.runtime_updates.lock().unwrap()[0]
            .restarted_at
            .is_none()
        {
            operator.repo.runtime_update_stamped.notified().await;
        }
        let downtime = operator
            .repo
            .runtime_update_back_online(id, now())
            .await
            .unwrap();
        release.send(()).unwrap();
        downtime
    });

    pass.unwrap();
    assert_eq!(
        downtime,
        Some(RuntimeUpdateDowntime {
            id: UPDATE,
            to_version: TO.to_owned(),
            from_version: Some(FROM.to_owned()),
            outcome: None,
            fenced_at: Some(now()),
            restarted_at: now(),
            back_online_at: now(),
        })
    );
    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Applied));
    assert_eq!(stored.from_version.as_deref(), Some(FROM));
    assert_eq!(stored.fenced_at, Some(now()));
    assert_eq!(stored.restarted_at, Some(now()));
    assert_eq!(stored.back_online_at, Some(now()));
    assert!(
        operator
            .fleet
            .calls
            .lock()
            .unwrap()
            .contains(&format!("update runtime {id} {UPDATE} {TO}"))
    );
}

#[tokio::test]
async fn stamps_that_cannot_be_written_do_not_fail_the_update() {
    let operator = operator(FakeFleet {
        runtime_progress: vec![
            RuntimeUpdateProgress::Replacing(FROM.to_owned()),
            RuntimeUpdateProgress::Fenced,
            RuntimeUpdateProgress::Restarted,
        ],
        ..FakeFleet::default()
    })
    .await;
    computer_with_a_pending_update(&operator).await;
    operator
        .repo
        .fail_runtime_update_stamps
        .store(true, std::sync::atomic::Ordering::SeqCst);

    operator.advance_runtime_update().await.unwrap();

    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Applied));
    assert_eq!(stored.from_version, None);
    assert_eq!(stored.fenced_at, None);
    assert_eq!(stored.restarted_at, None);
}

#[tokio::test]
async fn a_third_guest_refusal_of_a_release_logs_its_computer_skipped_once() {
    use crate::domain::release_channel::ChannelName;
    use crate::domain::release_rollout::RolloutBatch;
    use tracing_subscriber::layer::{Context, Layer};
    use tracing_subscriber::prelude::*;

    #[derive(Clone, Default)]
    struct Skips(std::sync::Arc<std::sync::atomic::AtomicUsize>);
    impl<S: tracing::Subscriber> Layer<S> for Skips {
        fn on_event(&self, event: &tracing::Event<'_>, _context: Context<'_, S>) {
            let skip = event
                .metadata()
                .fields()
                .iter()
                .any(|field| field.name() == "reason")
                && *event.metadata().level() == tracing::Level::WARN;
            if skip {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }

    let operator = operator(FakeFleet {
        runtime_progress: vec![RuntimeUpdateProgress::Replacing(FROM.to_owned())],
        runtime_outcome: Some(RuntimeUpdateOutcome::Refused),
        ..FakeFleet::default()
    })
    .await;
    let id = computer_with_a_pending_update(&operator).await;
    let rollout = RolloutBatch {
        channel: ChannelName::try_new("stable").unwrap(),
        version: semver::Version::parse("1.1.0").unwrap(),
        batch: 1,
    };
    {
        let mut updates = operator.repo.runtime_updates.lock().unwrap();
        updates[0].rollout = Some(rollout.clone());
        for n in 1..=2 {
            let mut refused = StoredRuntimeUpdate::pending(
                Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0000 - n),
                id,
                bundle(),
            );
            refused.rollout = Some(rollout.clone());
            refused.outcome = Some(RuntimeUpdateOutcome::Refused);
            refused.from_version = Some(FROM.to_owned());
            updates.push(refused);
        }
    }
    let skips = Skips::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(skips.clone()));

    operator.advance_runtime_update().await.unwrap();
    operator.advance_runtime_update().await.unwrap();

    assert_eq!(
        operator.repo.runtime_updates.lock().unwrap()[0].outcome,
        Some(RuntimeUpdateOutcome::Refused)
    );
    assert_eq!(skips.0.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_update_of_a_computer_asleep_at_its_claim_is_refused_as_deferred() {
    let operator = operator(FakeFleet::default()).await;
    let id = computer_with_a_pending_update(&operator).await;
    operator
        .repo
        .computers
        .lock()
        .unwrap()
        .get_mut(&id)
        .unwrap()
        .hibernated_at = Some(now());

    operator.advance_runtime_update().await.unwrap();

    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Refused));
    assert!(stored.deferred);
    assert!(operator.fleet.calls.lock().unwrap().is_empty());
}

/// Make the pending update a release rollout's update to 1.1.0.
fn from_the_rollout(
    operator: &ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices>,
) {
    operator.repo.runtime_updates.lock().unwrap()[0].rollout =
        Some(crate::domain::release_rollout::RolloutBatch {
            channel: crate::domain::release_channel::ChannelName::try_new("stable").unwrap(),
            version: semver::Version::parse("1.1.0").unwrap(),
            batch: 1,
        });
}

async fn update_failures_after(
    outcome: RuntimeUpdateOutcome,
    rollout: bool,
) -> Vec<crate::domain::ports::RuntimeUpdateFailedNotice> {
    let operator = operator(FakeFleet {
        runtime_progress: vec![RuntimeUpdateProgress::Replacing(FROM.to_owned())],
        runtime_outcome: Some(outcome),
        ..FakeFleet::default()
    })
    .await;
    computer_with_a_pending_update(&operator).await;
    if rollout {
        from_the_rollout(&operator);
    }
    operator.advance_runtime_update().await.unwrap();
    assert_eq!(
        operator.repo.runtime_updates.lock().unwrap()[0].outcome,
        Some(outcome)
    );
    operator.notices.update_failures.lock().unwrap().clone()
}

#[tokio::test]
async fn a_rollout_update_that_needs_its_inviter_tells_them_once() {
    use crate::domain::ports::{RuntimeUpdateFailedNotice, RuntimeUpdateFailure};

    for (outcome, failure) in [
        (
            RuntimeUpdateOutcome::RolledBack,
            RuntimeUpdateFailure::RolledBack,
        ),
        (
            RuntimeUpdateOutcome::RollbackFailed,
            RuntimeUpdateFailure::RollbackFailed,
        ),
        (
            RuntimeUpdateOutcome::NeedsOperator,
            RuntimeUpdateFailure::Held,
        ),
    ] {
        let sent = update_failures_after(outcome, true).await;
        assert_eq!(
            sent,
            vec![RuntimeUpdateFailedNotice {
                update_id: UPDATE,
                computer_id: sent[0].computer_id,
                agent: MacroUserIdStr::try_from("macro|ada-1@agents.macro.invalid".to_owned())
                    .unwrap(),
                version: semver::Version::parse("1.1.0").unwrap(),
                failure,
            }],
            "{outcome:?}"
        );
    }
}

#[tokio::test]
async fn an_applied_or_retried_update_or_one_outside_a_rollout_tells_no_one() {
    for outcome in [
        RuntimeUpdateOutcome::Applied,
        RuntimeUpdateOutcome::Refused,
        RuntimeUpdateOutcome::Busy,
        RuntimeUpdateOutcome::Incompatible,
    ] {
        assert!(
            update_failures_after(outcome, true).await.is_empty(),
            "{outcome:?}"
        );
    }
    // The CLI's update is an operator's own; it has no release to name.
    assert!(
        update_failures_after(RuntimeUpdateOutcome::RolledBack, false)
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_failure_notice_that_cannot_be_sent_does_not_change_the_outcome() {
    let operator = operator(FakeFleet {
        runtime_progress: vec![RuntimeUpdateProgress::Replacing(FROM.to_owned())],
        runtime_outcome: Some(RuntimeUpdateOutcome::RolledBack),
        ..FakeFleet::default()
    })
    .await;
    operator
        .notices
        .fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    computer_with_a_pending_update(&operator).await;
    from_the_rollout(&operator);

    operator.advance_runtime_update().await.unwrap();

    assert_eq!(operator.notices.update_failures.lock().unwrap().len(), 1);
    assert_eq!(
        operator.repo.runtime_updates.lock().unwrap()[0].outcome,
        Some(RuntimeUpdateOutcome::RolledBack)
    );
}
