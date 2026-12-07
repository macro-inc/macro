use std::sync::Arc;

use authentication_service_rpc::api::{MicrosoftGrantBinding, ReleasedMicrosoftGrant};
use authentication_service_rpc::caller::CallerService;
use authentication_service_rpc::client::{AuthRpcClient, InternalRpcCredentials};
use authentication_service_rpc::{AccountLinks, ProviderTokens};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::{ADA, BOB, start};
use crate::OutlookEmulator;
use crate::authentication::authority::{self, InternalRpcAuthority, STAND_IN_IDENTITY};
use crate::authentication::{AuthenticationStandIn, ErrorCode, ErrorResponse, GoogleTokenSource};

const SEED: &str = "mailboxes:\n  - email: ada@example.com\n    link_id: 0195A000-0000-7000-8000-00000000A11C\n    messages:\n      - subject: Hello\n";

/// The tests here ask only for Microsoft tokens.
struct NoGoogle;

impl GoogleTokenSource for NoGoogle {
    async fn google_access_token(&self, _: &str, _: &str) -> Result<String, ErrorResponse> {
        Err(ErrorResponse::new(ErrorCode::NotFound, "no Google here"))
    }
}

fn stand_in(emulator: &OutlookEmulator) -> AuthenticationStandIn<NoGoogle> {
    AuthenticationStandIn::new(emulator.clone(), NoGoogle)
}

fn binding(link: &str) -> MicrosoftGrantBinding {
    MicrosoftGrantBinding {
        link_id: link.parse().unwrap(),
        generation: 1,
        sync_generation: 1,
    }
}

fn owner(index: u128) -> Uuid {
    Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_0000 + index)
}

/// The address of the mailbox a token is for, read from Graph.
async fn mailbox_of(emulator: &OutlookEmulator, token: &str) -> Value {
    let me: Value = reqwest::Client::new()
        .get(format!("{}/me", emulator.graph_url()))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    me["mail"].clone()
}

async fn token_code<Google: GoogleTokenSource>(
    stand_in: &AuthenticationStandIn<Google>,
    link: &str,
) -> Option<ErrorCode> {
    stand_in
        .microsoft_access_token(binding(link), true)
        .await
        .err()
        .map(|error| error.code)
}

async fn grant<Google: GoogleTokenSource>(
    stand_in: &AuthenticationStandIn<Google>,
    attempt: &str,
    owner: Uuid,
) -> Result<ReleasedMicrosoftGrant, ErrorResponse> {
    let grant = stand_in
        .completed_microsoft_grant(attempt.parse().unwrap(), owner)
        .await?;
    Ok(ReleasedMicrosoftGrant {
        grant_id: grant.grant_id,
        generation: grant.generation,
        owner: grant.owner.to_string(),
    })
}

#[tokio::test]
async fn the_authentication_service_stand_in_answers_for_a_linked_mailbox() {
    let (emulator, _) = start(SEED).await;
    let stand_in = stand_in(&emulator);
    let link = "0195a000-0000-7000-8000-00000000a11c";

    let first = stand_in
        .microsoft_access_token(binding(link), false)
        .await
        .unwrap();
    let second = stand_in
        .microsoft_access_token(binding(link), false)
        .await
        .unwrap();
    let forced = stand_in
        .microsoft_access_token(binding(link), true)
        .await
        .unwrap();
    assert_eq!(first.cached, Some(false));
    assert_eq!(second.cached, Some(true));
    assert_eq!(second.access_token, first.access_token);
    assert_ne!(forced.access_token, first.access_token);
    assert!(first.scopes.iter().any(|scope| scope == "Mail.ReadWrite"));

    // The token it hands out is the mailbox's.
    assert_eq!(mailbox_of(&emulator, &forced.access_token).await, ADA);

    let unknown = stand_in
        .microsoft_access_token(binding("0195a000-0000-7000-8000-000000000000"), false)
        .await
        .unwrap_err();
    assert_eq!(unknown.code, ErrorCode::NotFound);
    emulator.revoke_grant(ADA).unwrap();
    let revoked = stand_in
        .microsoft_access_token(binding(link), false)
        .await
        .unwrap_err();
    assert_eq!(revoked.code, ErrorCode::ReauthorizationRequired);
    // Token requests are in the request log, like Graph's, with their
    // status as the HTTP route answered it.
    let logged = emulator.requests();
    let tokens: Vec<_> = logged
        .iter()
        .filter(|r| r.route == Some(crate::Route::OauthToken))
        .collect();
    assert_eq!(tokens.len(), 5);
    assert!(tokens[2].path.contains("force_refresh=true"));
    assert_eq!(tokens[2].mailbox.as_deref(), Some(ADA));
    assert_eq!(
        tokens.iter().map(|r| r.status).collect::<Vec<_>>(),
        [200, 200, 200, 404, 401]
    );
}

