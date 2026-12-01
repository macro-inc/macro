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

    let (pass, downtime) = tokio::join!(
        operator.advance_runtime_update(macro_env::Environment::Develop),
        async {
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
        }
    );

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

    operator
        .advance_runtime_update(macro_env::Environment::Develop)
        .await
        .unwrap();

    let stored = operator.repo.runtime_updates.lock().unwrap()[0].clone();
    assert_eq!(stored.outcome, Some(RuntimeUpdateOutcome::Applied));
    assert_eq!(stored.from_version, None);
    assert_eq!(stored.fenced_at, None);
    assert_eq!(stored.restarted_at, None);
}
