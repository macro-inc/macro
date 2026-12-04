//! Finishing a removal for an operator, seated or half done.

use super::*;

/// A removal that took the seat but left the rest (membership, repository)
/// is finished from its team, with the agent's own account as the remover;
/// again, it changes nothing that isn't already gone.
#[tokio::test]
async fn finishing_a_half_done_removal_releases_what_is_left() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let team_id: Uuid = TEAM.parse().unwrap();
    service
        .repository
        .remove_seat(&created.user_id)
        .await
        .unwrap();
    let before = journal.entries().len();

    service
        .finish_removal(team_id, &created.user_id)
        .await
        .expect("the removal finishes");

    assert_eq!(
        journal.entries()[before..],
        [
            "computer.release".to_owned(),
            "api_key.revoke_all".to_owned(),
            "agent.browser_network_key cleared".to_owned(),
            "connections.revoke_all".to_owned(),
            "mailbox.release".to_owned(),
            "repo.delete".to_owned(),
            format!("team.take_back {team_id} by {}", created.user_id.as_ref()),
            "seat.remove".to_owned(),
        ]
    );
    service
        .finish_removal(team_id, &created.user_id)
        .await
        .expect("finishing again is safe");
}

/// A seated agent is finished as an admin's removal would, named as removed
/// by its inviter.
#[tokio::test]
async fn finishing_a_seated_agents_removal_takes_it_off_the_team() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let team_id: Uuid = TEAM.parse().unwrap();

    service
        .finish_removal(team_id, &created.user_id)
        .await
        .unwrap();

    assert!(journal.entries().contains(&format!(
        "team.take_back {team_id} by macro|admin@example.com"
    )));
    assert_eq!(journal.entries().last().unwrap(), "seat.remove");
    assert!(service.list(receipt()).await.unwrap().agents.is_empty());
}

/// Never a person's account, and never an agent seated on another team.
#[tokio::test]
async fn finishing_refuses_a_person_and_an_agent_of_another_team() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let team_id: Uuid = TEAM.parse().unwrap();
    let before = journal.entries().len();
    let person = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();

    assert!(matches!(
        service.finish_removal(team_id, &person).await,
        Err(TeamAgentError::NotFound)
    ));
    assert!(matches!(
        service.finish_removal(Uuid::nil(), &created.user_id).await,
        Err(TeamAgentError::NotFound)
    ));
    assert_eq!(journal.entries().len(), before);
    assert_eq!(service.list(receipt()).await.unwrap().agents.len(), 1);
}

/// A computer released mid-removal may redial before the seat goes; it gets
/// no fresh key or repository token that would outlive the removal.
#[tokio::test]
async fn a_released_computer_enrolls_without_its_agent() {
    let (service, journal) = service(true, FakeComputers::default());
    service.create(receipt(), request()).await.unwrap();
    let team_id: Uuid = TEAM.parse().unwrap();
    let computer = ComputerId::new_from_uuid(COMPUTER);
    service.computers.release(team_id, computer).await.unwrap();
    let before = journal.entries().len();

    let enrollment = service
        .issue_enrollment(computer, EnrollmentGeneration::new(1))
        .await
        .unwrap();

    assert!(enrollment.is_none());
    assert_eq!(journal.entries().len(), before);
}

/// Without a seat, a team the agent has no computer on is not its team: a
/// mistyped team id releases nothing.
#[tokio::test]
async fn finishing_a_seatless_agent_on_a_team_it_never_had_is_not_found() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    service
        .repository
        .remove_seat(&created.user_id)
        .await
        .unwrap();
    service.computers.links.lock().unwrap().clear();
    let before = journal.entries().len();

    assert!(matches!(
        service.finish_removal(Uuid::nil(), &created.user_id).await,
        Err(TeamAgentError::NotFound)
    ));
    assert_eq!(journal.entries().len(), before);
}
