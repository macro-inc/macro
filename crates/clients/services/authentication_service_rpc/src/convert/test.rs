use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use macro_user_id::cowlike::CowLike;
use pretty_assertions::assert_eq;
use uuid::Uuid;

use super::*;
use crate::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubAccessToken, GithubLink, GoogleAccessToken, InboxGrantRelocation, LinkedEmail,
    MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding, ReleasedMicrosoftGrant,
    SubscriptionPeriod, SubscriptionScope,
};
use crate::generated as proto;

#[test]
fn microsoft_grant_binding_round_trips_and_refuses_bad_uuid() {
    let binding = MicrosoftGrantBinding {
        link_id: Uuid::from_u128(1),
        generation: 3,
        sync_generation: 7,
    };
    let wire: proto::MicrosoftGrantBinding = binding.into();
    assert_eq!(MicrosoftGrantBinding::try_from(wire).unwrap(), binding);

    let err = MicrosoftGrantBinding::try_from(proto::MicrosoftGrantBinding {
        link_id: "not-a-uuid".to_owned(),
        generation: 1,
        sync_generation: 1,
    })
    .unwrap_err();
    assert!(err.to_string().contains("link_id"), "{err}");

    let missing = super::binding(None).unwrap_err();
    assert!(missing.to_string().contains("binding"), "{missing}");
}

#[test]
fn microsoft_access_token_round_trips_and_refuses_empty_or_missing() {
    for cached in [Some(true), Some(false), None] {
        let token = MicrosoftAccessToken {
            access_token: "tok".to_owned(),
            scopes: vec!["Mail.Read".to_owned()],
            cached,
        };
        let wire: proto::MicrosoftAccessToken = token.clone().into();
        assert_eq!(MicrosoftAccessToken::try_from(wire).unwrap(), token);
    }

    let empty = MicrosoftAccessToken::try_from(proto::MicrosoftAccessToken {
        access_token: String::new(),
        scopes: Vec::new(),
        cached: None,
    })
    .unwrap_err();
    assert!(empty.to_string().contains("token.access_token"), "{empty}");

    let missing = microsoft_token(None).unwrap_err();
    assert!(missing.to_string().contains("token"), "{missing}");
}

