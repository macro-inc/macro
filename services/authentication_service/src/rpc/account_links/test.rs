use authentication_service_rpc::api::{
    FusionAuthUserId, IdentityProviderName, LinkedEmail, ReleasedMicrosoftGrant,
};
use authentication_service_rpc::{AccountLinks, ErrorCode};
use serde_json::json;
use uuid::Uuid;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::rpc::fakes::{self, BROKEN_USER, GITHUB_DOWN_USER, GRANT_OWNER, LINKED_USER, user};
use crate::rpc::fusionauth_fixture;

fn fusionauth_user(id: &str) -> FusionAuthUserId {
    FusionAuthUserId::try_new(id).unwrap()
}

fn code<Value: std::fmt::Debug>(result: Result<Value, ErrorResponse>) -> ErrorCode {
    result.unwrap_err().code
}

#[tokio::test]
async fn removing_a_deleted_users_link_succeeds() {
    let (_server, auth_client) = fusionauth_fixture::without_user("deleted-user").await;
    let (rpc, _) = fakes::rpc(auth_client, true);

    rpc.remove_link(
        fusionauth_user("deleted-user"),
        LinkedEmail::try_new("inbox@macro.com").unwrap(),
        IdentityProviderName::try_new(fusionauth_fixture::GMAIL_IDP_NAME).unwrap(),
    )
    .await
    .expect("a deleted user has no link left to remove");
}

#[tokio::test]
async fn removing_a_link_of_an_unconfigured_provider_is_not_found() {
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
        .remove_link(
            fusionauth_user("fa-1"),
            LinkedEmail::try_new("inbox@macro.com").unwrap(),
            IdentityProviderName::try_new("google_gmail").unwrap(),
        )
        .await;

    assert_eq!(code(result), ErrorCode::NotFound);
}

#[tokio::test]
async fn deleting_a_github_link_acts_for_the_user_given() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    rpc.delete_github_link(user(LINKED_USER)).await.unwrap();

    assert_eq!(*fakes.github.deleted.lock().unwrap(), [LINKED_USER]);
    assert_eq!(
        code(rpc.delete_github_link(user(GITHUB_DOWN_USER)).await),
        ErrorCode::Unavailable
    );
    assert_eq!(
        code(rpc.delete_github_link(user(BROKEN_USER)).await),
        ErrorCode::Internal
    );
}

#[tokio::test]
async fn a_completed_microsoft_grant_is_only_its_owners() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), true);
    let attempt = Uuid::now_v7();

    let grant = rpc
        .completed_microsoft_grant(attempt, GRANT_OWNER)
        .await
        .unwrap();
    let expected = fakes::completed_grant(attempt);
    assert_eq!(
        (
            grant.calendar_requested,
            grant.grant_id,
            grant.generation,
            grant.owner,
            grant.email,
            grant.tenant_id,
            grant.mailbox_id,
            grant.scopes,
        ),
        (
            expected.calendar_requested,
            expected.grant_id,
            expected.generation,
            expected.owner,
            expected.email,
            expected.tenant_id,
            expected.mailbox_id,
            expected.scopes,
        )
    );
    assert_eq!(
        code(rpc.completed_microsoft_grant(attempt, Uuid::now_v7()).await),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code(
            rpc.completed_microsoft_grant(Uuid::nil(), GRANT_OWNER)
                .await
        ),
        ErrorCode::Unavailable
    );
}

#[tokio::test]
async fn a_completed_microsoft_grant_is_not_found_where_outlook_is_not_configured() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), false);

    assert_eq!(
        code(
            rpc.completed_microsoft_grant(Uuid::now_v7(), GRANT_OWNER)
                .await
        ),
        ErrorCode::NotFound
    );
}

fn released(generation: i64) -> ReleasedMicrosoftGrant {
    ReleasedMicrosoftGrant {
        grant_id: Uuid::from_u128(7),
        generation,
        owner: LINKED_USER.to_owned(),
    }
}

#[tokio::test]
async fn revoking_a_released_microsoft_grant_revokes_exactly_that_generation() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    rpc.revoke_microsoft_grant(released(3)).await.unwrap();

    assert_eq!(
        *fakes.microsoft.revoked.lock().unwrap(),
        [(Uuid::from_u128(7), 3, LINKED_USER.to_owned())]
    );
    assert_eq!(
        code(rpc.revoke_microsoft_grant(released(2)).await),
        ErrorCode::Unavailable
    );
}

#[tokio::test]
async fn revoking_is_unavailable_where_outlook_is_not_configured() {
    let (rpc, _) = fakes::rpc(fakes::unreachable_fusionauth(), false);

    assert_eq!(
        code(rpc.revoke_microsoft_grant(released(3)).await),
        ErrorCode::Unavailable
    );
}

/// FusionAuth answering `GET /api/user/{id}` with an active or deactivated
/// user, and `DELETE` with success.
async fn fusionauth_with_user(id: &str, active: bool) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/api/user/{id}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": id, "email": "team@example.com", "active": active }
        })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("/api/user/{id}")))
        .and(query_param("hardDelete", "true"))
        .respond_with(ResponseTemplate::new(200))
        .expect(u64::from(!active))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_deactivated_mailbox_user_is_deleted() {
    let server = fusionauth_with_user("stub", false).await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    rpc.delete_inbox_grant_user(fusionauth_user("stub"))
        .await
        .unwrap();
}

#[tokio::test]
async fn an_active_user_is_never_deleted() {
    let server = fusionauth_with_user("human", true).await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let result = rpc.delete_inbox_grant_user(fusionauth_user("human")).await;

    assert_eq!(code(result), ErrorCode::Conflict);
}

#[tokio::test]
async fn deleting_a_user_already_gone_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/user/gone"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    rpc.delete_inbox_grant_user(fusionauth_user("gone"))
        .await
        .unwrap();
}

#[tokio::test]
async fn relocating_a_grant_that_already_lives_on_the_shared_user_only_deactivates_it() {
    let server = MockServer::start().await;
    fusionauth_fixture::with_gmail_provider(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/user"))
        .and(query_param("email", "team@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviderLinks": [{
                "displayName": "Team@Example.com",
                "identityProviderId": "gmail-idp", "identityProviderName": "google_gmail",
                "identityProviderType": "OpenIDConnect",
                "identityProviderUserId": "team-google-identity",
                "insertInstant": 0, "lastLoginInstant": 0,
                "tenantId": "tenant", "userId": "shared", "token": "team-grant"
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/user/shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/user/shared"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let shared = rpc
        .relocate_inbox_grant(InboxGrantRelocation {
            email: LinkedEmail::try_new("team@example.com").unwrap(),
            owner_fusionauth_user_id: fusionauth_user("owner"),
            desired_user_id: None,
        })
        .await
        .unwrap();

    assert_eq!(shared.as_str(), "shared");
}

#[tokio::test]
async fn relocating_a_grant_the_owner_does_not_hold_is_not_found() {
    let server = MockServer::start().await;
    fusionauth_fixture::with_gmail_provider(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/user"))
        .and(query_param("email", "team@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviderLinks": []
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/user/shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": true }
        })))
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let result = rpc
        .relocate_inbox_grant(InboxGrantRelocation {
            email: LinkedEmail::try_new("team@example.com").unwrap(),
            owner_fusionauth_user_id: fusionauth_user("owner"),
            desired_user_id: None,
        })
        .await;

    assert_eq!(code(result), ErrorCode::NotFound);
}
