//! The real [`AuthRpc`] (over fakes) served the way `server.rs` serves it,
//! called with the SDK client over an in-memory connection: each service
//! answers over the wire, and a caller its certificate does not allow is
//! refused before the call reaches the service.

use std::sync::Arc;

use authentication_service_rpc::api::{
    MicrosoftGrantBinding, StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use authentication_service_rpc::client::AuthRpcClient;
use authentication_service_rpc::{AccountLinks, AiBilling, ErrorCode, ProviderTokens};
use hyper_util::rt::TokioIo;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use crate::rpc::fakes::{self, FakeRpc, GRANT_OWNER, LINKED_USER, user};

const EMAIL: &str = "spiffe://macro.com/local/email-service";
const HARNESS: &str = "spiffe://macro.com/local/agent-harness-service";

/// A client of `rpc` over an in-memory connection whose certificate named
/// `identity`.
async fn connect(rpc: Arc<FakeRpc>, identity: &str) -> AuthRpcClient {
    let server = authentication_service_rpc::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        rpc.clone(),
        rpc.clone(),
        rpc,
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let peer = Some(PeerIdentity::new(identity));
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await
    });

    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    AuthRpcClient::over_channel(channel)
}

fn binding(generation: i64) -> MicrosoftGrantBinding {
    MicrosoftGrantBinding {
        link_id: Uuid::from_u128(1),
        generation,
        sync_generation: 5,
    }
}

#[tokio::test]
async fn the_email_service_gets_outlook_tokens_and_grants_over_the_wire() {
    let (rpc, _fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);
    let email = connect(Arc::new(rpc), EMAIL).await;

    let token = email
        .microsoft_access_token(binding(3), false)
        .await
        .unwrap();
    assert_eq!(
        (token.access_token.as_str(), token.cached),
        ("eyJ0", Some(true))
    );
    let gone = email
        .microsoft_access_token(binding(0), false)
        .await
        .unwrap_err();
    assert_eq!(gone.code(), Some(ErrorCode::ReauthorizationRequired));

    let attempt = Uuid::from_u128(7);
    let grant = email
        .completed_microsoft_grant(attempt, GRANT_OWNER)
        .await
        .unwrap();
    let expected = fakes::completed_grant(attempt);
    assert_eq!(
        (grant.grant_id, grant.generation, grant.owner, grant.email),
        (
            expected.grant_id,
            expected.generation,
            expected.owner,
            expected.email
        )
    );
}

#[tokio::test]
async fn the_harness_settles_and_reads_subscription_periods_over_the_wire() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);
    let harness = connect(Arc::new(rpc), HARNESS).await;

    harness.settle(user(LINKED_USER)).await.unwrap();
    let period = harness
        .subscription_period(
            StripeCustomerId::try_new("cus_1").unwrap(),
            SubscriptionScope::Personal,
        )
        .await
        .unwrap();

    let expected = fakes::period();
    assert_eq!(
        period,
        Some(SubscriptionPeriod {
            start: expected.start,
            end: expected.end,
        })
    );
    assert_eq!(*fakes.billing.settled.lock().unwrap(), [LINKED_USER]);
}

#[tokio::test]
async fn a_caller_not_allowed_a_call_is_refused_before_it_reaches_the_service() {
    let (rpc, fakes) = fakes::rpc(fakes::unreachable_fusionauth(), true);
    let email = connect(Arc::new(rpc), EMAIL).await;

    let refused = email.settle(user(LINKED_USER)).await.unwrap_err();

    assert_eq!(refused.code(), None);
    assert_eq!(refused.grpc_code(), tonic::Code::PermissionDenied);
    assert!(fakes.billing.settled.lock().unwrap().is_empty());
}
