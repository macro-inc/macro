use crate::domain::models::ComputerSize;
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
fn a_computer_released_for_a_refused_charge_is_payment_declined_even_without_a_fleet() {
    for availability in [FleetAttachment::Attached, FleetAttachment::Detached] {
        assert_eq!(
            computer_state(ComputerStatusKind::Released, availability, false, true),
            ComputerState::PaymentDeclined
        );
    }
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
fn a_purchase_still_confirming_lists_as_purchasing() {
    assert_eq!(
        roster_error(ComputerError::NotPurchased).unwrap(),
        ComputerState::Purchasing
    );
    assert!(roster_error(ComputerError::NotFound).is_err());
}

#[test]
fn no_room_keeps_the_size_it_had_no_room_for() {
    assert!(matches!(
        purchase_error(ComputerError::SoldOut(ComputerSize::Large)),
        TeamAgentError::NoRoom(ComputerSize::Large)
    ));
}

#[test]
fn a_declined_card_is_its_own_refusal() {
    assert!(matches!(
        purchase_error(ComputerError::Billing(
            hosted_runtimes::domain::ports::BillingError::PaymentFailed
        )),
        TeamAgentError::PaymentDeclined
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
