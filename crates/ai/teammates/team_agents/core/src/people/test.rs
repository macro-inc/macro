use std::sync::Mutex;

use agent_credentials::{AGENT_TEAMMATES_FLAG, FakeAgentCreators};
use feature_flags_core::fake::FakeFeatureFlags;
use feature_flags_core::{FlagSnapshot, FlagValue};
use macro_user_id::cowlike::CowLike;
use uuid::Uuid;

use super::*;

const AGENT: &str = "macro|ada@agents.example.com";
const CREATOR: &str = "macro|creator@example.com";
const TEAM_OWNER: &str = "macro|owner@example.com";
const ADMIN: &str = "macro|admin@example.com";
const MEMBER: &str = "macro|member@example.com";
const STRANGER: &str = "macro|stranger@example.com";

const COMPUTER: ComputerId = ComputerId::new_from_uuid(Uuid::from_u128(0xC1));

fn user(raw: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(raw).unwrap().into_owned()
}

fn key() -> PersonKey {
    PersonKey::parse("0123456789abcdef").unwrap()
}

fn as_of() -> DateTime<Utc> {
    "2026-12-04T10:00:00Z".parse().unwrap()
}

#[derive(Debug, thiserror::Error)]
#[error("storage failed")]
struct StorageFailed;

/// Who manages the agent, as `team_agents` says.
struct Managers(TeamAgentManager);

impl TeamAgentManagers for Managers {
    type Err = StorageFailed;

    async fn manager(&self, user: &MacroUserIdStr<'_>) -> Result<TeamAgentManager, StorageFailed> {
        if user.as_ref() == AGENT {
            Ok(self.0.clone())
        } else {
            Ok(TeamAgentManager::NotATeammate)
        }
    }

    async fn managed_by(
        &self,
        _manager: &MacroUserIdStr<'_>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, StorageFailed> {
        Ok(Vec::new())
    }
}

/// The agent's team: its owner, an admin and a member.
struct Teams;

impl AgentTeams for Teams {
    async fn role_on_team_of(
        &self,
        person: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamRole>, rootcause::Report> {
        if agent.as_ref() != AGENT {
            return Ok(None);
        }
        Ok(match person.as_ref() {
            TEAM_OWNER => Some(TeamRole::Owner),
            ADMIN => Some(TeamRole::Admin),
            MEMBER | CREATOR => Some(TeamRole::Member),
            _ => None,
        })
    }
}

/// The agent's computer, in `state`, or none.
struct Computer(Option<ComputerState>);

impl AgentComputers for Computer {
    async fn computer_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<(ComputerId, ComputerState)>, rootcause::Report> {
        assert_eq!(agent.as_ref(), AGENT);
        Ok(self.0.map(|state| (COMPUTER, state)))
    }
}

/// A computer that answers with `failure`, or with an empty list and no
/// card, and remembers what it was asked.
#[derive(Default)]
struct Reader {
    failure: Option<ReadFailure>,
    asked: Mutex<Vec<(ComputerId, PeopleQuery)>>,
}

impl Reader {
    fn failing(failure: ReadFailure) -> Self {
        Self {
            failure: Some(failure),
            ..Self::default()
        }
    }

    fn asked(&self) -> Vec<(ComputerId, PeopleQuery)> {
        self.asked.lock().unwrap().clone()
    }
}

impl PeopleReader for Reader {
    async fn list(
        &self,
        computer: ComputerId,
        _now: DateTime<Utc>,
    ) -> Result<PeopleList, ReadFailure> {
        self.asked
            .lock()
            .unwrap()
            .push((computer, PeopleQuery::List));
        match self.failure {
            Some(failure) => Err(failure),
            None => Ok(PeopleList {
                as_of: as_of(),
                people: Vec::new(),
                unreadable: 1,
            }),
        }
    }