#[tokio::test]
async fn a_disconnect_token_is_the_links_token() {
    let (emulator, _) = start(SEED).await;
    let stand_in = stand_in(&emulator);
    let link = "0195a000-0000-7000-8000-00000000a11c";

    let token = stand_in
        .microsoft_disconnect_token(binding(link))
        .await
        .unwrap();
    assert_eq!(token.cached, None);
    assert_eq!(mailbox_of(&emulator, &token.access_token).await, ADA);
}

#[tokio::test]
async fn a_link_bound_to_another_mailbox_gets_that_mailboxs_token() {
    let seed = "mailboxes:\n  - email: ada@example.com\n  - email: bob@example.com\n";
    let (emulator, _) = start(seed).await;
    let stand_in = stand_in(&emulator);
    let link = "0195a000-0000-7000-8000-00000000a11c";

    emulator.link_mailbox(link, ADA).unwrap();
    let first = stand_in
        .microsoft_access_token(binding(link), false)
        .await
        .unwrap();
    assert_eq!(mailbox_of(&emulator, &first.access_token).await, ADA);

    emulator.link_mailbox(link, BOB).unwrap();
    let second = stand_in
        .microsoft_access_token(binding(link), false)
        .await
        .unwrap();
    assert_eq!(second.cached, Some(false));
    assert_eq!(mailbox_of(&emulator, &second.access_token).await, BOB);
}

#[tokio::test]
async fn each_principal_holds_their_own_grant_for_a_mailbox() {
    let (emulator, _) = start("mailboxes:\n  - email: ada@example.com\n").await;
    let stand_in = stand_in(&emulator);
    let link = "0195a000-0000-7000-8000-00000000a11c";
    emulator.link_mailbox(link, ADA).unwrap();

    let first = grant(&stand_in, link, owner(1)).await.unwrap();
    let second = grant(&stand_in, link, owner(2)).await.unwrap();
    assert_ne!(first.grant_id, second.grant_id);

    // One principal letting go leaves the other's access to the mailbox.
    stand_in.revoke_microsoft_grant(first).await.unwrap();
    assert_eq!(token_code(&stand_in, link).await, None);

    // The mailbox is revoked with its last grant.
    stand_in.revoke_microsoft_grant(second).await.unwrap();
    assert_eq!(
        token_code(&stand_in, link).await,
        Some(ErrorCode::ReauthorizationRequired)
    );
}

#[tokio::test]
async fn a_link_whose_grant_was_released_gets_no_access_token() {
    let (emulator, _) = start("mailboxes:\n  - email: ada@example.com\n").await;
    let stand_in = stand_in(&emulator);
    // Two principals connect the same mailbox, each through an attempt and
    // a link of their own.
    let attempts = [
        "0195a000-0000-7000-8000-0000000a77e1",
        "0195a000-0000-7000-8000-0000000a77e2",
    ];
    let links = [
        "0195a000-0000-7000-8000-00000000a1c1",
        "0195a000-0000-7000-8000-00000000a1c2",
    ];
    let mut grants = Vec::new();
    for (index, (attempt, link)) in attempts.iter().zip(links).enumerate() {
        emulator.link_mailbox(attempt, ADA).unwrap();
        grants.push(
            grant(&stand_in, attempt, owner(index as u128))
                .await
                .unwrap(),
        );
        emulator.link_attempt(link, attempt).unwrap();
    }
    assert_eq!(token_code(&stand_in, links[0]).await, None);

    stand_in
        .revoke_microsoft_grant(grants.remove(0))
        .await
        .unwrap();

    // The released grant's link is refused; the other principal's is not.
    assert_eq!(
        token_code(&stand_in, links[0]).await,
        Some(ErrorCode::ReauthorizationRequired)
    );
    assert_eq!(token_code(&stand_in, links[1]).await, None);

    // Signing in again gives the principal a grant for the link again.
    grant(&stand_in, links[0], owner(0)).await.unwrap();
    assert_eq!(token_code(&stand_in, links[0]).await, None);
}

/// Connecting again after the last grant was released is a new sign-in: the
/// mailbox is no longer revoked and the link gets a token.
#[tokio::test]
async fn connecting_again_after_the_last_grant_was_released_gets_a_token() {
    let (emulator, _) = start("mailboxes:\n  - email: ada@example.com\n").await;
    let stand_in = stand_in(&emulator);
    let attempt = "0195a000-0000-7000-8000-0000000a77e1";
    let link = "0195a000-0000-7000-8000-00000000a1c1";

    emulator.link_mailbox(attempt, ADA).unwrap();
    let released = grant(&stand_in, attempt, owner(0)).await.unwrap();
    emulator.link_attempt(link, attempt).unwrap();
    assert_eq!(token_code(&stand_in, link).await, None);

    stand_in.revoke_microsoft_grant(released).await.unwrap();
    assert_eq!(
        token_code(&stand_in, link).await,
        Some(ErrorCode::ReauthorizationRequired)
    );

    grant(&stand_in, attempt, owner(0)).await.unwrap();
    assert_eq!(token_code(&stand_in, link).await, None);
}

