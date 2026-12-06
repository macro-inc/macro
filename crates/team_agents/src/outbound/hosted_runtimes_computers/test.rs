use hosted_runtimes::domain::models::ComputerStatusKind;

use super::*;

#[test]
fn an_attached_computer_maps_to_the_agents_state() {
    for (kind, state) in [
        (ComputerStatusKind::SettingUp, ComputerState::SettingUp),
        (ComputerStatusKind::Ready, ComputerState::Ready),
        (ComputerStatusKind::Unhealthy, ComputerState::Unhealthy),
        (
            ComputerStatusKind::WaitingForCapacity,
            ComputerState::Paused,
        ),
        (ComputerStatusKind::Starting, ComputerState::Paused),
        (ComputerStatusKind::Stopping, ComputerState::Paused),
        (ComputerStatusKind::Stopped, ComputerState::Paused),
        (ComputerStatusKind::NeedsAttention, ComputerState::Failed),
        (ComputerStatusKind::Failed, ComputerState::Failed),
        (ComputerStatusKind::Released, ComputerState::Released),
        (ComputerStatusKind::Purchasing, ComputerState::Purchasing),
    ] {
        assert_eq!(
            computer_state(kind, FleetAttachment::Attached, false, false),
            state,
            "{kind:?}"
        );
    }
}

#[test]
fn without_a_fleet_a_live_computer_is_paused_but_terminal_ones_stay() {
    assert_eq!(
        computer_state(
            ComputerStatusKind::Ready,
            FleetAttachment::Detached,
            true,
            false
        ),
        ComputerState::Paused
    );
    assert_eq!(
        computer_state(
            ComputerStatusKind::Failed,
            FleetAttachment::Detached,
            false,
            false
        ),
        ComputerState::Failed
    );
    assert_eq!(
        computer_state(
            ComputerStatusKind::Released,
            FleetAttachment::Detached,
            false,
            false
        ),
        ComputerState::Released
    );
}

#[test]
fn removing_an_agent_whose_computer_is_already_released_succeeds() {
    assert!(released::<()>(Err(ComputerError::Rejected(Rejected::Released))).is_ok());
    assert!(released::<()>(Err(ComputerError::NotFound)).is_ok());
    assert!(released(Ok(())).is_ok());
}

#[test]
fn removing_an_agent_while_its_purchase_confirms_is_refused_until_it_settles() {
    assert!(matches!(
        released::<()>(Err(ComputerError::NotPurchased)),
        Err(TeamAgentError::PurchaseConfirming)
    ));
}

#[test]
fn removing_an_agent_while_a_runtime_update_holds_its_computer_is_busy() {
    assert!(matches!(
        released::<()>(Err(ComputerError::Rejected(
            Rejected::RuntimeUpdateInProgress
        ))),
        Err(TeamAgentError::ComputerBusy)
    ));
}

#[test]
fn a_purchase_still_confirming_lists_as_purchasing() {
    assert_eq!(
        roster_error(ComputerError::NotPurchased).unwrap(),
        ComputerState::Purchasing
    );
    assert!(roster_error(ComputerError::NotFound).is_err());
}

#[test]
fn no_room_is_its_own_refusal() {
    assert!(matches!(
        purchase_error(ComputerError::SoldOut),
        TeamAgentError::NoRoom
    ));
}

#[test]
fn a_team_on_a_trial_is_told_why() {
    assert!(matches!(
        purchase_error(ComputerError::PaidPlan(
            hosted_runtimes::domain::ports::PaidPlanError::TeamOnTrial
        )),
        TeamAgentError::ComputerUnavailable(message) if message.contains("trial")
    ));
}

#[test]
fn an_up_computer_waiting_on_its_agent_says_so() {
    assert_eq!(
        computer_state(
            ComputerStatusKind::Ready,
            FleetAttachment::Attached,
            true,
            false
        ),
        ComputerState::AwaitingAgent
    );
}

#[test]
fn a_hibernated_computer_is_asleep_though_it_reads_ready() {
    for kind in [ComputerStatusKind::Ready, ComputerStatusKind::Unhealthy] {
        for awaiting_agent in [false, true] {
            assert_eq!(
                computer_state(kind, FleetAttachment::Attached, awaiting_agent, true),
                ComputerState::Paused,
                "{kind:?}"
            );
        }
    }
}
