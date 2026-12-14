use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use computer_screen_core::models::{Driver, SessionId};
use hosted_runtimes_core::guest::command::GuestCommandError;
use macro_user_id::user_id::MacroUserIdStr;
use teammate_guest_protocol::command::Capability;

use super::*;
use crate::computers::screen::fake_guest::FakeGuestCommands;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC0));

fn lease(agent: bool) -> Lease {
    Lease {
        computer_id: COMPUTER,
        session_id: SessionId::new(),
        driver: Driver {
            user_id: MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).unwrap(),
            name: Some("Alex Rivera".to_owned()),
        },
        agent_user_id: agent
            .then(|| MacroUserIdStr::try_from("macro|agent@example.com".to_owned()).unwrap()),
        started_at: Utc::now(),
        expires_at: Utc::now(),
    }
}

/// A guest whose screen commands end in `outcome`.
fn guest(outcome: ScreenOutcome) -> Arc<FakeGuestCommands> {
    FakeGuestCommands::answering(move |_| Ok(GuestOutcome::Screen(outcome.clone())))
}

fn screen(guest: &Arc<FakeGuestCommands>, tasks: &TaskTracker) -> (GuestScreen, CancellationToken) {
    let shutdown = CancellationToken::new();
    (
        GuestScreen::new(Some(guest.shared()), tasks, shutdown.clone()),
        shutdown,
    )
}

#[tokio::test]
async fn the_agent_is_told_before_the_take_over_counts() {
    let guest = guest(ScreenOutcome::Taken {});
    let tasks = TaskTracker::new();
    let lease = lease(true);
    let (screen, _) = screen(&guest, &tasks);

    assert_eq!(screen.driving(&lease).await, Ok(()));

    assert_eq!(
        guest.sent(),
        [GuestCommand::Screen(ScreenCommand::Take {
            drive: ScreenDrive {
                id: lease.drive_id().as_str().to_owned(),
                driver: Some("Alex Rivera".to_owned()),
                taken_at_ms: lease.started_at.timestamp_millis(),
            }
        })]
    );
    assert_eq!(guest.deadlines(), [15_000]);
}

#[tokio::test]
async fn an_agent_that_cannot_be_told_refuses_the_take_over() {
    let failures: [Box<dyn Fn() -> Arc<FakeGuestCommands>>; 5] = [
        Box::new(|| guest(ScreenOutcome::Failed {})),
        Box::new(|| guest(ScreenOutcome::Superseded {})),
        Box::new(|| FakeGuestCommands::answering(|_| Err(GuestCommandError::TimedOut))),
        Box::new(|| {
            FakeGuestCommands::answering(|_| {
                Err(GuestCommandError::Unsupported(Capability::ScreenTake))
            })
        }),
        // An agent's computer whose daemon is away.
        Box::new(|| FakeGuestCommands::answering(|_| Err(GuestCommandError::NotConnected))),
    ];
    for (index, failure) in failures.iter().enumerate() {
        let guest = failure();
        let tasks = TaskTracker::new();
        let (screen, _) = screen(&guest, &tasks);
        assert_eq!(
            screen.driving(&lease(true)).await,
            Err(AgentNotPaused),
            "{index}"
        );
    }
}

#[tokio::test]
async fn a_computer_with_no_agent_and_no_guest_has_nothing_to_tell() {
    let guest = FakeGuestCommands::answering(|_| Err(GuestCommandError::NotConnected));
    let tasks = TaskTracker::new();
    let (screen, _) = screen(&guest, &tasks);
    assert_eq!(screen.driving(&lease(false)).await, Ok(()));
}

#[tokio::test]
async fn without_a_fleet_nothing_is_sent() {
    let tasks = TaskTracker::new();
    let screen = GuestScreen::new(None, &tasks, CancellationToken::new());
    assert_eq!(screen.driving(&lease(true)).await, Ok(()));
    screen.released(&lease(true), None).await;
}

