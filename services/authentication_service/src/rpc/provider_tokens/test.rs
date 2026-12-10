use authentication_service_rpc::api::{
    FusionAuthUserId, GithubLink, LinkedEmail, MicrosoftGrantBinding,
};
use authentication_service_rpc::{ErrorCode, ProviderTokens};
use fusionauth::error::{FusionAuthClientError, GenericErrorResponse, GrantBlockReason};
use serde_json::json;
use upstream_error::{UpstreamError, UpstreamFailure};
use uuid::Uuid;
use wiremock::matchers::{body_partial_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::rpc::fakes::{
    self, BROKEN_USER, GITHUB_DOWN_USER, GITHUB_LINK, LINKED_USER, STALE_USER, user,
};
use crate::rpc::fusionauth_fixture;

const USER: &str = "fusionauth-user";

fn fusionauth_user(id: &str) -> FusionAuthUserId {
    FusionAuthUserId::try_new(id).unwrap()
}

fn email(address: &str) -> LinkedEmail {
    LinkedEmail::try_new(address).unwrap()
}

fn code<Value: std::fmt::Debug>(result: Result<Value, ErrorResponse>) -> ErrorCode {
    result.unwrap_err().code
}

/// Removing an account's own inbox keeps its Google sign-in link without a
/// grant; that link has no inbox token to mint.
#[tokio::test]
async fn a_sign_in_link_without_a_grant_is_no_grant() {
    let server = MockServer::start().await;
    fusionauth_fixture::with_gmail_provider(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", USER))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviderLinks": [{
                "displayName": "own@example.com",
                "identityProviderId": "gmail-idp", "identityProviderName": GMAIL_IDP_NAME,
                "identityProviderType": "OpenIDConnect",
                "identityProviderUserId": "own-google-identity",
                "insertInstant": 0, "lastLoginInstant": 0,
                "tenantId": "tenant", "userId": USER, "token": ""
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(400))
        .expect(0)
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let result = rpc
        .google_access_token(fusionauth_user(USER), email("own@example.com"))
        .await;

    assert_eq!(code(result), ErrorCode::NotFound);
}

#[tokio::test]
async fn token_lookup_ignores_email_case_without_selecting_a_different_inbox() {
    let server = MockServer::start().await;
    fusionauth_fixture::with_gmail_provider(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", USER))
        .and(query_param("identityProviderId", "gmail-idp"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviderLinks": [{
                "displayName": "another@example.com",
                "identityProviderId": "gmail-idp", "identityProviderName": GMAIL_IDP_NAME,
                "identityProviderType": "OpenIDConnect",
                "identityProviderUserId": "another-google-identity",
                "insertInstant": 0, "lastLoginInstant": 0,
                "tenantId": "tenant", "userId": USER, "token": "another-grant"
            }, {
                "displayName": "Inbox@Example.com",
                "identityProviderId": "gmail-idp", "identityProviderName": GMAIL_IDP_NAME,
                "identityProviderType": "OpenIDConnect",
                "identityProviderUserId": "matching-google-identity",
                "insertInstant": 0, "lastLoginInstant": 0,
                "tenantId": "tenant", "userId": USER, "token": "matching-grant"
            }]
        })))
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_partial_json(
            json!({"refresh_token": "matching-grant"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "matching-access-token", "expires_in": 3600,
            "scope": "https://www.googleapis.com/auth/gmail.modify",
            "token_type": "Bearer", "id_token": "id-token"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let token = rpc
        .google_access_token(fusionauth_user(USER), email("inbox@example.com"))
        .await
        .expect("the matching inbox should yield a token regardless of case");
    assert_eq!(token.access_token, "matching-access-token");

    let refused = rpc
        .google_access_token(fusionauth_user(USER), email("inbox+other@example.com"))
        .await;
    assert_eq!(
        code(refused),
        ErrorCode::NotFound,
        "case folding must not strip aliases or choose another inbox"
    );
}

#[tokio::test]
async fn a_deleted_user_has_no_google_grant() {
    let (_server, auth_client) = fusionauth_fixture::without_user("deleted-user").await;
    let (rpc, _) = fakes::rpc(auth_client, true);

    let result = rpc
        .google_access_token(fusionauth_user("deleted-user"), email("inbox@example.com"))
        .await;

    assert_eq!(code(result), ErrorCode::NotFound);
}

#[tokio::test]
async fn a_deployment_without_a_gmail_provider_has_no_google_grant() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviders": [], "total": 0
        })))
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let result = rpc
        .google_access_token(fusionauth_user(USER), email("inbox@example.com"))
        .await;

    assert_eq!(code(result), ErrorCode::NotFound);
}

fn google_outage() -> FusionAuthClientError {
    FusionAuthClientError::Upstream {
        service: "Google",
        failure: UpstreamFailure::Unavailable,
    }
}

fn sign_in_outage() -> FusionAuthClientError {
    FusionAuthClientError::Upstream {
        service: "The sign-in service",
        failure: UpstreamFailure::Unavailable,
    }
}

fn generic() -> FusionAuthClientError {
    FusionAuthClientError::Generic(GenericErrorResponse {
        message: "boom".into(),
    })
}

