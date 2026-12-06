use uuid::Uuid;

use super::*;

/// A running agent computer past its first start, its guest daemon connected.
fn running() -> ComputerState {
    ComputerState {
        daemon_connected: true,
        ..crate::domain::fakes::state(Phase::Running)
    }
}

#[test]
fn a_running_agent_past_its_first_start_is_redelivered() {
    assert_eq!(redeliverable(&running()), Ok(()));
}

#[test]
fn a_computer_not_running_is_refused() {
    for phase in [
        Phase::Booting,
        Phase::Stopped,
        Phase::Stopping,
        Phase::Destroying,
        Phase::Crashed {
            restarts: 3,
            retry: None,
        },
    ] {
        let state = ComputerState { phase, ..running() };
        assert_eq!(redeliverable(&state), Err(NotRedeliverable::NotRunning));
    }
}

/// The first start hands the agent its environment itself.
#[test]
fn an_agent_still_starting_for_the_first_time_is_refused() {
    let state = ComputerState {
        awaiting_agent: true,
        ..running()
    };
    assert_eq!(redeliverable(&state), Err(NotRedeliverable::FirstStart));
}

#[test]
fn a_computer_without_its_guest_daemon_is_refused() {
    let disconnected = ComputerState {
        daemon_connected: false,
        ..running()
    };
    assert_eq!(
        redeliverable(&disconnected),
        Err(NotRedeliverable::GuestDisconnected)
    );
}

/// The previous key goes only once the agent runs on the new one.
#[test]
fn an_undelivered_environment_keeps_the_previous_key() {
    let computer = ComputerId::new_from_uuid(Uuid::from_u128(1));
    let generation = EnrollmentGeneration::new(2);
    assert_eq!(
        AgentRedelivery::new(computer, generation, true).revocation,
        Revocation::Pending
    );
    assert_eq!(
        AgentRedelivery::new(computer, generation, false).revocation,
        Revocation::Kept
    );
    assert_eq!(
        serde_json::to_value(AgentRedelivery::new(computer, generation, true)).unwrap(),
        serde_json::json!({
            "computerId": computer.to_string(),
            "generation": 2,
            "delivered": true,
            "revocation": "pending",
        })
    );
}
