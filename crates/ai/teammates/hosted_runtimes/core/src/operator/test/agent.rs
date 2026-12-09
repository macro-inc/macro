use super::*;
use crate::enrollment::ComputerRole;

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ada-1@agents.macro.invalid".to_owned()).unwrap()
}

/// An agent computer's enrollment says only that it is one: the agent's
/// credentials never ride in it, they arrive in `agent.deliver`. It gets
/// its team harness but no harness pairing: its guest daemon claims with
/// the guest secret.
#[tokio::test]
async fn an_agent_computer_enrolls_as_an_agent_computer_without_credentials() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());

    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);

    let enrollments = operator.fleet.enrollments.lock().unwrap();
    assert_eq!(enrollments.len(), 1);
    assert_eq!(enrollments[0].0.role(), ComputerRole::Agent);
    assert_eq!(enrollments[0].0.pairing_id(), None);
    let wire = serde_json::to_value(&enrollments[0].0).unwrap();
    assert_eq!(wire["role"], "agent");
    assert!(wire.get("agent").is_none());
    assert!(wire.get("device_secret").is_none());
    assert!(operator.harnesses.enrollments.lock().unwrap().is_empty());
    assert_eq!(
        *operator.harnesses.hosted_harnesses.lock().unwrap(),
        vec![id]
    );

    // Its guest daemon's claim secret rides along, and only its hash stays.
    let crate::enrollment::EnrollmentClaim::Agent { guest_secret } = &enrollments[0].0.claim else {
        panic!("not an agent's enrollment");
    };
    assert_eq!(
        *operator.repo.guest_secrets.lock().unwrap(),
        std::collections::HashMap::from([((id, 1), guest_secret.hash())])
    );
}

/// A create retried on a guest that exists is issued again only while its
/// daemon has not claimed this generation.
#[tokio::test]
async fn an_agent_computer_is_enrolled_again_only_until_its_guest_claims() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());
    operator.run_fleet_effects().await.unwrap();
    let retry = Effect::Create {
        host: HOST,
        start: true,
        generation: EnrollmentGeneration::new(1),
    };

    operator.carry_out(id, &retry).await.unwrap();
    assert_eq!(operator.fleet.enrollments.lock().unwrap().len(), 2);

    operator.repo.guest_claims.lock().unwrap().insert((id, 1));
    operator.carry_out(id, &retry).await.unwrap();
    assert_eq!(operator.fleet.enrollments.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn revoking_a_computers_harness_revokes_its_guest_credentials() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;

    operator
        .carry_out(id, &crate::lifecycle::Effect::RevokeHarness)
        .await
        .unwrap();

    assert_eq!(*operator.repo.guest_revocations.lock().unwrap(), vec![id]);
}

#[tokio::test]
async fn a_person_computer_enrolls_as_a_person_computer() {
    let operator = operator(FakeFleet::default()).await;
    paid_computer(&operator).await;

    operator.run_fleet_effects().await.unwrap();

    let enrollments = operator.fleet.enrollments.lock().unwrap();
    assert_eq!(enrollments[0].0.role(), ComputerRole::Person);
    assert!(enrollments[0].0.pairing_id().is_some());
    assert!(
        operator
            .harnesses
            .hosted_harnesses
            .lock()
            .unwrap()
            .is_empty()
    );
    assert!(operator.repo.guest_secrets.lock().unwrap().is_empty());
}

/// A booting agent computer whose guest daemon just connected.
async fn connected_agent_computer(
    operator: &ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices>,
) -> ComputerId {
    let id = paid_computer(operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());
    operator.run_fleet_effects().await.unwrap();
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();

        computer.state.awaiting_agent = true;
        computer.state.phase = crate::lifecycle::Phase::Booting;
    }
    operator.guest_connected(id).await.unwrap();
    id
}

