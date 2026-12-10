use std::time::Duration;

use authentication_service_rpc::api::{
    FusionAuthUserId, IdentityProviderName, LinkedEmail, ReleasedMicrosoftGrant,
};
use authentication_service_rpc::{AccountLinks, ErrorCode};
use serde_json::json;
use tokio::sync::Notify;
use uuid::Uuid;
use wiremock::matchers::{body_partial_json, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::*;
use crate::rpc::fakes::{
    self, BROKEN_USER, GITHUB_DOWN_USER, GITHUB_LINK, GRANT_OWNER, LINKED_USER, user,
};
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
        LinkedEmail::try_new("inbox@example.com").unwrap(),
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
            LinkedEmail::try_new("inbox@example.com").unwrap(),
            IdentityProviderName::try_new("google_gmail").unwrap(),
        )
        .await;

    assert_eq!(code(result), ErrorCode::NotFound);
}

fn gmail_link(display_name: &str, google_identity: &str, token: &str) -> serde_json::Value {
    json!({
        "displayName": display_name,
        "identityProviderId": "gmail-idp", "identityProviderName": "google_gmail",
        "identityProviderType": "OpenIDConnect",
        "identityProviderUserId": google_identity,
        "insertInstant": 0, "lastLoginInstant": 0,
        "tenantId": "tenant", "userId": "account", "token": token
    })
}

fn own_link() -> serde_json::Value {
    gmail_link("own@example.com", "own-google-identity", "own-grant")
}

fn other_link() -> serde_json::Value {
    gmail_link("other@example.com", "other-google-identity", "other-grant")
}

/// FusionAuth where user `account` (`Own@Example.com`, active or not, or gone
/// when `None`) holds the Google links `links`.
async fn fusionauth_with_links(active: Option<bool>, links: Vec<serde_json::Value>) -> MockServer {
    let server = MockServer::start().await;
    fusionauth_fixture::with_gmail_provider(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "account"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "identityProviderLinks": links })),
        )
        .mount(&server)
        .await;
    let user = match active {
        Some(active) => ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "account", "email": "Own@Example.com", "active": active }
        })),
        None => ResponseTemplate::new(404),
    };
    Mock::given(method("GET"))
        .and(path("/api/user/account"))
        .respond_with(user)
        .mount(&server)
        .await;
    server
}

async fn expect_unlink(server: &MockServer, google_identity: &str, status: u16, times: u64) {
    Mock::given(method("DELETE"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "account"))
        .and(query_param("identityProviderUserId", google_identity))
        .respond_with(ResponseTemplate::new(status))
        .expect(times)
        .mount(server)
        .await;
}

fn already_linked() -> ResponseTemplate {
    ResponseTemplate::new(400).set_body_json(json!({
        "fieldErrors": { "identityProviderUserId": [{
            "code": "[alreadyLinked]identityProviderUserId",
            "message": "This user is already linked."
        }] }
    }))
}

async fn expect_relink(server: &MockServer, token: &str, answer: ResponseTemplate, times: u64) {
    Mock::given(method("POST"))
        .and(path("/api/identity-provider/link"))
        .and(body_partial_json(json!({ "identityProviderLink": {
            "userId": "account", "identityProviderId": "gmail-idp",
            "identityProviderUserId": "own-google-identity",
            "displayName": "own@example.com", "token": token
        }})))
        .respond_with(answer)
        .expect(times)
        .mount(server)
        .await;
}

async fn remove_gmail_link(server: &MockServer, email: &str) -> Result<(), ErrorResponse> {
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(server), true);
    rpc.remove_link(
        fusionauth_user("account"),
        LinkedEmail::try_new(email).unwrap(),
        IdentityProviderName::try_new(fusionauth_fixture::GMAIL_IDP_NAME).unwrap(),
    )
    .await
}

