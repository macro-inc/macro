use super::*;
use crate::domain::enrollment::ComputerRole;

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ada-1@agents.macro.invalid".to_owned()).unwrap()
}

/// An agent computer's enrollment says only that it is one: the agent's
/// credentials never ride in it, they arrive over macrod's socket.
#[tokio::test]
async fn an_agent_computer_enrolls_as_an_agent_computer_without_credentials() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());

    assert_eq!(operator.run_fleet_effects().await.unwrap(), 1);

    let enrollments = operator.fleet.enrollments.lock().unwrap();
    assert_eq!(enrollments.len(), 1);
    assert_eq!(enrollments[0].0.role, ComputerRole::Agent);
    let wire = serde_json::to_value(&enrollments[0].0).unwrap();
    assert_eq!(wire["role"], "agent");
    assert!(wire.get("agent").is_none());

    // Its guest daemon's claim secret rides along, and only its hash stays.
    let secret = enrollments[0].0.guest_secret.as_ref().unwrap();
    assert_eq!(
        *operator.repo.guest_secrets.lock().unwrap(),
        std::collections::HashMap::from([((id, 1), secret.hash())])
    );
}

#[tokio::test]
async fn revoking_a_computers_harness_revokes_its_guest_credentials() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;

    operator
        .carry_out(id, &crate::domain::lifecycle::Effect::RevokeHarness)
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
    assert_eq!(enrollments[0].0.role, ComputerRole::Person);
    assert_eq!(enrollments[0].0.guest_secret, None);
    assert!(operator.repo.guest_secrets.lock().unwrap().is_empty());
}

/// A booting agent computer whose macrod just connected on [`HARNESS`].
async fn connected_agent_computer(
    operator: &ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices>,
) -> ComputerId {
    let id = paid_computer(operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());
    operator.run_fleet_effects().await.unwrap();
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.harness_id = Some(HARNESS);
        computer.state.awaiting_agent = true;
        computer.state.phase = crate::domain::lifecycle::Phase::Booting;
    }
    operator
        .repo
        .apply(id, crate::domain::lifecycle::Event::MacrodConnected, now())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn a_connected_agent_computer_gets_its_agent_handed_over() {
    let operator = operator(FakeFleet::default()).await;
    let id = connected_agent_computer(&operator).await;

    operator.run_fleet_effects().await.unwrap();

    let generation = operator.repo.computers.lock().unwrap()[&id].enrollment_generation;
    assert_eq!(
        *operator.harnesses.delivered_agents.lock().unwrap(),
        vec![(HARNESS, id, generation)]
    );
}

