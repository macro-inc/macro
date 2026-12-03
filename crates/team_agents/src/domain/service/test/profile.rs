//! A team admin's edit of an agent's name, picture and job description.

use super::*;

fn other_team() -> EntityAccessReceipt<AdminTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user(ADMIN),
        "0193a1b2-0000-7000-8000-0000000000bb",
        EntityType::Team,
    )
}

#[tokio::test]
async fn an_admin_renames_an_agent_repictures_it_and_changes_its_job() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();

    let updated = service
        .update(
            receipt(),
            &created.user_id,
            UpdateTeamAgent {
                name: Some("  Ada Lovelace ".to_owned()),
                avatar_url: Some(Some("https://static.example.com/ada.png".to_owned())),
                job_description: Some(" Runs payroll. ".to_owned()),
            },
        )
        .await
        .expect("the edit succeeds");

    assert_eq!(updated.user_id, created.user_id);
    assert_eq!(updated.name, "Ada Lovelace");
    assert_eq!(updated.job_description, "Runs payroll.");
    assert_eq!(updated.personality, "Dry, direct, kind.");
    assert_eq!(updated.computer_id, created.computer_id);
    assert_eq!(
        journal.entries()[before..],
        [
            r#"account.update name=Some("Ada Lovelace") picture=Some(Some("https://static.example.com/ada.png")) job=Some("Runs payroll.")"#.to_owned(),
            r#"picture.changed Some("https://static.example.com/ada.png")"#.to_owned(),
            r#"repo.set_profile name=Some("Ada Lovelace") job=Some("Runs payroll.")"#.to_owned(),
        ]
    );
}

/// The picture lives on the account only: removing it tells other clients
/// and leaves the repository alone.
#[tokio::test]
async fn removing_the_picture_changes_only_the_account() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();

    let updated = service
        .update(
            receipt(),
            &created.user_id,
            UpdateTeamAgent {
                avatar_url: Some(None),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(updated.name, "Sam Rivera");
    assert_eq!(
        journal.entries()[before..],
        [
            "account.update name=None picture=Some(None) job=None".to_owned(),
            "picture.changed None".to_owned(),
        ]
    );
}

#[tokio::test]
async fn an_edit_is_checked_as_an_invite_is_before_anything_changes() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();

    for (request, refused) in [
        (
            UpdateTeamAgent {
                name: Some("   ".to_owned()),
                ..UpdateTeamAgent::default()
            },
            "invalid_name",
        ),
        (
            UpdateTeamAgent {
                name: Some("a".repeat(MAX_NAME_CHARS + 1)),
                ..UpdateTeamAgent::default()
            },
            "invalid_name",
        ),
        (
            UpdateTeamAgent {
                avatar_url: Some(Some("http://static.example.com/ada.png".to_owned())),
                ..UpdateTeamAgent::default()
            },
            "invalid_avatar",
        ),
        (
            UpdateTeamAgent {
                job_description: Some("j".repeat(MAX_PROFILE_CHARS + 1)),
                ..UpdateTeamAgent::default()
            },
            "invalid_profile",
        ),
        (UpdateTeamAgent::default(), "nothing_to_change"),
    ] {
        let error = service
            .update(receipt(), &created.user_id, request)
            .await
            .expect_err(refused);
        assert_eq!(<&str>::from(&error), refused);
    }
    assert_eq!(journal.entries().len(), before);
}

#[tokio::test]
async fn another_teams_agent_or_the_rollout_off_changes_nothing() {
    let (service, journal, flags) = service_with_flags(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();
    let rename = UpdateTeamAgent {
        name: Some("Ada Lovelace".to_owned()),
        ..UpdateTeamAgent::default()
    };

    assert!(matches!(
        service
            .update(other_team(), &created.user_id, rename.clone())
            .await,
        Err(TeamAgentError::NotFound)
    ));
    flags.set(false);
    assert!(matches!(
        service.update(receipt(), &created.user_id, rename).await,
        Err(TeamAgentError::NotEnabled)
    ));
    assert_eq!(journal.entries().len(), before);
}

/// A repository that doesn't answer fails the edit with Macro's copy already
/// changed, and saving again still reaches the repository, though the
/// account has nothing left to change.
#[tokio::test]
async fn a_failed_repository_commit_is_retried_by_saving_again() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let rename = UpdateTeamAgent {
        name: Some(LOST_REPO_ANSWER.to_owned()),
        ..UpdateTeamAgent::default()
    };

    assert!(matches!(
        service
            .update(receipt(), &created.user_id, rename.clone())
            .await,
        Err(TeamAgentError::RepoUnavailable(_))
    ));
    assert_eq!(
        service.list(receipt()).await.unwrap().agents[0].name,
        LOST_REPO_ANSWER
    );
    let _ = service.update(receipt(), &created.user_id, rename).await;
    assert_eq!(
        journal
            .entries()
            .iter()
            .filter(|entry| entry.starts_with("repo.set_profile"))
            .count(),
        2
    );
}
