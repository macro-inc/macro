use macro_rpc::convert::ConversionError;
use pretty_assertions::assert_eq;

use super::{binding, macro_user_id, microsoft_token, scope, team_id};
use crate::api::{
    CompletedMicrosoftGrant, FusionAuthUserId, GithubAccessToken, GithubLink, GoogleAccessToken,
    InboxGrantRelocation, LinkedEmail, MicrosoftAccessToken, MicrosoftGrantBinding,
    ReleasedMicrosoftGrant, SubscriptionPeriod, SubscriptionScope,
};
use crate::generated as proto;

const LINK: &str = "0195f1a2-0000-7000-8000-000000000001";
const OWNER: &str = "0195f1a2-0000-7000-8000-000000000002";

fn invalid(field: &'static str) -> impl Fn(&ConversionError) -> bool {
    move |error| matches!(error, ConversionError::Invalid { field: named, .. } if *named == field)
}

#[test]
fn a_microsoft_binding_round_trips_and_refuses_a_bad_link_id() {
    let domain = MicrosoftGrantBinding {
        link_id: LINK.parse().unwrap(),
        generation: 4,
        sync_generation: 9,
    };
    assert_eq!(binding(Some(domain.into())).unwrap(), domain);
    assert_eq!(
        binding(None).unwrap_err(),
        ConversionError::Missing { field: "binding" }
    );
    let bad = proto::MicrosoftGrantBinding {
        link_id: "not-a-uuid".to_owned(),
        ..domain.into()
    };
    assert!(invalid("link_id")(&binding(Some(bad)).unwrap_err()));
}

#[test]
fn a_microsoft_token_round_trips_and_refuses_an_empty_one() {
    let token = MicrosoftAccessToken {
        access_token: "token".to_owned(),
        scopes: vec!["Mail.Read".to_owned()],
        cached: Some(true),
    };
    let back = microsoft_token(Some(token.clone().into())).unwrap();
    assert!(back == token);
    let empty = proto::MicrosoftAccessToken {
        access_token: String::new(),
        ..token.into()
    };
    assert!(invalid("token.access_token")(
        &microsoft_token(Some(empty)).unwrap_err()
    ));
}

#[test]
fn a_google_token_round_trips_and_refuses_an_empty_one() {
    let answer = proto::GetGoogleAccessTokenResponse::from(GoogleAccessToken {
        access_token: "token".to_owned(),
    });
    let back = GoogleAccessToken::try_from(answer).unwrap();
    assert_eq!(back.access_token, "token");
    let empty = proto::GetGoogleAccessTokenResponse::default();
    assert!(invalid("access_token")(
        &GoogleAccessToken::try_from(empty).unwrap_err()
    ));
}

#[test]
fn every_github_link_state_round_trips_and_an_absent_one_is_refused() {
    let link_id: uuid::Uuid = LINK.parse().unwrap();
    let linked = GithubLink::try_from(proto::GetGithubLinkResponse::from(GithubLink::Linked {
        link_id,
        token: GithubAccessToken {
            access_token: "gho".to_owned(),
        },
    }))
    .unwrap();
    assert!(matches!(
        linked,
        GithubLink::Linked { link_id: id, token } if id == link_id && token.access_token == "gho"
    ));
    assert!(matches!(
        GithubLink::try_from(proto::GetGithubLinkResponse::from(
            GithubLink::ReauthenticationRequired { link_id }
        ))
        .unwrap(),
        GithubLink::ReauthenticationRequired { link_id: id } if id == link_id
    ));
    assert!(matches!(
        GithubLink::try_from(proto::GetGithubLinkResponse::from(GithubLink::NotLinked)).unwrap(),
        GithubLink::NotLinked
    ));
    assert_eq!(
        GithubLink::try_from(proto::GetGithubLinkResponse::default()).unwrap_err(),
        ConversionError::Missing { field: "link" }
    );
    let without_id = proto::GetGithubLinkResponse {
        link: Some(proto::get_github_link_response::Link::AccessToken(
            "gho".to_owned(),
        )),
        link_id: String::new(),
    };
    assert!(invalid("link_id")(
        &GithubLink::try_from(without_id).unwrap_err()
    ));
}

