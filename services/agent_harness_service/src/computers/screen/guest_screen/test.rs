use std::sync::Arc;

use chrono::Utc;
use computer_screen::domain::models::{Driver, SessionId};
use hosted_runtimes::domain::guest::command::GuestCommandError;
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