#[tokio::test]
async fn a_hand_back_is_sent_with_its_note_off_the_callers_path() {
    let guest = guest(ScreenOutcome::Released {});
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);
    let lease = lease(true);

    screen.released(&lease, Some("done".to_owned())).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), guest.arrived.notified())
        .await
        .expect("the hand-back was never sent");
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    let sent = guest.sent();
    let [GuestCommand::Screen(ScreenCommand::Release { drive, hand_back })] = sent.as_slice()
    else {
        panic!("{sent:?}");
    };
    assert_eq!(drive.id, lease.drive_id().as_str());
    assert_eq!(hand_back.note.as_deref(), Some("done"));
    assert!(hand_back.returned_at_ms >= lease.started_at.timestamp_millis());
}

async fn wait_for_sent(guest: &FakeGuestCommands, count: usize) {
    while guest.sent().len() < count {
        tokio::time::timeout(std::time::Duration::from_secs(5), guest.arrived.notified())
            .await
            .expect("expected guest command did not arrive");
    }
}

#[tokio::test(start_paused = true)]
async fn a_transient_not_connected_and_failed_hand_back_recovers_on_retry() {
    let answers = Mutex::new(VecDeque::from([
        Err(GuestCommandError::NotConnected),
        Ok(GuestOutcome::Screen(ScreenOutcome::Failed {})),
        Ok(GuestOutcome::Screen(ScreenOutcome::Released {})),
    ]));
    let guest = FakeGuestCommands::answering(move |_| {
        answers
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected extra release attempt")
    });
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);
    let lease = lease(true);

    screen.released(&lease, Some("done".to_owned())).await;
    wait_for_sent(&guest, 3).await;
    tokio::time::advance(Duration::from_secs(5)).await;
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    let sent = guest.sent();
    assert_eq!(sent.len(), 3);
    for command in &sent {
        let GuestCommand::Screen(ScreenCommand::Release { drive, hand_back }) = command else {
            panic!("{command:?}");
        };
        assert_eq!(drive.id, lease.drive_id().as_str());
        assert_eq!(hand_back.note.as_deref(), Some("done"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_transient_transport_failure_recovers_on_retry() {
    let answers = Mutex::new(VecDeque::from([
        Err(GuestCommandError::TimedOut),
        Ok(GuestOutcome::Screen(ScreenOutcome::Released {})),
    ]));
    let guest = FakeGuestCommands::answering(move |_| {
        answers
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected extra release attempt")
    });
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);
    let lease = lease(true);

    screen.released(&lease, None).await;
    wait_for_sent(&guest, 2).await;
    tokio::time::advance(Duration::from_secs(5)).await;
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    assert_eq!(guest.sent().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_persistently_failing_hand_back_bounds_retries_cleanly() {
    let guest = FakeGuestCommands::answering(|_| Err(GuestCommandError::NotConnected));
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);

    screen.released(&lease(true), None).await;
    wait_for_sent(&guest, RELEASE_ATTEMPTS).await;
    tokio::time::advance(Duration::from_secs(10)).await;
    assert_eq!(guest.sent().len(), RELEASE_ATTEMPTS);
    assert!(screen.releases.as_ref().unwrap().lock().active.is_empty());

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
    assert_eq!(guest.sent().len(), RELEASE_ATTEMPTS);
}

#[tokio::test(start_paused = true)]
async fn a_new_take_over_supersedes_a_retrying_hand_back_immediately() {
    let guest = FakeGuestCommands::answering(|command| match command {
        GuestCommand::Screen(ScreenCommand::Release { .. }) => Err(GuestCommandError::NotConnected),
        GuestCommand::Screen(ScreenCommand::Take { .. }) => {
            Ok(GuestOutcome::Screen(ScreenOutcome::Taken {}))
        }
        other => panic!("unexpected command: {other:?}"),
    });
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);
    let first = lease(true);
    let second = lease(true);

    screen.released(&first, None).await;
    wait_for_sent(&guest, 1).await;
    // While the first hand-back is waiting in retry backoff, a new take-over
    // starts and cancels any further retries of the stale release.
    assert_eq!(screen.driving(&second).await, Ok(()));
    tokio::time::advance(Duration::from_secs(10)).await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    let sent = guest.sent();
    assert_eq!(sent.len(), 2);
    assert!(matches!(
        &sent[0],
        GuestCommand::Screen(ScreenCommand::Release { drive, .. })
            if drive.id == first.drive_id().as_str()
    ));
    assert!(matches!(
        &sent[1],
        GuestCommand::Screen(ScreenCommand::Take { drive })
            if drive.id == second.drive_id().as_str()
    ));
}

#[tokio::test(start_paused = true)]
async fn a_newer_hand_back_supersedes_an_earlier_retrying_hand_back() {
    let first = lease(true);
    let second = lease(true);
    let first_id = first.drive_id().as_str().to_owned();
    let second_id = second.drive_id().as_str().to_owned();
    let first_id_for_answer = first_id.clone();
    let guest = FakeGuestCommands::answering(move |command| match command {
        GuestCommand::Screen(ScreenCommand::Release { drive, .. })
            if drive.id == first_id_for_answer =>
        {
            Err(GuestCommandError::NotConnected)
        }
        GuestCommand::Screen(ScreenCommand::Release { .. }) => {
            Ok(GuestOutcome::Screen(ScreenOutcome::Released {}))
        }
        other => panic!("unexpected command: {other:?}"),
    });
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);

    screen.released(&first, Some("first".to_owned())).await;
    wait_for_sent(&guest, 1).await;
    screen.released(&second, Some("second".to_owned())).await;
    wait_for_sent(&guest, 2).await;
    tokio::time::advance(Duration::from_secs(10)).await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    let sent = guest.sent();
    assert_eq!(sent.len(), 2);
    assert!(matches!(
        &sent[0],
        GuestCommand::Screen(ScreenCommand::Release { drive, .. }) if drive.id == first_id
    ));
    assert!(matches!(
        &sent[1],
        GuestCommand::Screen(ScreenCommand::Release { drive, hand_back })
            if drive.id == second_id && hand_back.note.as_deref() == Some("second")
    ));
}

#[tokio::test(start_paused = true)]
async fn superseded_and_unsupported_outcomes_stop_retrying_immediately() {
    let cases: [Box<dyn Fn() -> Arc<FakeGuestCommands>>; 2] = [
        Box::new(|| guest(ScreenOutcome::Superseded {})),
        Box::new(|| {
            FakeGuestCommands::answering(|_| {
                Err(GuestCommandError::Unsupported(Capability::ScreenRelease))
            })
        }),
    ];
    for case in cases {
        let guest = case();
        let tasks = TaskTracker::new();
        let (screen, shutdown) = screen(&guest, &tasks);

        screen.released(&lease(true), None).await;
        wait_for_sent(&guest, 1).await;
        tokio::time::advance(Duration::from_secs(10)).await;
        assert_eq!(guest.sent().len(), 1);

        shutdown.cancel();
        tasks.close();
        tasks.wait().await;
    }
}

#[tokio::test]
async fn shutdown_stops_a_retrying_hand_back_immediately() {
    let guest = FakeGuestCommands::answering(|_| Err(GuestCommandError::NotConnected));
    let tasks = TaskTracker::new();
    let (screen, shutdown) = screen(&guest, &tasks);

    screen.released(&lease(true), None).await;
    wait_for_sent(&guest, 1).await;

    shutdown.cancel();
    tasks.close();
    // Backoff is 250 ms; shutdown must wake the sleep immediately instead of
    // waiting for the next retry attempt.
    tokio::time::timeout(Duration::from_millis(100), tasks.wait())
        .await
        .expect("shutdown waited for hand-back retry backoff");
    assert_eq!(guest.sent().len(), 1);
}