#[tokio::test]
async fn a_link_moved_to_another_mailbox_leaves_its_grants_behind() {
    let (emulator, _) =
        start("mailboxes:\n  - email: ada@example.com\n  - email: bob@example.com\n").await;
    let stand_in = stand_in(&emulator);
    let link = "0195a000-0000-7000-8000-00000000a11c";
    emulator.link_mailbox(link, ADA).unwrap();
    let first = grant(&stand_in, link, owner(1)).await.unwrap();
    // A second grant keeps the first mailbox itself from being revoked.
    grant(&stand_in, link, owner(2)).await.unwrap();

    emulator.link_mailbox(link, BOB).unwrap();
    stand_in.revoke_microsoft_grant(first).await.unwrap();

    // A grant for the first mailbox says nothing about the second.
    assert_eq!(token_code(&stand_in, link).await, None);

    // A link made from an attempt no grant was described for is answered.
    let attempt = "0195a000-0000-7000-8000-0000000a77e3";
    let made = "0195a000-0000-7000-8000-00000000a1c3";
    emulator.link_mailbox(attempt, BOB).unwrap();
    emulator.link_attempt(made, attempt).unwrap();
    assert_eq!(token_code(&stand_in, made).await, None);
}

#[tokio::test]
async fn an_unknown_attempt_has_no_grant() {
    let (emulator, _) = start(SEED).await;
    let stand_in = stand_in(&emulator);

    let unknown = grant(&stand_in, "0195a000-0000-7000-8000-0000000a77e9", owner(0))
        .await
        .unwrap_err();
    assert_eq!(unknown.code, ErrorCode::NotFound);
}

/// The stand-in served as the real service is: CA-signed mTLS with leaves
/// of a throwaway CA, at the returned URL.
async fn serve_over_tls(
    emulator: &OutlookEmulator,
    authority: &InternalRpcAuthority,
    tasks: &TaskTracker,
    shutdown: &CancellationToken,
) -> String {
    let leaf = authority::stand_in(authority).unwrap();
    let tls = macro_rpc::tls::server_config(
        authority.ca_bundle_pem(),
        &leaf.certificate_pem,
        &leaf.private_key_pem,
    )
    .unwrap();
    let server = emulator.authentication_rpc_server(NoGoogle).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), shutdown.clone()));
    url
}

/// A real client presenting `leaf`, trusting the CA whose bundle is
/// `ca_bundle_pem` (not necessarily the one that issued `leaf`).
fn client(url: &str, ca_bundle_pem: &str, leaf: InternalRpcCredentials) -> AuthRpcClient {
    AuthRpcClient::connect(
        &url,
        &STAND_IN_IDENTITY,
        &InternalRpcCredentials {
            ca_bundle_pem: ca_bundle_pem.to_owned(),
            ..leaf
        },
    )
    .unwrap()
}

#[tokio::test]
async fn a_real_client_reaches_the_stand_in_over_mtls_as_the_service_its_leaf_names() {
    let (emulator, _) = start(SEED).await;
    let authority = InternalRpcAuthority::generate().unwrap();
    let tasks = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let url = serve_over_tls(&emulator, &authority, &tasks, &shutdown).await;
    let link = "0195a000-0000-7000-8000-00000000a11c";
    let ca = authority.ca_bundle_pem();

    let email = client(
        &url,
        ca,
        authority::caller(&authority, CallerService::EmailService).unwrap(),
    );
    let token = email
        .microsoft_access_token(binding(link), true)
        .await
        .unwrap();
    assert_eq!(mailbox_of(&emulator, &token.access_token).await, ADA);

    // The calendar service may ask for Outlook tokens, but not for the
    // inbox lifecycle's disconnect token.
    let calendar = client(
        &url,
        ca,
        authority::caller(&authority, CallerService::CalendarService).unwrap(),
    );
    calendar
        .microsoft_access_token(binding(link), false)
        .await
        .unwrap();
    let refused = calendar
        .microsoft_disconnect_token(binding(link))
        .await
        .unwrap_err();
    assert_eq!(refused.code(), None);
    assert_eq!(refused.grpc_code(), tonic::Code::PermissionDenied);

    // A leaf of another CA gets no connection.
    let stranger = InternalRpcAuthority::generate().unwrap();
    let outsider = client(
        &url,
        ca,
        authority::caller(&stranger, CallerService::EmailService).unwrap(),
    );
    // It is retried as unreachable until its deadline: keep that short.
    let unreached = outsider
        .with_timeout(std::time::Duration::from_secs(1))
        .completed_microsoft_grant(link.parse().unwrap(), owner(1))
        .await
        .unwrap_err();
    assert_eq!(unreached.code(), None);

    drop((email, calendar, outsider));
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}
