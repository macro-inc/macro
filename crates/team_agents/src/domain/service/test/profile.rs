//! An edit of an agent's name, picture and job description, by a team admin
//! or by the agent itself.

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
                portrait: None,
                job_description: Some(" Runs payroll. ".to_owned()),
                voice: None,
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

const TEAL_DUNES: AgentPortrait = AgentPortrait {
    colour: PortraitColour::Teal,
    background: PortraitBackground::Dunes,
};

/// A drawn picture keeps the look it was drawn from, so the editor reopens
/// on it; the list shows it too.
#[tokio::test]
async fn a_drawn_picture_keeps_its_portrait() {
    let (service, _journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    assert_eq!(created.portrait, None);

    let updated = service
        .update(
            receipt(),
            &created.user_id,
            UpdateTeamAgent {
                avatar_url: Some(Some("https://static.example.com/drawn.png".to_owned())),
                portrait: Some(Some(TEAL_DUNES)),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(updated.portrait, Some(TEAL_DUNES));
    assert_eq!(
        service.list(receipt()).await.unwrap().agents[0].portrait,
        Some(TEAL_DUNES)
    );
}

/// An uploaded picture has no look: a picture sent without a portrait
/// clears the stored one, and an edit that leaves the picture alone keeps it.
#[tokio::test]
async fn a_picture_without_a_portrait_clears_the_stored_one() {
    let (service, _journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    service
        .update(
            receipt(),
            &created.user_id,
            UpdateTeamAgent {
                avatar_url: Some(Some("https://static.example.com/drawn.png".to_owned())),
                portrait: Some(Some(TEAL_DUNES)),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .unwrap();

    let renamed = service
        .update(
            receipt(),
            &created.user_id,
            UpdateTeamAgent {
                name: Some("Ada Lovelace".to_owned()),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.portrait, Some(TEAL_DUNES));

    let uploaded = service
        .update(
            receipt(),
            &created.user_id,
            UpdateTeamAgent {
                avatar_url: Some(Some("https://static.example.com/photo.png".to_owned())),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(uploaded.portrait, None);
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
        (
            UpdateTeamAgent {
                name: Some("Ada Lovelace".to_owned()),
                portrait: Some(Some(TEAL_DUNES)),
                ..UpdateTeamAgent::default()
            },
            "portrait_without_picture",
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

/// An agent asked to change its own face, name and role does it with its own
/// credential, with the same effects as an admin's edit: the account and
/// seed, the live picture event, and its repository.
#[tokio::test]
async fn an_agent_changes_its_own_portrait_name_and_role() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();

    let updated = service
        .update_own(
            agent_receipt(&created.user_id),
            UpdateTeamAgent {
                name: Some("Ada Lovelace".to_owned()),
                avatar_url: Some(Some("https://static.example.com/drawn.png".to_owned())),
                portrait: Some(Some(TEAL_DUNES)),
                job_description: Some("Runs payroll.".to_owned()),
                voice: None,
            },
        )
        .await
        .expect("the agent's edit succeeds");

    assert_eq!(updated.user_id, created.user_id);
    assert_eq!(updated.name, "Ada Lovelace");
    assert_eq!(updated.job_description, "Runs payroll.");
    assert_eq!(updated.portrait, Some(TEAL_DUNES));
    assert_eq!(
        journal.entries()[before..],
        [
            r#"account.update name=Some("Ada Lovelace") picture=Some(Some("https://static.example.com/drawn.png")) job=Some("Runs payroll.")"#.to_owned(),
            r#"picture.changed Some("https://static.example.com/drawn.png")"#.to_owned(),
            r#"repo.set_profile name=Some("Ada Lovelace") job=Some("Runs payroll.")"#.to_owned(),
        ]
    );
}

/// Only an agent of the receipt's team edits itself this way: a person on
/// the team, or the agent on another team's receipt, is not found, and an
/// agent whose creator lost the rollout is refused.
#[tokio::test]
async fn only_an_agent_of_the_team_edits_itself() {
    let (service, journal, flags) = service_with_flags(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();
    let rename = UpdateTeamAgent {
        name: Some("Ada Lovelace".to_owned()),
        ..UpdateTeamAgent::default()
    };
    let other_team = EntityAccessReceipt::dangerously_assert_authenticated_user(
        created.user_id.clone(),
        "0193a1b2-0000-7000-8000-0000000000bb",
        EntityType::Team,
    );

    assert!(matches!(
        service.update_own(receipt(), rename.clone()).await,
        Err(TeamAgentError::NotFound)
    ));
    assert!(matches!(
        service.update_own(other_team, rename.clone()).await,
        Err(TeamAgentError::NotFound)
    ));
    flags.set(false);
    assert!(matches!(
        service
            .update_own(agent_receipt(&created.user_id), rename)
            .await,
        Err(TeamAgentError::NotEnabled)
    ));
    assert_eq!(journal.entries().len(), before);
}

#[tokio::test]
async fn an_agents_own_edit_is_checked_as_an_admins_is() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();

    let error = service
        .update_own(
            agent_receipt(&created.user_id),
            UpdateTeamAgent {
                avatar_url: Some(Some("http://static.example.com/drawn.png".to_owned())),
                portrait: Some(Some(TEAL_DUNES)),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .expect_err("an http picture is refused");

    assert_eq!(<&str>::from(&error), "invalid_avatar");
    assert_eq!(journal.entries().len(), before);
}

/// A new voice is stored with the seed and committed to the repository's
/// `config/voice.json`, which the agent's next call reads at join.
#[tokio::test]
async fn an_agent_changes_its_own_voice_for_its_next_call() {
    let (service, journal) = service(true, FakeComputers::default());
    let created = service.create(receipt(), request()).await.unwrap();
    let before = journal.entries().len();

    service
        .update_own(
            agent_receipt(&created.user_id),
            UpdateTeamAgent {
                voice: Some(VoiceModel::parse("aura-2-orion-en").unwrap()),
                ..UpdateTeamAgent::default()
            },
        )
        .await
        .expect("the voice change succeeds");

    assert_eq!(
        journal.entries()[before..],
        [
            "account.update name=None picture=None job=None voice=aura-2-orion-en".to_owned(),
            "repo.set_voice aura-2-orion-en".to_owned(),
        ]
    );
}
