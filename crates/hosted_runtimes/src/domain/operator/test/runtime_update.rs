//! The runtime update pass stamps each step the guest reports as it
//! happens, and a stamp it cannot write never fails the update.

use super::*;
use crate::domain::fakes::StoredRuntimeUpdate;
use crate::domain::lifecycle::Phase;
use crate::domain::runtime_update::{
    RuntimeBundle, RuntimeUpdateAbandoned, RuntimeUpdateAdmin, RuntimeUpdateDowntime,
    RuntimeUpdateOutcome, RuntimeUpdateProgress, RuntimeUpdates,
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
        computer.state.daemon_connected = true;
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
            RuntimeUpdateProgress::Replacing {
                from: FROM.to_owned(),
            },
            RuntimeUpdateProgress::Fenced {},
            RuntimeUpdateProgress::Restarted {},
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
            RuntimeUpdateProgress::Replacing {
                from: FROM.to_owned(),
            },
            RuntimeUpdateProgress::Fenced {},
            RuntimeUpdateProgress::Restarted {},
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
        runtime_progress: vec![RuntimeUpdateProgress::Replacing {
            from: FROM.to_owned(),
        }],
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

/// The guest downloads only from the bucket its enrollment named, so a
/// bundle presigned anywhere else never reaches it.
#[tokio::test]
async fn a_bundle_from_another_origin_than_the_deployments_is_refused_before_the_guest() {
    let operator = operator(FakeFleet::default()).await;
    let id = computer_with_a_pending_update(&operator).await;
    operator.repo.runtime_updates.lock().unwrap()[0].bundle = RuntimeBundle {
        url: format!(
            "http://localstack:4566/local-teammate-runtime/agent-runtime-bundles/{TO}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
        ..bundle()
    };

    operator.advance_runtime_update().await.unwrap();

    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Refused));
    assert!(!stored.deferred);
    assert!(
        !operator
            .fleet
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call.starts_with("update runtime")),
        "{id}"
    );
}

#[tokio::test]
async fn a_queued_update_whose_channel_paused_is_deferred_without_starting() {
    let operator = operator(FakeFleet::default()).await;
    computer_with_a_pending_update(&operator).await;
    {
        let mut updates = operator.repo.runtime_updates.lock().unwrap();
        updates[0].halted = true;
        // Inside its last 20 minutes: still deferred, never expired.
        updates[0].deadline = now() + chrono::Duration::minutes(10);
    }

    operator.advance_runtime_update().await.unwrap();

    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Refused));
    assert!(
        stored.deferred,
        "a halted rollout is not a try of its computer"
    );
    assert!(operator.fleet.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_update_an_earlier_lease_may_have_run_forgets_what_its_computer_runs() {
    let operator = operator(FakeFleet::default()).await;
    let id = computer_with_a_pending_update(&operator).await;
    {
        // Its outcome was lost, and its channel has since rolled back.
        let mut updates = operator.repo.runtime_updates.lock().unwrap();
        updates[0].attempted = true;
        updates[0].halted = true;
    }

    operator.advance_runtime_update().await.unwrap();

    // Settled on the guest, it is deferred without another swap, and what
    // the computer runs is no longer taken for the release it had.
    assert_eq!(
        *operator.repo.runtime_versions_forgotten.lock().unwrap(),
        vec![id]
    );
    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Refused));
    assert!(stored.deferred);
    assert!(
        !operator
            .fleet
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call.starts_with("update runtime"))
    );
}

#[tokio::test]
async fn an_update_its_guest_never_started_is_abandoned_and_frees_its_computer() {
    let operator = operator(FakeFleet::default()).await;
    let id = computer_with_a_pending_update(&operator).await;
    // A lease holds it, as one whose guest is unreachable keeps renewing.
    let holder = Uuid::from_u128(9);
    operator
        .repo
        .claim_runtime_update(holder, chrono::Duration::minutes(21), &[])
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        operator.abandon(UPDATE).await.unwrap(),
        RuntimeUpdateAbandoned::Abandoned
    );

    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Abandoned));
    assert_eq!(stored.finished_at, Some(now()));
    assert_eq!(stored.lease_holder, None);
    // A lease may have sent it to the guest: what the computer runs is unknown.
    assert_eq!(
        *operator.repo.runtime_versions_forgotten.lock().unwrap(),
        vec![id]
    );
    // The holder's late outcome is ignored.
    assert!(
        !operator
            .repo
            .finish_runtime_update(holder, UPDATE, RuntimeUpdateOutcome::Applied.into())
            .await
            .unwrap()
    );
    assert_eq!(
        operator.outcome(UPDATE).await.unwrap(),
        Some(RuntimeUpdateOutcome::Abandoned.into())
    );
    // Abandoning it again is the same answer.
    assert_eq!(
        operator.abandon(UPDATE).await.unwrap(),
        RuntimeUpdateAbandoned::Abandoned
    );
    // It no longer holds the computer: another update can be requested.
    assert!(
        operator
            .repo
            .request_runtime_update(id, &bundle(), &[])
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn an_update_its_guest_started_or_that_ended_is_not_abandoned() {
    let operator = operator(FakeFleet::default()).await;
    computer_with_a_pending_update(&operator).await;
    operator.repo.runtime_updates.lock().unwrap()[0].fenced_at = Some(now());

    assert_eq!(
        operator.abandon(UPDATE).await.unwrap(),
        RuntimeUpdateAbandoned::Started
    );
    assert_eq!(
        operator.repo.runtime_updates.lock().unwrap()[0].outcome,
        None
    );

    operator.repo.runtime_updates.lock().unwrap()[0].outcome = Some(RuntimeUpdateOutcome::Applied);
    assert_eq!(
        operator.abandon(UPDATE).await.unwrap(),
        RuntimeUpdateAbandoned::Settled(RuntimeUpdateOutcome::Applied)
    );
    assert_eq!(
        operator.abandon(Uuid::from_u128(5)).await.unwrap(),
        RuntimeUpdateAbandoned::NotFound
    );
}