    async fn card(
        &self,
        computer: ComputerId,
        key: &PersonKey,
        _now: DateTime<Utc>,
    ) -> Result<PersonCard, ReadFailure> {
        self.asked
            .lock()
            .unwrap()
            .push((computer, PeopleQuery::Card(key.clone())));
        match self.failure {
            Some(failure) => Err(failure),
            None => Ok(PersonCard {
                as_of: as_of(),
                person: None,
            }),
        }
    }
}

/// Which flags are on for whom.
struct Rollout {
    /// `enable-teammate-people` for every viewer.
    people: bool,
    /// `enable-agent-teammates` for the agent's creator.
    teammates: bool,
}

const ON: Rollout = Rollout {
    people: true,
    teammates: true,
};

fn flags(rollout: &Rollout) -> FakeFeatureFlags {
    let mut flags = FakeFeatureFlags::default();
    for person in [CREATOR, TEAM_OWNER, ADMIN, MEMBER, STRANGER] {
        flags.set(
            user(person),
            Ok(FlagSnapshot::new([
                (
                    TEAMMATE_PEOPLE_FLAG.into(),
                    FlagValue::Boolean(rollout.people),
                ),
                (
                    AGENT_TEAMMATES_FLAG.into(),
                    FlagValue::Boolean(rollout.teammates),
                ),
            ])),
        );
    }
    flags
}

type Service = People<Managers, Teams, Computer, Reader, FakeFeatureFlags, FakeAgentCreators>;

fn service(
    manager: TeamAgentManager,
    computer: Option<ComputerState>,
    reader: Reader,
    rollout: &Rollout,
) -> Service {
    let mut creators = FakeAgentCreators::default();
    creators.set(user(AGENT), user(CREATOR));
    People::new(
        Managers(manager),
        Teams,
        Computer(computer),
        reader,
        Some(flags(rollout)),
        creators,
    )
}

fn managed() -> TeamAgentManager {
    TeamAgentManager::ManagedBy(user(CREATOR))
}

fn person(raw: &str) -> Viewer {
    Viewer::Person(user(raw))
}

#[tokio::test]
async fn the_agents_manager_reads_its_people_from_its_computer() {
    let people = service(
        managed(),
        Some(ComputerState::Ready),
        Reader::default(),
        &ON,
    );

    let list = people.list(person(CREATOR), &user(AGENT)).await.unwrap();
    assert_eq!(
        list,
        PeopleAnswer::Ready(PeopleList {
            as_of: as_of(),
            people: Vec::new(),
            unreadable: 1,
        })
    );

    let card = people
        .card(person(CREATOR), &user(AGENT), &key())
        .await
        .unwrap();
    assert_eq!(
        card,
        PersonAnswer::Ready(Box::new(PersonCard {
            as_of: as_of(),
            person: None,
        }))
    );
    assert_eq!(
        people.reader.asked(),
        [
            (COMPUTER, PeopleQuery::List),
            (COMPUTER, PeopleQuery::Card(key()))
        ]
    );
}

#[tokio::test]
async fn a_managed_agent_is_its_managers_alone() {
    for viewer in [TEAM_OWNER, ADMIN, MEMBER, STRANGER] {
        let people = service(
            managed(),
            Some(ComputerState::Ready),
            Reader::default(),
            &ON,
        );
        let refused = people.list(person(viewer), &user(AGENT)).await;
        assert!(
            matches!(refused, Err(PeopleError::NotFound)),
            "{viewer} read a managed agent's people"
        );
        assert!(people.reader.asked().is_empty());
    }
}

#[tokio::test]
async fn an_unmanaged_agent_is_its_team_owners() {
    let people = service(
        TeamAgentManager::Unmanaged,
        Some(ComputerState::Ready),
        Reader::default(),
        &ON,
    );
    assert!(matches!(
        people.list(person(TEAM_OWNER), &user(AGENT)).await,
        Ok(PeopleAnswer::Ready(_))
    ));

    // Its creator left the team: they no longer own it, nor does an admin.
    for viewer in [CREATOR, ADMIN, MEMBER, STRANGER] {
        assert!(
            matches!(
                people.list(person(viewer), &user(AGENT)).await,
                Err(PeopleError::NotFound)
            ),
            "{viewer} read an unmanaged agent's people"
        );
    }
}

#[tokio::test]
async fn an_account_that_is_no_teammate_is_not_found() {
    let people = service(
        TeamAgentManager::NotATeammate,
        Some(ComputerState::Ready),
        Reader::default(),
        &ON,
    );
    for viewer in [CREATOR, TEAM_OWNER] {
        assert!(matches!(
            people.list(person(viewer), &user(AGENT)).await,
            Err(PeopleError::NotFound)
        ));
    }
}

#[tokio::test]
async fn a_program_is_refused_even_for_the_owner() {
    let people = service(
        managed(),
        Some(ComputerState::Ready),
        Reader::default(),
        &ON,
    );
    assert!(matches!(
        people.list(Viewer::Program, &user(AGENT)).await,
        Err(PeopleError::NotFound)
    ));
    assert!(matches!(
        people.card(Viewer::Program, &user(AGENT), &key()).await,
        Err(PeopleError::NotFound)
    ));
    assert!(people.reader.asked().is_empty());
}

#[tokio::test]
async fn either_flag_off_refuses() {
    for rollout in [
        Rollout {
            people: false,
            teammates: true,
        },
        Rollout {
            people: true,
            teammates: false,
        },
    ] {
        let people = service(
            managed(),
            Some(ComputerState::Ready),
            Reader::default(),
            &rollout,
        );
        assert!(matches!(
            people.list(person(CREATOR), &user(AGENT)).await,
            Err(PeopleError::NotFound)
        ));
        assert!(people.reader.asked().is_empty());
    }

    // No flag provider at all, and a failed flag load, fail closed too.
    let mut creators = FakeAgentCreators::default();
    creators.set(user(AGENT), user(CREATOR));
    let without_flags: Service = People::new(
        Managers(managed()),
        Teams,
        Computer(Some(ComputerState::Ready)),
        Reader::default(),
        None,
        creators.clone(),
    );
    assert!(matches!(
        without_flags.list(person(CREATOR), &user(AGENT)).await,
        Err(PeopleError::NotFound)
    ));
    let mut failing = FakeFeatureFlags::default();
    failing.set(user(CREATOR), Err("posthog is down".to_owned()));
    let failed_load: Service = People::new(
        Managers(managed()),
        Teams,
        Computer(Some(ComputerState::Ready)),
        Reader::default(),
        Some(failing),
        creators,
    );
    assert!(matches!(
        failed_load.list(person(CREATOR), &user(AGENT)).await,
        Err(PeopleError::NotFound)
    ));
}

#[tokio::test]
async fn a_computer_that_is_not_up_is_never_read() {
    let cases = [
        (
            None,
            PeopleAnswer::Unavailable {
                reason: UnavailableReason::NoComputer,
            },
        ),
        (
            Some(ComputerState::Purchasing),
            PeopleAnswer::Unavailable {
                reason: UnavailableReason::NoComputer,
            },
        ),
        (
            Some(ComputerState::SettingUp),
            PeopleAnswer::Unavailable {
                reason: UnavailableReason::NoComputer,
            },
        ),
        (
            Some(ComputerState::Released),
            PeopleAnswer::Unavailable {
                reason: UnavailableReason::NoComputer,
            },
        ),
        // Hibernated, stopped, waking: asleep, and not woken.
        (Some(ComputerState::Paused), PeopleAnswer::Asleep),
        (
            Some(ComputerState::Unhealthy),
            PeopleAnswer::Unavailable {
                reason: UnavailableReason::AgentStopped,
            },
        ),
        (
            Some(ComputerState::Failed),
            PeopleAnswer::Unavailable {
                reason: UnavailableReason::AgentStopped,
            },
        ),
    ];
    for (state, expected) in cases {
        let people = service(managed(), state, Reader::default(), &ON);
        assert_eq!(
            people.list(person(CREATOR), &user(AGENT)).await.unwrap(),
            expected,
            "{state:?}"
        );
        assert!(people.reader.asked().is_empty(), "{state:?} was read");
    }
}

#[tokio::test]
async fn a_computer_waiting_on_its_agent_is_read() {
    let people = service(
        managed(),
        Some(ComputerState::AwaitingAgent),
        Reader::default(),
        &ON,
    );
    assert!(matches!(
        people.list(person(CREATOR), &user(AGENT)).await,
        Ok(PeopleAnswer::Ready(_))
    ));
}

#[tokio::test]
async fn a_read_that_fails_says_why() {
    let cases = [
        (ReadFailure::ComputerOff, PersonAnswer::Asleep),
        (
            ReadFailure::Outdated,
            PersonAnswer::Unavailable {
                reason: UnavailableReason::Outdated,
            },
        ),
        (
            ReadFailure::Unreachable,
            PersonAnswer::Unavailable {
                reason: UnavailableReason::Unreachable,
            },
        ),
    ];
    for (failure, expected) in cases {
        let people = service(
            managed(),
            Some(ComputerState::Ready),
            Reader::failing(failure),
            &ON,
        );
        assert_eq!(
            people
                .card(person(CREATOR), &user(AGENT), &key())
                .await
                .unwrap(),
            expected,
            "{failure:?}"
        );
    }
}

#[test]
fn a_person_key_is_sixteen_lowercase_hex_characters() {
    assert!(PersonKey::parse("0123456789abcdef").is_ok());
    for bad in [
        "",
        "0123456789abcde",
        "0123456789abcdef0",
        "0123456789ABCDEF",
        "0123456789abcdeg",
        "macro|a@example.",
    ] {
        assert!(PersonKey::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn answers_have_the_wire_shape() {
    let card = PersonAnswer::Ready(Box::new(PersonCard {
        as_of: as_of(),
        person: Some(PersonView {
            row: PersonRow {
                key: key(),
                user_id: "macro|fake@example.com".to_owned(),
                name: "Fake Person".to_owned(),
                feeling: Feeling {
                    like: 12,
                    trust: -3,
                    respect: 0,
                },
                stance: Stance::Warm,
                known: true,
                last_contact: Some(as_of()),
                forgotten: false,
            },
            first_met: None,
            interaction_count: Some(4),
            by_channel: None,
            forgotten_at: None,
            reflection: Some(Reflection {
                at: as_of(),
                text: "Reliable.".to_owned(),
            }),
            interactions: vec![Interaction {
                id: "e1".to_owned(),
                at: as_of(),
                channel: Some(Channel::Chat),
                summary: String::new(),
                act: "kept_word".to_owned(),
                importance: Importance::Major,
                private: true,
                moved: Feeling {
                    like: 1,
                    trust: 10,
                    respect: 3,
                },
            }],
            series: vec![FeelingPoint {
                at: as_of(),
                like: 12,
                trust: -3,
                respect: 0,
            }],
        }),
    }));
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "state": "ready",
            "asOf": "2026-12-04T10:00:00Z",
            "person": {
                "key": "0123456789abcdef",
                "userId": "macro|fake@example.com",
                "name": "Fake Person",
                "feeling": { "like": 12, "trust": -3, "respect": 0 },
                "stance": "warm",
                "known": true,
                "lastContact": "2026-12-04T10:00:00Z",
                "forgotten": false,
                "firstMet": null,
                "interactionCount": 4,
                "byChannel": null,
                "forgottenAt": null,
                "reflection": { "at": "2026-12-04T10:00:00Z", "text": "Reliable." },
                "interactions": [{
                    "id": "e1",
                    "at": "2026-12-04T10:00:00Z",
                    "channel": "chat",
                    "summary": "",
                    "act": "kept_word",
                    "importance": 3,
                    "private": true,
                    "moved": { "like": 1, "trust": 10, "respect": 3 }
                }],
                "series": [{ "at": "2026-12-04T10:00:00Z", "like": 12, "trust": -3, "respect": 0 }]
            }
        })
    );
    assert_eq!(serde_json::from_value::<PersonAnswer>(wire).unwrap(), card);

    assert_eq!(
        serde_json::to_value(PeopleAnswer::Asleep).unwrap(),
        serde_json::json!({ "state": "asleep" })
    );
    assert_eq!(
        serde_json::to_value(PeopleAnswer::Unavailable {
            reason: UnavailableReason::NoComputer
        })
        .unwrap(),
        serde_json::json!({ "state": "unavailable", "reason": "noComputer" })
    );
    assert_eq!(
        serde_json::to_value(PeopleAnswer::Ready(PeopleList {
            as_of: as_of(),
            people: Vec::new(),
            unreadable: 2,
        }))
        .unwrap(),
        serde_json::json!({ "state": "ready", "asOf": "2026-12-04T10:00:00Z", "people": [], "unreadable": 2 })
    );
}

#[test]
fn a_person_key_that_is_malformed_does_not_parse_from_the_wire() {
    assert!(serde_json::from_value::<PersonKey>(serde_json::json!("ABC")).is_err());
}
