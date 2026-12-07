use macro_rpc::convert::ConversionError;
use pretty_assertions::assert_eq;
use uuid::Uuid;

use crate::api::{
    AgentRepo, MacroUserIdStr, Owner, PersonaSeed, ProfileChange, PurgeOutcome, RepoToken,
};
use crate::generated as proto;

const AGENT: &str = "macro|agent@example.com";
const TEAM: &str = "0195f1a2-0000-7000-8000-000000000001";
const BOT: &str = "bot|0195f1a2-0000-7000-8000-000000000003";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

fn repo() -> AgentRepo {
    AgentRepo {
        agent_user_id: user(AGENT),
        team_id: TEAM.parse().unwrap(),
    }
}

fn seed() -> PersonaSeed {
    PersonaSeed {
        creator_id: Some(user("macro|admin@example.com")),
        name: "Ada".to_owned(),
        job_description: "Triage the inbox".to_owned(),
        personality: "Brief".to_owned(),
        voice: Some("aura-2-thalia-en".to_owned()),
    }
}

fn field(error: ConversionError) -> &'static str {
    match error {
        ConversionError::Missing { field } | ConversionError::Invalid { field, .. } => field,
    }
}

#[test]
fn a_create_request_round_trips() {
    let wire = super::create_repo_request(repo(), seed());
    let (back_repo, back_seed): (AgentRepo, PersonaSeed) = wire.try_into().unwrap();
    assert_eq!((back_repo, back_seed), (repo(), seed()));

    let bare = PersonaSeed {
        creator_id: None,
        voice: None,
        ..seed()
    };
    let wire = super::create_repo_request(repo(), bare.clone());
    let (_, back): (AgentRepo, PersonaSeed) = wire.try_into().unwrap();
    assert_eq!(back, bare);
}

#[test]
fn a_create_request_without_a_seed_or_with_a_bad_id_is_refused() {
    let valid = super::create_repo_request(repo(), seed());
    let cases = [
        (
            proto::CreateRepoRequest {
                seed: None,
                ..valid.clone()
            },
            "seed",
        ),
        (
            proto::CreateRepoRequest {
                agent_user_id: "agent@example.com".to_owned(),
                ..valid.clone()
            },
            "agent_user_id",
        ),
        (
            proto::CreateRepoRequest {
                team_id: "team".to_owned(),
                ..valid.clone()
            },
            "team_id",
        ),
        (
            proto::CreateRepoRequest {
                seed: Some(proto::PersonaSeed {
                    creator_id: Some("not a user".to_owned()),
                    ..valid.seed.clone().unwrap()
                }),
                ..valid
            },
            "creator_id",
        ),
    ];
    for (request, expected) in cases {
        let refused: Result<(AgentRepo, PersonaSeed), _> = request.try_into();
        assert_eq!(field(refused.unwrap_err()), expected);
    }
}

#[test]
fn an_ensure_request_round_trips_and_needs_its_token() {
    let token = RepoToken::new(format!("mrt_{}", "a".repeat(64))).unwrap();
    let wire = super::ensure_repo_request(repo(), seed(), &token);
    let (back_repo, back_seed, back_token): (AgentRepo, PersonaSeed, RepoToken) =
        wire.clone().try_into().unwrap();
    assert_eq!((back_repo, back_seed, back_token), (repo(), seed(), token));

    let refused: Result<(AgentRepo, PersonaSeed, RepoToken), _> = proto::EnsureRepoRequest {
        token: String::new(),
        ..wire
    }
    .try_into();
    assert_eq!(field(refused.unwrap_err()), "token");
}

#[test]
fn a_repo_token_never_shows_in_debug() {
    let token = RepoToken::new("mrt_secret").unwrap();
    assert_eq!(format!("{token:?}"), "RepoToken(redacted)");
}

#[test]
fn a_profile_change_round_trips_and_must_change_something() {
    for change in [
        ProfileChange {
            name: Some("Ada".to_owned()),
            job_description: None,
        },
        ProfileChange {
            name: None,
            job_description: Some(String::new()),
        },
    ] {
        let wire = super::set_profile_request(repo(), change.clone());
        let (back_repo, back_change): (AgentRepo, ProfileChange) = wire.try_into().unwrap();
        assert_eq!((back_repo, back_change), (repo(), change));
    }

    let empty = super::set_profile_request(repo(), ProfileChange::default());
    let refused: Result<(AgentRepo, ProfileChange), _> = empty.try_into();
    assert_eq!(field(refused.unwrap_err()), "name");
}

#[test]
fn every_kind_of_owner_round_trips() {
    for owner in [
        Owner::User(user(AGENT)),
        Owner::from_principal_str(BOT).unwrap(),
        Owner::Team(TEAM.parse().unwrap()),
    ] {
        let id = Uuid::now_v7();
        let (back_id, back_owner): (Uuid, Owner) = super::purge_owned_request(id, owner.clone())
            .try_into()
            .unwrap();
        assert_eq!((back_id, back_owner), (id, owner));
    }
}

#[test]
fn an_owner_that_is_missing_or_not_of_its_kind_is_refused() {
    use proto::owner::Kind;
    let id = Uuid::now_v7().to_string();
    for owner in [
        None,
        Some(proto::Owner { kind: None }),
        Some(proto::Owner {
            kind: Some(Kind::User(BOT.to_owned())),
        }),
        Some(proto::Owner {
            kind: Some(Kind::Bot(AGENT.to_owned())),
        }),
        Some(proto::Owner {
            kind: Some(Kind::Team("bot|team".to_owned())),
        }),
    ] {
        let refused: Result<(Uuid, Owner), _> = proto::PurgeOwnedRequest {
            id: id.clone(),
            owner,
        }
        .try_into();
        assert_eq!(field(refused.unwrap_err()), "owner");
    }
}

#[test]
fn a_purge_outcome_round_trips_and_unspecified_is_missing() {
    for outcome in [PurgeOutcome::Purged, PurgeOutcome::OwnedElsewhere] {
        let back: PurgeOutcome = proto::PurgeOwnedResponse::from(outcome).try_into().unwrap();
        assert_eq!(back, outcome);
    }
    for value in [0, 7] {
        let refused: Result<PurgeOutcome, _> =
            proto::PurgeOwnedResponse { outcome: value }.try_into();
        assert_eq!(field(refused.unwrap_err()), "outcome");
    }
}