#[test]
fn google_access_token_round_trips_and_refuses_empty() {
    let token = GoogleAccessToken {
        access_token: "ya29.test".to_owned(),
    };
    let wire: proto::GetGoogleAccessTokenResponse = token.into();
    let decoded = GoogleAccessToken::try_from(wire).unwrap();
    assert_eq!(decoded.access_token, "ya29.test");

    let err = GoogleAccessToken::try_from(proto::GetGoogleAccessTokenResponse {
        access_token: String::new(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("access_token"), "{err}");
}

#[test]
fn github_link_round_trips_and_refuses_malformed() {
    let id = Uuid::from_u128(42);
    let linked = GithubLink::Linked {
        link_id: id,
        token: GithubAccessToken {
            access_token: "gho_abc".to_owned(),
        },
    };
    let wire: proto::GetGithubLinkResponse = linked.into();
    match GithubLink::try_from(wire).unwrap() {
        GithubLink::Linked { link_id, token } => {
            assert_eq!(link_id, id);
            assert_eq!(token.access_token, "gho_abc");
        }
        other => panic!("unexpected {other:?}"),
    }

    let reauth = GithubLink::ReauthenticationRequired { link_id: id };
    let wire: proto::GetGithubLinkResponse = reauth.into();
    match GithubLink::try_from(wire).unwrap() {
        GithubLink::ReauthenticationRequired { link_id } => assert_eq!(link_id, id),
        other => panic!("unexpected {other:?}"),
    }

    let not_linked: proto::GetGithubLinkResponse = GithubLink::NotLinked.into();
    assert!(matches!(
        GithubLink::try_from(not_linked).unwrap(),
        GithubLink::NotLinked
    ));

    // Missing oneof.
    let err = GithubLink::try_from(proto::GetGithubLinkResponse {
        link: None,
        link_id: String::new(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("link"), "{err}");

    // Bad link_id with AccessToken.
    let err = GithubLink::try_from(proto::GetGithubLinkResponse {
        link: Some(proto::get_github_link_response::Link::AccessToken(
            "gho_abc".to_owned(),
        )),
        link_id: "bad".to_owned(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("link_id"), "{err}");

    // Empty token with AccessToken.
    let err = GithubLink::try_from(proto::GetGithubLinkResponse {
        link: Some(proto::get_github_link_response::Link::AccessToken(
            String::new(),
        )),
        link_id: id.to_string(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("access_token"), "{err}");

    // Bad link_id with ReauthenticationRequired.
    let err = GithubLink::try_from(proto::GetGithubLinkResponse {
        link: Some(
            proto::get_github_link_response::Link::ReauthenticationRequired(
                proto::ReauthenticationRequired {},
            ),
        ),
        link_id: String::new(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("link_id"), "{err}");
}

#[test]
fn completed_microsoft_grant_round_trips_and_refuses_bad_uuids() {
    let grant = CompletedMicrosoftGrant {
        calendar_requested: true,
        grant_id: Uuid::from_u128(10),
        generation: 2,
        owner: Uuid::from_u128(20),
        email: "user@example.com".to_owned(),
        tenant_id: "tenant".to_owned(),
        mailbox_id: "mailbox".to_owned(),
        scopes: vec!["Mail.Read".to_owned()],
    };
    let wire: proto::CompletedMicrosoftGrant = grant.clone().into();
    assert_eq!(CompletedMicrosoftGrant::try_from(wire).unwrap(), grant);

    let mut bad_grant = proto::CompletedMicrosoftGrant::from(grant.clone());
    bad_grant.grant_id = "bad".to_owned();
    assert!(
        CompletedMicrosoftGrant::try_from(bad_grant)
            .unwrap_err()
            .to_string()
            .contains("grant.grant_id")
    );

    let mut bad_owner = proto::CompletedMicrosoftGrant::from(grant);
    bad_owner.owner = "bad".to_owned();
    assert!(
        CompletedMicrosoftGrant::try_from(bad_owner)
            .unwrap_err()
            .to_string()
            .contains("grant.owner")
    );
}

#[test]
fn released_microsoft_grant_round_trips_and_refuses_bad_fields() {
    let grant = ReleasedMicrosoftGrant {
        grant_id: Uuid::from_u128(33),
        generation: 5,
        owner: "owner-1".to_owned(),
    };
    let wire: proto::RevokeMicrosoftGrantRequest = grant.clone().into();
    assert_eq!(ReleasedMicrosoftGrant::try_from(wire).unwrap(), grant);

    let err = ReleasedMicrosoftGrant::try_from(proto::RevokeMicrosoftGrantRequest {
        grant_id: Uuid::from_u128(33).to_string(),
        generation: 5,
        owner: String::new(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("owner"), "{err}");

    let err = ReleasedMicrosoftGrant::try_from(proto::RevokeMicrosoftGrantRequest {
        grant_id: "bad".to_owned(),
        generation: 5,
        owner: "owner-1".to_owned(),
    })
    .unwrap_err();
    assert!(err.to_string().contains("grant_id"), "{err}");
}

#[test]
fn inbox_grant_relocation_round_trips_and_refuses_empty_fields() {
    let relocation = InboxGrantRelocation {
        email: LinkedEmail::try_new("team@example.com").unwrap(),
        owner_fusionauth_user_id: FusionAuthUserId::try_new("fa-owner").unwrap(),
        desired_user_id: Some(FusionAuthUserId::try_new("fa-shared").unwrap()),
    };
    let wire: proto::RelocateInboxGrantRequest = relocation.clone().into();
    assert_eq!(InboxGrantRelocation::try_from(wire).unwrap(), relocation);

    let err = InboxGrantRelocation::try_from(proto::RelocateInboxGrantRequest {
        email: String::new(),
        owner_fusionauth_user_id: "fa-owner".to_owned(),
        desired_user_id: None,
    })
    .unwrap_err();
    assert!(err.to_string().contains("email"), "{err}");

    let err = InboxGrantRelocation::try_from(proto::RelocateInboxGrantRequest {
        email: "team@example.com".to_owned(),
        owner_fusionauth_user_id: "fa-owner".to_owned(),
        desired_user_id: Some(String::new()),
    })
    .unwrap_err();
    assert!(err.to_string().contains("desired_user_id"), "{err}");
}

#[test]
fn subscription_period_and_scope_round_trip_and_refuse_malformed() {
    assert_eq!(scope(None).unwrap(), SubscriptionScope::Personal);
    let team_id = Uuid::from_u128(99);
    assert_eq!(
        scope(Some(&team_id.to_string())).unwrap(),
        SubscriptionScope::Team { team_id }
    );
    assert!(
        scope(Some("not-a-uuid"))
            .unwrap_err()
            .to_string()
            .contains("team_id")
    );

    let period = SubscriptionPeriod {
        start: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
        end: Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap(),
    };
    let wire: proto::SubscriptionPeriod = period.into();
    assert_eq!(SubscriptionPeriod::try_from(wire).unwrap(), period);

    let err = SubscriptionPeriod::try_from(proto::SubscriptionPeriod {
        start: None,
        end: Some(timestamp(period.end)),
    })
    .unwrap_err();
    assert!(err.to_string().contains("period.start"), "{err}");
}

#[test]
fn team_agent_messages_round_trip_and_refuse_malformed() {
    let team_id = Uuid::from_u128(7);
    let agent = MacroUserIdStr::parse_from_str("macro|agent@example.com")
        .unwrap()
        .into_owned();
    let (decoded_team, decoded_agent) = removal_request(proto::FinishAgentRemovalRequest {
        team_id: team_id.to_string(),
        agent_user_id: agent.as_ref().to_owned(),
    })
    .unwrap();
    assert_eq!(decoded_team, team_id);
    assert_eq!(decoded_agent, agent);

    assert!(
        removal_request(proto::FinishAgentRemovalRequest {
            team_id: "bad".to_owned(),
            agent_user_id: agent.as_ref().to_owned(),
        })
        .unwrap_err()
        .to_string()
        .contains("team_id")
    );
    assert!(
        removal_request(proto::FinishAgentRemovalRequest {
            team_id: team_id.to_string(),
            agent_user_id: String::new(),
        })
        .unwrap_err()
        .to_string()
        .contains("agent_user_id")
    );

    let computer = ComputerId::new_from_uuid(Uuid::from_u128(8));
    let generation = EnrollmentGeneration::new(4);
    let wire: proto::AgentEnrollmentRequest = (computer, generation).into();
    let decoded: (ComputerId, EnrollmentGeneration) = wire.try_into().unwrap();
    assert_eq!(decoded, (computer, generation));

    let missing_gen: Result<(ComputerId, EnrollmentGeneration), _> =
        proto::AgentEnrollmentRequest {
            computer_id: computer.to_string(),
            generation: None,
        }
        .try_into();
    assert!(missing_gen.unwrap_err().to_string().contains("generation"));

    let mut env = BTreeMap::new();
    env.insert("MACRO_API_KEY".to_owned(), "secret-token".to_owned());
    let enrollment = AgentEnrollment::new(agent.clone(), env.clone());
    let wire: proto::AgentEnrollment = enrollment.into();
    let decoded = AgentEnrollment::try_from(wire).unwrap();
    assert_eq!(decoded.agent_user_id, agent);
    assert_eq!(decoded.environment(), &env);

    let bad = AgentEnrollment::try_from(proto::AgentEnrollment {
        agent_user_id: String::new(),
        environment: [("K".to_owned(), "secret".to_owned())]
            .into_iter()
            .collect(),
    })
    .unwrap_err();
    assert!(bad.to_string().contains("agent_user_id"), "{bad}");
}