/// The link of the account's own address is its Google sign-in. FusionAuth
/// links a Google identity by email only while the account holds no other
/// Google link, so a removed sign-in link never returns once another inbox is
/// connected.
#[tokio::test]
async fn removing_the_accounts_own_inbox_keeps_its_google_sign_in() {
    let server = fusionauth_with_links(Some(true), vec![own_link(), other_link()]).await;
    expect_unlink(&server, "own-google-identity", 200, 1).await;
    expect_unlink(&server, "other-google-identity", 200, 0).await;
    expect_relink(&server, "", ResponseTemplate::new(200), 1).await;

    remove_gmail_link(&server, "own@example.com").await.unwrap();
}

#[tokio::test]
async fn removing_another_inbox_removes_its_link() {
    let server = fusionauth_with_links(Some(true), vec![own_link(), other_link()]).await;
    expect_unlink(&server, "other-google-identity", 200, 1).await;
    expect_unlink(&server, "own-google-identity", 200, 0).await;
    expect_relink(&server, "", ResponseTemplate::new(200), 0).await;

    remove_gmail_link(&server, "other@example.com")
        .await
        .unwrap();
}

/// A deactivated mailbox user holds its address's grant but never signs in.
#[tokio::test]
async fn removing_a_mailbox_users_inbox_removes_its_link() {
    let server = fusionauth_with_links(Some(false), vec![own_link()]).await;
    expect_unlink(&server, "own-google-identity", 200, 1).await;
    expect_relink(&server, "", ResponseTemplate::new(200), 0).await;

    remove_gmail_link(&server, "own@example.com").await.unwrap();
}

#[tokio::test]
async fn removing_the_link_of_a_user_deleted_meanwhile_removes_it() {
    let server = fusionauth_with_links(None, vec![own_link()]).await;
    expect_unlink(&server, "own-google-identity", 200, 1).await;
    expect_relink(&server, "", ResponseTemplate::new(200), 0).await;

    remove_gmail_link(&server, "own@example.com").await.unwrap();
}

#[tokio::test]
async fn removing_an_own_inbox_again_changes_nothing() {
    let server = fusionauth_with_links(
        Some(true),
        vec![gmail_link("own@example.com", "own-google-identity", "")],
    )
    .await;
    expect_unlink(&server, "own-google-identity", 200, 0).await;
    expect_relink(&server, "", ResponseTemplate::new(200), 0).await;

    remove_gmail_link(&server, "own@example.com").await.unwrap();
}

/// An unlink whose answer was lost may still have happened: the token-less
/// link then takes the sign-in link's place.
#[tokio::test]
async fn an_unlink_that_happened_despite_an_error_still_drops_only_the_grant() {
    let server = fusionauth_with_links(Some(true), vec![own_link()]).await;
    expect_unlink(&server, "own-google-identity", 500, 1).await;
    expect_relink(&server, "", ResponseTemplate::new(200), 1).await;
    expect_relink(&server, "own-grant", ResponseTemplate::new(200), 0).await;

    remove_gmail_link(&server, "own@example.com").await.unwrap();
}

#[tokio::test]
async fn an_unlink_that_never_happened_leaves_the_sign_in_link_alone() {
    let server = fusionauth_with_links(Some(true), vec![own_link()]).await;
    expect_unlink(&server, "own-google-identity", 500, 1).await;
    expect_relink(&server, "", already_linked(), 1).await;
    expect_relink(&server, "own-grant", ResponseTemplate::new(200), 0).await;

    let result = remove_gmail_link(&server, "own@example.com").await;

    assert_eq!(code(result), ErrorCode::Internal);
}

/// A Google sign-in between the unlink and the relink links the identity again.
#[tokio::test]
async fn a_sign_in_that_relinks_meanwhile_keeps_the_sign_in_link() {
    let server = fusionauth_with_links(Some(true), vec![own_link()]).await;
    expect_unlink(&server, "own-google-identity", 200, 1).await;
    expect_relink(&server, "", already_linked(), 1).await;
    expect_relink(&server, "own-grant", ResponseTemplate::new(200), 0).await;

    remove_gmail_link(&server, "own@example.com").await.unwrap();
}