fn rpc_code(error: GoogleTokenError) -> ErrorCode {
    ErrorResponse::from(error).code
}

#[test]
fn a_google_outage_during_refresh_is_unavailable() {
    let error = refresh_error(google_outage(), USER);

    assert!(matches!(
        &error,
        GoogleTokenError::Upstream(UpstreamError {
            service: "Google",
            ..
        })
    ));
    assert_eq!(rpc_code(error), ErrorCode::Unavailable);
}

#[test]
fn a_revoked_grant_during_refresh_is_still_forbidden() {
    let error = refresh_error(FusionAuthClientError::InvalidGrant, USER);

    assert_eq!(rpc_code(error), ErrorCode::Forbidden);
}

#[test]
fn a_grant_blocked_by_the_users_organization_is_forbidden() {
    let error = FusionAuthClientError::GrantBlocked {
        reason: GrantBlockReason::AccessNotConfigured,
    };

    assert_eq!(rpc_code(refresh_error(error, USER)), ErrorCode::Forbidden);
}

#[test]
fn an_unknown_refresh_failure_is_still_internal() {
    assert_eq!(
        rpc_code(refresh_error(generic(), USER)),
        ErrorCode::Internal
    );
}

#[test]
fn a_sign_in_outage_while_fetching_links_is_unavailable() {
    assert_eq!(
        rpc_code(links_error(sign_in_outage(), USER)),
        ErrorCode::Unavailable
    );
}

#[test]
fn a_sign_in_outage_while_finding_the_provider_is_unavailable() {
    assert_eq!(
        rpc_code(provider_lookup_error(sign_in_outage())),
        ErrorCode::Unavailable
    );
}

#[test]
fn a_missing_provider_has_no_grant() {
    assert_eq!(
        rpc_code(provider_lookup_error(
            FusionAuthClientError::NoIdentityProviderFound
        )),
        ErrorCode::NotFound
    );
}

fn binding(generation: i64) -> MicrosoftGrantBinding {
    MicrosoftGrantBinding {
        link_id: Uuid::now_v7(),
        generation,
        sync_generation: 5,
    }
}

#[tokio::test]
async fn a_microsoft_token_carries_its_scopes_and_whether_it_was_cached() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    let cached = rpc.microsoft_access_token(binding(3), false).await.unwrap();
    let refreshed = rpc.microsoft_access_token(binding(3), true).await.unwrap();
    let disconnect = rpc.microsoft_disconnect_token(binding(3)).await.unwrap();

    assert_eq!(
        (cached.access_token.as_str(), cached.scopes, cached.cached),
        ("eyJ0", vec!["Mail.ReadWrite".to_owned()], Some(true))
    );
    assert_eq!(refreshed.cached, Some(false));
    assert_eq!(
        (disconnect.access_token.as_str(), disconnect.cached),
        ("eyJ0", None)
    );
}

#[tokio::test]
async fn a_gone_or_underpermitted_microsoft_grant_needs_reauthorization() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    for generation in [0, 1] {
        assert_eq!(
            code(rpc.microsoft_access_token(binding(generation), false).await),
            ErrorCode::ReauthorizationRequired
        );
        assert_eq!(
            code(rpc.microsoft_disconnect_token(binding(generation)).await),
            ErrorCode::ReauthorizationRequired
        );
    }
}

#[tokio::test]
async fn any_other_microsoft_failure_is_unavailable() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    assert_eq!(
        code(rpc.microsoft_access_token(binding(2), false).await),
        ErrorCode::Unavailable
    );
    assert_eq!(
        code(rpc.microsoft_disconnect_token(binding(2)).await),
        ErrorCode::Unavailable
    );
}

#[tokio::test]
async fn microsoft_tokens_are_not_found_where_outlook_is_not_configured() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), false);

    assert_eq!(
        code(rpc.microsoft_access_token(binding(3), false).await),
        ErrorCode::NotFound
    );
    assert_eq!(
        code(rpc.microsoft_disconnect_token(binding(3)).await),
        ErrorCode::NotFound
    );
}

#[tokio::test]
async fn the_github_link_says_whether_the_user_is_linked() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    assert!(matches!(
        rpc.github_link(user(LINKED_USER)).await.unwrap(),
        GithubLink::Linked { link_id, token }
            if link_id == GITHUB_LINK && token.access_token == "gho"
    ));
    assert!(matches!(
        rpc.github_link(user(STALE_USER)).await.unwrap(),
        GithubLink::ReauthenticationRequired { link_id } if link_id == GITHUB_LINK
    ));
    assert!(matches!(
        rpc.github_link(user("macro|new@example.com"))
            .await
            .unwrap(),
        GithubLink::NotLinked
    ));
}

#[tokio::test]
async fn a_github_failure_is_unavailable_or_internal() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    assert_eq!(
        code(rpc.github_link(user(GITHUB_DOWN_USER)).await),
        ErrorCode::Unavailable
    );
    assert_eq!(
        code(rpc.github_link(user(BROKEN_USER)).await),
        ErrorCode::Internal
    );
}