#[test]
fn a_github_link_never_prints_its_token() {
    let link = GithubLink::Linked {
        link_id: LINK.parse().unwrap(),
        token: GithubAccessToken {
            access_token: "gho_secret".to_owned(),
        },
    };

    let printed = format!("{link:?}");

    assert!(!printed.contains("gho_secret"));
    assert!(!printed.contains("access_token"));
    assert!(printed.contains(LINK), "{printed}");
}

#[test]
fn a_completed_grant_round_trips_and_refuses_a_bad_owner() {
    let grant = CompletedMicrosoftGrant {
        calendar_requested: true,
        grant_id: LINK.parse().unwrap(),
        generation: 2,
        owner: OWNER.parse().unwrap(),
        email: "ada@example.com".to_owned(),
        tenant_id: "tenant".to_owned(),
        mailbox_id: "mailbox".to_owned(),
        scopes: vec!["Mail.Read".to_owned()],
    };
    assert_eq!(
        CompletedMicrosoftGrant::try_from(proto::CompletedMicrosoftGrant::from(grant.clone()))
            .unwrap(),
        grant
    );
    let bad = proto::CompletedMicrosoftGrant {
        owner: String::new(),
        ..grant.into()
    };
    assert!(invalid("grant.owner")(
        &CompletedMicrosoftGrant::try_from(bad).unwrap_err()
    ));
}

#[test]
fn a_released_grant_round_trips_and_refuses_an_empty_owner() {
    let grant = ReleasedMicrosoftGrant {
        grant_id: LINK.parse().unwrap(),
        generation: 7,
        owner: "macro|ada@example.com".to_owned(),
    };
    assert_eq!(
        ReleasedMicrosoftGrant::try_from(proto::RevokeMicrosoftGrantRequest::from(grant.clone()))
            .unwrap(),
        grant
    );
    let bad = proto::RevokeMicrosoftGrantRequest {
        owner: String::new(),
        ..grant.into()
    };
    assert!(invalid("owner")(
        &ReleasedMicrosoftGrant::try_from(bad).unwrap_err()
    ));
}

#[test]
fn a_relocation_round_trips_and_refuses_an_empty_desired_user() {
    let relocation = InboxGrantRelocation {
        email: LinkedEmail::try_new("team@example.com").unwrap(),
        owner_fusionauth_user_id: FusionAuthUserId::try_new("owner").unwrap(),
        desired_user_id: Some(FusionAuthUserId::try_new("minted").unwrap()),
    };
    assert_eq!(
        InboxGrantRelocation::try_from(proto::RelocateInboxGrantRequest::from(relocation.clone()))
            .unwrap(),
        relocation
    );
    let bad = proto::RelocateInboxGrantRequest {
        desired_user_id: Some(String::new()),
        ..relocation.into()
    };
    assert!(invalid("desired_user_id")(
        &InboxGrantRelocation::try_from(bad).unwrap_err()
    ));
}

#[test]
fn a_scope_round_trips_and_refuses_a_bad_team() {
    let team = SubscriptionScope::Team {
        team_id: OWNER.parse().unwrap(),
    };
    assert_eq!(scope(team_id(team).as_deref()).unwrap(), team);
    assert_eq!(
        scope(team_id(SubscriptionScope::Personal).as_deref()).unwrap(),
        SubscriptionScope::Personal
    );
    assert!(invalid("team_id")(&scope(Some("team")).unwrap_err()));
}

#[test]
fn a_period_round_trips_and_refuses_a_missing_end() {
    let period = SubscriptionPeriod {
        start: "2026-11-01T00:00:00Z".parse().unwrap(),
        end: "2026-12-01T00:00:00.5Z".parse().unwrap(),
    };
    assert_eq!(
        SubscriptionPeriod::try_from(proto::SubscriptionPeriod::from(period)).unwrap(),
        period
    );
    let bad = proto::SubscriptionPeriod {
        end: None,
        ..period.into()
    };
    assert_eq!(
        SubscriptionPeriod::try_from(bad).unwrap_err(),
        ConversionError::Missing {
            field: "period.end"
        }
    );
}

#[test]
fn a_macro_user_id_is_read_lowercased_and_garbage_is_refused() {
    let user = macro_user_id("macro|Ada@Example.com", "user_id").unwrap();
    assert_eq!(user.as_ref(), "macro|ada@example.com");
    assert!(invalid("user_id")(
        &macro_user_id("ada", "user_id").unwrap_err()
    ));
}