#[tokio::test]
async fn a_failed_relink_restores_the_sign_in_link_with_its_grant() {
    let server = fusionauth_with_links(Some(true), vec![own_link()]).await;
    expect_unlink(&server, "own-google-identity", 200, 1).await;
    expect_relink(&server, "", ResponseTemplate::new(500), 1).await;
    expect_relink(&server, "own-grant", ResponseTemplate::new(200), 1).await;

    let result = remove_gmail_link(&server, "own@example.com").await;

    assert_eq!(code(result), ErrorCode::Internal);
}

#[tokio::test]
async fn deleting_a_github_link_acts_for_the_user_given() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);

    rpc.delete_github_link(user(LINKED_USER), GITHUB_LINK)
        .await
        .unwrap();

    assert_eq!(
        *fakes.github.deleted.lock().unwrap(),
        [(LINKED_USER.to_owned(), GITHUB_LINK)]
    );
    assert_eq!(
        code(
            rpc.delete_github_link(user(GITHUB_DOWN_USER), GITHUB_LINK)
                .await
        ),
        ErrorCode::Unavailable
    );
    assert_eq!(
        code(rpc.delete_github_link(user(BROKEN_USER), GITHUB_LINK).await),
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
        .and(query_param("hardDelete", "true"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/user/shared"))
        .and(query_param_is_missing("hardDelete"))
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

/// A deactivated stub stays deactivated when there is no grant to move.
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
            "user": { "id": "shared", "email": "team@example.com", "active": false }
        })))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/api/user/shared"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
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

/// The owner's Gmail grant for `team@example.com`, as FusionAuth lists it.
fn owner_grant() -> serde_json::Value {
    json!({
        "identityProviderLinks": [{
            "displayName": "team@example.com",
            "identityProviderId": "gmail-idp", "identityProviderName": "google_gmail",
            "identityProviderType": "OpenIDConnect",
            "identityProviderUserId": "team-google-identity",
            "insertInstant": 0, "lastLoginInstant": 0,
            "tenantId": "tenant", "userId": "owner", "token": "team-grant"
        }]
    })
}

/// FusionAuth with the Gmail provider and the existing mailbox user `shared`.
async fn fusionauth_with_mailbox_user() -> MockServer {
    let server = MockServer::start().await;
    fusionauth_fixture::with_gmail_provider(&server).await;
    Mock::given(method("GET"))
        .and(path("/api/user"))
        .and(query_param("email", "team@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": false }
        })))
        .mount(&server)
        .await;
    server
}

fn team_relocation() -> InboxGrantRelocation {
    InboxGrantRelocation {
        email: LinkedEmail::try_new("team@example.com").unwrap(),
        owner_fusionauth_user_id: fusionauth_user("owner"),
        desired_user_id: None,
    }
}

