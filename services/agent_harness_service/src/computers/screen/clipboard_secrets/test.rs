use hosted_runtimes::domain::guest::command::GuestCommandError;
use teammate_guest_protocol::command::{Capability, HomeOutcome};

use super::*;
use crate::computers::screen::fake_guest::FakeGuestCommands;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC1));

#[tokio::test]
async fn the_guest_says_whether_a_secret_is_marked() {
    for (outcome, state) in [
        (ClipboardOutcome::Clear {}, ClipboardState::Clear),
        (ClipboardOutcome::Secret {}, ClipboardState::Secret),
        (ClipboardOutcome::Failed {}, ClipboardState::Unknown),
    ] {
        let guest =
            FakeGuestCommands::answering(move |_| Ok(GuestOutcome::Clipboard(outcome.clone())));
        let secrets = GuestClipboardSecrets::new(guest.shared());
        assert_eq!(secrets.state(COMPUTER).await, state);
        assert_eq!(
            guest.sent(),
            [GuestCommand::Clipboard(ClipboardCommand::Check {})]
        );
        assert_eq!(guest.deadlines(), [3_000]);
    }
}

#[tokio::test]
async fn a_guest_that_cant_be_asked_is_unknown() {
    let failures: [Box<dyn Fn() -> Result<GuestOutcome, GuestCommandError> + Send + Sync>; 4] = [
        Box::new(|| Err(GuestCommandError::NotConnected)),
        Box::new(|| Err(GuestCommandError::TimedOut)),
        Box::new(|| Err(GuestCommandError::Unsupported(Capability::ClipboardCheck))),
        Box::new(|| Ok(GuestOutcome::Home(HomeOutcome::Busy {}))),
    ];
    for (index, failure) in failures.into_iter().enumerate() {
        let guest = FakeGuestCommands::answering(move |_| failure());
        let secrets = GuestClipboardSecrets::new(guest.shared());
        assert_eq!(
            secrets.state(COMPUTER).await,
            ClipboardState::Unknown,
            "{index}"
        );
    }
}
