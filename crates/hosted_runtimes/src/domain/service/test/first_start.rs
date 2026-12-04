//! A computer released after failing its first start twice is destroyed and
//! its agent teammate taken back; agents coming online end setup.

use super::*;
use crate::domain::lifecycle::{Event, Failure};
use crate::domain::setup::SetupTimeline;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(Uuid::from_u128(1));

#[tokio::test]
async fn a_computer_failing_its_first_start_twice_is_released_and_its_agent_taken_back() {
    let repo = FakeRepo::default();
    let mut setting_up = computer(COMPUTER, Phase::Booting);
    setting_up.state.setup = Some(SetupTimeline::started(now()));
    repo.computers.lock().unwrap().insert(COMPUTER, setting_up);
    let service = service_with(repo, FakePlan::default());
    let refused = Event::EffectFailed {
        failure: Failure::Create,
        reason: "create refused".to_owned(),
    };
    for event in [refused.clone(), Event::TeamRetry, refused] {
        service.repo.apply(COMPUTER, event, now()).await.unwrap();
    }

    let effects = effects_of(&service.repo, COMPUTER);
    assert!(
        effects.contains(&Effect::Destroy { host: HOST }),
        "{effects:?}"
    );
    assert!(effects.contains(&Effect::UndoAgentInvite), "{effects:?}");
    assert_eq!(
        service.repo.computers.lock().unwrap()[&COMPUTER]
            .state
            .phase,
        Phase::Destroying
    );
}

#[tokio::test]
async fn an_agent_coming_online_completes_its_computers_setup() {
    let repo = FakeRepo::default();
    let mut starting = computer(COMPUTER, Phase::Running);
    starting.state.awaiting_agent = true;
    repo.computers.lock().unwrap().insert(COMPUTER, starting);
    let service = service_with(repo, FakePlan::default());

    service.agent_online(TEAM, COMPUTER).await.unwrap();

    let computers = service.repo.computers.lock().unwrap();
    assert!(!computers[&COMPUTER].state.awaiting_agent);
    assert_eq!(computers[&COMPUTER].setup_completed_at, Some(now()));
}

#[tokio::test]
async fn an_agent_online_again_keeps_the_first_setup_time() {
    let repo = FakeRepo::default();
    let earlier = now() - chrono::Duration::hours(1);
    let mut set_up = computer(COMPUTER, Phase::Running);
    set_up.setup_completed_at = Some(earlier);
    repo.computers.lock().unwrap().insert(COMPUTER, set_up);
    let service = service_with(repo, FakePlan::default());

    service.agent_online(TEAM, COMPUTER).await.unwrap();

    assert_eq!(
        service.repo.computers.lock().unwrap()[&COMPUTER].setup_completed_at,
        Some(earlier)
    );
}