/// A stub reactivated for the relink is deactivated again when the relink
/// fails, and the grant goes back to the owner.
#[tokio::test]
async fn a_failed_relink_rolls_back_and_deactivates_the_stub_again() {
    let server = fusionauth_with_mailbox_user().await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviderLinks": []
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "owner"))
        .respond_with(ResponseTemplate::new(200).set_body_json(owner_grant()))
        .mount(&server)
        .await;
    // Deactivated until reactivated, active after.
    Mock::given(method("GET"))
        .and(path("/api/user/shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": false }
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/user/shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "user": { "id": "shared", "email": "team@example.com", "active": true }
        })))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/api/user/shared"))
        .and(query_param("reactivate", "true"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "owner"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/identity-provider/link"))
        .and(body_partial_json(
            json!({ "identityProviderLink": { "userId": "shared" } }),
        ))
        .respond_with(ResponseTemplate::new(500))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/identity-provider/link"))
        .and(body_partial_json(
            json!({ "identityProviderLink": { "userId": "owner" } }),
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/user/shared"))
        .and(query_param_is_missing("hardDelete"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let result = rpc.relocate_inbox_grant(team_relocation()).await;

    assert_eq!(code(result), ErrorCode::Internal);
}

/// An unlink that failed after it happened is read back from the owner's
/// links, and the grant moves on instead of being lost.
#[tokio::test]
async fn an_unlink_that_happened_despite_an_error_still_moves_the_grant() {
    let server = fusionauth_with_mailbox_user().await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "shared"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "identityProviderLinks": []
        })))
        .mount(&server)
        .await;
    // Holding the grant until the unlink, without it after.
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "owner"))
        .respond_with(ResponseTemplate::new(200).set_body_json(owner_grant()))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/identity-provider/link"))
        .and(query_param("userId", "owner"))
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
    Mock::given(method("DELETE"))
        .and(path("/api/identity-provider/link"))
        .respond_with(ResponseTemplate::new(504))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/identity-provider/link"))
        .and(body_partial_json(
            json!({ "identityProviderLink": { "userId": "shared" } }),
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/identity-provider/link"))
        .and(body_partial_json(
            json!({ "identityProviderLink": { "userId": "owner" } }),
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/user/shared"))
        .and(query_param_is_missing("hardDelete"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);

    let shared = rpc.relocate_inbox_grant(team_relocation()).await.unwrap();

    assert_eq!(shared.as_str(), "shared");
}

/// FusionAuth's links of the one Gmail grant, on whichever user it was
/// last linked to, telling `unlinked` when it is unlinked. Links answer
/// late, so a call arriving after the unlink finds the grant on no one.
#[derive(Clone)]
struct MovingGrant {
    holder: Arc<Mutex<Option<String>>>,
    unlinked: Arc<Notify>,
}

impl Respond for MovingGrant {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let mut holder = self.holder.lock().unwrap();
        match request.method.as_str() {
            "GET" => {
                let user = request
                    .url
                    .query_pairs()
                    .find(|(name, _)| name == "userId")
                    .map(|(_, value)| value.into_owned());
                if holder.is_some() && *holder == user {
                    ResponseTemplate::new(200).set_body_json(owner_grant())
                } else {
                    ResponseTemplate::new(200).set_body_json(json!({ "identityProviderLinks": [] }))
                }
            }
            "DELETE" => {
                *holder = None;
                self.unlinked.notify_one();
                ResponseTemplate::new(200)
            }
            "POST" => {
                let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
                *holder = body["identityProviderLink"]["userId"]
                    .as_str()
                    .map(str::to_owned);
                ResponseTemplate::new(200).set_delay(Duration::from_millis(500))
            }
            other => panic!("unexpected {other}"),
        }
    }
}

/// A retry that arrives while the grant is between the owner and the
/// shared user waits for the move and answers the shared user, never
/// `NotFound`.
#[tokio::test]
async fn a_retry_during_a_relocation_waits_for_it() {
    let server = fusionauth_with_mailbox_user().await;
    let grant = MovingGrant {
        holder: Arc::new(Mutex::new(Some("owner".to_owned()))),
        unlinked: Arc::new(Notify::new()),
    };
    Mock::given(path("/api/identity-provider/link"))
        .respond_with(grant.clone())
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
        .and(query_param_is_missing("hardDelete"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let (rpc, _) = fakes::rpc(fusionauth_fixture::client(&server), true);
    let rpc = Arc::new(rpc);

    let first = tokio::spawn({
        let rpc = Arc::clone(&rpc);
        async move { rpc.relocate_inbox_grant(team_relocation()).await }
    });
    grant.unlinked.notified().await;
    let retry = rpc.relocate_inbox_grant(team_relocation()).await;

    assert_eq!(retry.unwrap().as_str(), "shared");
    assert_eq!(first.await.unwrap().unwrap().as_str(), "shared");
    assert_eq!(*grant.holder.lock().unwrap(), Some("shared".to_owned()));
}