/// An agent's computer runs no macrod: one connecting there is not its
/// presence and hands nothing over.
#[tokio::test]
async fn macrod_on_an_agent_computer_changes_nothing() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());
    operator.run_fleet_effects().await.unwrap();
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.harness_id = Some(HARNESS);
        computer.state.awaiting_agent = true;
        computer.state.phase = crate::lifecycle::Phase::Booting;
    }

    operator.macrod_connected(HARNESS).await.unwrap();
    operator.run_fleet_effects().await.unwrap();

    let computer = operator.repo.computers.lock().unwrap()[&id].clone();
    assert!(!computer.state.daemon_connected);
    assert_eq!(computer.enrolled_at, None);
    assert!(
        operator
            .harnesses
            .delivered_agents
            .lock()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_connected_agent_computer_gets_its_agent_handed_over() {
    let operator = operator(FakeFleet::default()).await;
    let id = connected_agent_computer(&operator).await;

    operator.run_fleet_effects().await.unwrap();

    let generation = operator.repo.computers.lock().unwrap()[&id].enrollment_generation;
    assert_eq!(
        *operator.harnesses.delivered_agents.lock().unwrap(),
        vec![(id, generation)]
    );
}

/// The hand-off is timed to when it was sent, not to when it was
/// queued on the connection.
#[tokio::test]
async fn the_agent_counts_as_delivered_once_its_hand_off_is_sent() {
    let operator = operator(FakeFleet::default()).await;
    let id = connected_agent_computer(&operator).await;
    let delivered_at = || {
        operator.repo.computers.lock().unwrap()[&id]
            .state
            .setup
            .as_ref()
            .and_then(|setup| setup.agent_delivered_at)
    };
    assert!(
        operator.repo.computers.lock().unwrap()[&id]
            .state
            .setup
            .as_ref()
            .is_some_and(|setup| setup.connected_at.is_some())
    );
    assert_eq!(delivered_at(), None);

    operator.run_fleet_effects().await.unwrap();

    assert!(delivered_at().is_some());
}

#[tokio::test]
async fn an_agent_already_online_is_not_handed_over_again() {
    let operator = operator(FakeFleet::default()).await;
    let id = connected_agent_computer(&operator).await;
    operator
        .repo
        .apply(id, crate::lifecycle::Event::AgentOnline, now())
        .await
        .unwrap();

    operator.run_fleet_effects().await.unwrap();

    assert!(
        operator
            .harnesses
            .delivered_agents
            .lock()
            .unwrap()
            .is_empty()
    );
}

/// An agent computer whose agent reported online: running, its guest daemon connected,
/// its first start over.
async fn running_agent_computer(
    operator: &ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices>,
) -> ComputerId {
    let id = connected_agent_computer(operator).await;
    operator.run_fleet_effects().await.unwrap();
    operator
        .repo
        .apply(id, crate::lifecycle::Event::AgentOnline, now())
        .await
        .unwrap();
    operator.harnesses.delivered_agents.lock().unwrap().clear();
    id
}

/// A redelivery hands the running guest's own generation to its guest
/// daemon, and says the previous key goes once the agent runs on the new one.
#[tokio::test]
async fn a_running_agent_is_redelivered_its_environment_for_its_running_guest() {
    use crate::agent_redelivery::{AgentRedeliveries as _, Revocation};
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;
    let generation = operator.repo.computers.lock().unwrap()[&id].enrollment_generation;

    let redelivered = operator.redeliver_agent(id).await.unwrap();

    assert_eq!(redelivered.generation, generation);
    assert!(redelivered.delivered);
    assert_eq!(redelivered.revocation, Revocation::Pending);
    assert_eq!(
        *operator.harnesses.redelivered_agents.lock().unwrap(),
        vec![(id, generation)]
    );
    // An operator's redelivery changes nothing in the computer's lifecycle.
    assert!(
        operator
            .harnesses
            .delivered_agents
            .lock()
            .unwrap()
            .is_empty()
    );
}

/// The guest daemon never installed it: the agent keeps its previous key.
#[tokio::test]
async fn an_unsent_redelivery_keeps_the_previous_key() {
    use crate::agent_redelivery::{AgentRedeliveries as _, Revocation};
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;
    *operator.harnesses.redelivery_hand_off.lock().unwrap() =
        Some(crate::agent_redelivery::RedeliveryHandOff::NotSent);

    let redelivered = operator.redeliver_agent(id).await.unwrap();

    assert!(!redelivered.delivered);
    assert_eq!(redelivered.revocation, Revocation::Kept);
}

/// Two redeliveries at once could leave the agent on the older key.
#[tokio::test]
async fn a_redelivery_while_another_is_under_way_is_refused() {
    use crate::agent_redelivery::{AgentRedeliveries as _, AgentRedeliveryError, NotRedeliverable};
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;
    *operator.harnesses.redelivery_hand_off.lock().unwrap() =
        Some(crate::agent_redelivery::RedeliveryHandOff::UnderWay);

    assert!(matches!(
        operator.redeliver_agent(id).await,
        Err(AgentRedeliveryError::NotRedeliverable(
            NotRedeliverable::UnderWay
        ))
    ));
}

#[tokio::test]
async fn an_agent_is_redelivered_by_its_account_on_its_computer() {
    use crate::agent_redelivery::AgentRedeliveries as _;
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;

    let redelivered = operator.redeliver_agent_of(&ada()).await.unwrap();

    assert_eq!(redelivered.computer_id, id);
    let nobody = MacroUserIdStr::try_from("macro|nobody@agents.macro.invalid".to_owned()).unwrap();
    assert!(matches!(
        operator.redeliver_agent_of(&nobody).await,
        Err(crate::agent_redelivery::AgentRedeliveryError::NotFound)
    ));
}

/// Nothing is issued or handed over for a computer that can't take its
/// agent now.
#[tokio::test]
async fn a_redelivery_is_refused_unless_the_running_agent_can_take_it() {
    use crate::agent_redelivery::{AgentRedeliveries as _, AgentRedeliveryError, NotRedeliverable};
    let refused = |result: Result<_, AgentRedeliveryError>| match result {
        Err(AgentRedeliveryError::NotRedeliverable(reason)) => reason,
        other => panic!("expected a refusal, got {other:?}"),
    };

    let operator = operator(FakeFleet::default()).await;
    let person = paid_computer(&operator).await;
    assert_eq!(
        refused(operator.redeliver_agent(person).await),
        NotRedeliverable::NoAgent
    );
    assert!(matches!(
        operator
            .redeliver_agent(ComputerId::new_from_uuid(Uuid::from_u128(99)))
            .await,
        Err(AgentRedeliveryError::NotFound)
    ));

    let operator = super::operator(FakeFleet::default()).await;
    let starting = connected_agent_computer(&operator).await;
    assert_eq!(
        refused(operator.redeliver_agent(starting).await),
        NotRedeliverable::FirstStart
    );

    let operator = super::operator(FakeFleet::default()).await;
    let away = running_agent_computer(&operator).await;
    operator
        .repo
        .apply(away, crate::lifecycle::Event::GuestDisconnected, now())
        .await
        .unwrap();
    assert_eq!(
        refused(operator.redeliver_agent(away).await),
        NotRedeliverable::GuestDisconnected
    );

    let operator = super::operator(FakeFleet::default()).await;
    let moving = running_agent_computer(&operator).await;
    operator
        .repo
        .moves
        .lock()
        .unwrap()
        .push(crate::moves::ComputerMove {
            id: crate::moves::MoveId::generate(),
            computer_id: moving,
            from_host: HOST,
            to_host: HOST,
            stage: crate::moves::MoveStage::CuttingOver,
            ticket: None,
            rounds: 1,
            last_round_bytes: None,
            was_running: Some(true),
            flipped_at: None,
            error: None,
            created_by: "internal".to_owned(),
            created_at: now(),
        });
    assert_eq!(
        refused(operator.redeliver_agent(moving).await),
        NotRedeliverable::Held
    );

    assert!(
        operator
            .harnesses
            .redelivered_agents
            .lock()
            .unwrap()
            .is_empty()
    );
}