/// The hand-off is timed to when macrod took the agent, not to when the
/// hand-off was queued on the connection.
#[tokio::test]
async fn the_agent_counts_as_delivered_once_macrod_took_it() {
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
        .apply(id, crate::domain::lifecycle::Event::AgentOnline, now())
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

/// A macrod too old to take an agent fails the agent computer's start the
/// moment it connects, instead of at the agent's start deadline.
#[tokio::test]
async fn an_agent_computer_whose_macrod_cannot_take_an_agent_gives_up_on_connect() {
    let operator = operator(FakeFleet::default()).await;
    let id = paid_computer(&operator).await;
    operator.repo.agents.lock().unwrap().insert(id, ada());
    operator.run_fleet_effects().await.unwrap();
    {
        let mut computers = operator.repo.computers.lock().unwrap();
        let computer = computers.get_mut(&id).unwrap();
        computer.harness_id = Some(HARNESS);
        computer.state.awaiting_agent = true;
        computer.state.phase = crate::domain::lifecycle::Phase::Booting;
    }

    assert!(
        operator
            .macrod_connected(HARNESS, false)
            .await
            .unwrap()
            .is_computer()
    );
    operator.run_fleet_effects().await.unwrap();

    let state = operator.repo.computers.lock().unwrap()[&id].state.clone();
    assert_eq!(
        state.failure,
        Some(crate::domain::lifecycle::Failure::AgentUnsupported)
    );
    assert!(
        operator
            .harnesses
            .delivered_agents
            .lock()
            .unwrap()
            .is_empty()
    );
}

/// An agent computer whose agent reported online: running, macrod connected
/// on [`HARNESS`], its first start over.
async fn running_agent_computer(
    operator: &ComputerOperator<FakeRepo, FakeFleet, FakeHarnesses, FixedClock, FakeSetupNotices>,
) -> ComputerId {
    let id = connected_agent_computer(operator).await;
    operator.run_fleet_effects().await.unwrap();
    operator
        .repo
        .apply(id, crate::domain::lifecycle::Event::AgentOnline, now())
        .await
        .unwrap();
    operator.harnesses.delivered_agents.lock().unwrap().clear();
    id
}

/// A redelivery hands the running guest's own generation to macrod's
/// harness, and says the previous key goes once the agent runs on the new one.
#[tokio::test]
async fn a_running_agent_is_redelivered_its_environment_for_its_running_guest() {
    use crate::domain::agent_redelivery::{AgentRedeliveries as _, Revocation};
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;
    let generation = operator.repo.computers.lock().unwrap()[&id].enrollment_generation;

    let redelivered = operator.redeliver_agent(id).await.unwrap();

    assert_eq!(redelivered.generation, generation);
    assert!(redelivered.delivered);
    assert_eq!(redelivered.revocation, Revocation::Pending);
    assert_eq!(
        *operator.harnesses.redelivered_agents.lock().unwrap(),
        vec![(HARNESS, id, generation)]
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

/// macrod's socket never took it: the agent keeps its previous key.
#[tokio::test]
async fn an_unsent_redelivery_keeps_the_previous_key() {
    use crate::domain::agent_redelivery::{AgentRedeliveries as _, Revocation};
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;
    *operator.harnesses.redelivery_hand_off.lock().unwrap() =
        Some(crate::domain::agent_redelivery::RedeliveryHandOff::NotSent);

    let redelivered = operator.redeliver_agent(id).await.unwrap();

    assert!(!redelivered.delivered);
    assert_eq!(redelivered.revocation, Revocation::Kept);
}

/// Two redeliveries at once could leave the agent on the older key.
#[tokio::test]
async fn a_redelivery_while_another_is_under_way_is_refused() {
    use crate::domain::agent_redelivery::{
        AgentRedeliveries as _, AgentRedeliveryError, NotRedeliverable,
    };
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;
    *operator.harnesses.redelivery_hand_off.lock().unwrap() =
        Some(crate::domain::agent_redelivery::RedeliveryHandOff::UnderWay);

    assert!(matches!(
        operator.redeliver_agent(id).await,
        Err(AgentRedeliveryError::NotRedeliverable(
            NotRedeliverable::UnderWay
        ))
    ));
}

#[tokio::test]
async fn an_agent_is_redelivered_by_its_account_on_its_computer() {
    use crate::domain::agent_redelivery::AgentRedeliveries as _;
    let operator = operator(FakeFleet::default()).await;
    let id = running_agent_computer(&operator).await;

    let redelivered = operator.redeliver_agent_of(&ada()).await.unwrap();

    assert_eq!(redelivered.computer_id, id);
    let nobody = MacroUserIdStr::try_from("macro|nobody@agents.macro.invalid".to_owned()).unwrap();
    assert!(matches!(
        operator.redeliver_agent_of(&nobody).await,
        Err(crate::domain::agent_redelivery::AgentRedeliveryError::NotFound)
    ));
}

/// Nothing is issued or handed over for a computer that can't take its
/// agent now.
#[tokio::test]
async fn a_redelivery_is_refused_unless_the_running_agent_can_take_it() {
    use crate::domain::agent_redelivery::{
        AgentRedeliveries as _, AgentRedeliveryError, NotRedeliverable,
    };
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
        .apply(
            away,
            crate::domain::lifecycle::Event::MacrodDisconnected,
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        refused(operator.redeliver_agent(away).await),
        NotRedeliverable::MacrodDisconnected
    );

    let operator = super::operator(FakeFleet::default()).await;
    let moving = running_agent_computer(&operator).await;
    operator
        .repo
        .moves
        .lock()
        .unwrap()
        .push(crate::domain::moves::ComputerMove {
            id: crate::domain::moves::MoveId::generate(),
            computer_id: moving,
            from_host: HOST,
            to_host: HOST,
            stage: crate::domain::moves::MoveStage::CuttingOver,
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

/// The environment's release, as a fixed bundle.
struct FixedFirstRuntime(Option<&'static str>);

impl crate::domain::runtime_update::FirstRuntime for FixedFirstRuntime {
    fn first_runtime(
        &self,
    ) -> futures::future::BoxFuture<
        '_,
        Result<Option<crate::domain::runtime_update::FirstRuntimeBundle>, rootcause::Report>,
    > {
        let sha = self.0;
        Box::pin(async move {
            Ok(sha.map(|sha| crate::domain::runtime_update::FirstRuntimeBundle {
                release: semver::Version::new(4, 0, 5),
                bundle: crate::domain::runtime_update::RuntimeBundle {
                    version: sha.to_owned(),
                    digest: "0".repeat(64),
                    url: format!(
                        "https://bucket.s3.amazonaws.com/agent-runtime-bundles/{sha}/runtime.tar.zst?X-Amz-Signature=fake"
                    ),
                },
            }))
        })
    }
}

#[tokio::test]
async fn a_new_agent_computer_installs_the_environments_runtime_before_its_agent_is_handed_over() {
    let sha = "3333333333333333333333333333333333333333";
    let operator = operator(FakeFleet::default())
        .await
        .with_first_runtime(std::sync::Arc::new(FixedFirstRuntime(Some(sha))));
    let id = connected_agent_computer(&operator).await;

    operator.run_fleet_effects().await.unwrap();

    assert!(
        operator
            .fleet
            .calls
            .lock()
            .unwrap()
            .contains(&format!("install first runtime {id} {sha}"))
    );
    // Recorded as its release, so the rollout leaves it alone.
    assert_eq!(
        operator.repo.first_runtimes.lock().unwrap().get(&id),
        Some(&semver::Version::new(4, 0, 5))
    );
    let generation = operator.repo.computers.lock().unwrap()[&id].enrollment_generation;
    assert_eq!(
        *operator.harnesses.delivered_agents.lock().unwrap(),
        vec![(HARNESS, id, generation)]
    );
}

#[tokio::test]
async fn with_no_desired_release_the_agent_is_handed_over_on_its_images_runtime() {
    let operator = operator(FakeFleet::default())
        .await
        .with_first_runtime(std::sync::Arc::new(FixedFirstRuntime(None)));
    let id = connected_agent_computer(&operator).await;

    operator.run_fleet_effects().await.unwrap();

    assert!(
        !operator
            .fleet
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|call| call.starts_with("install first runtime"))
    );
    assert_eq!(operator.harnesses.delivered_agents.lock().unwrap().len(), 1);
    assert!(
        !operator
            .repo
            .first_runtimes
            .lock()
            .unwrap()
            .contains_key(&id)
    );
}
