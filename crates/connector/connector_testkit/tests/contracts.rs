//! Every contract suite on its in-memory adapter, and proof that each suite
//! fails on an adapter that breaks its port's promise (`bite`).

use std::collections::BTreeMap;
use std::sync::Arc;

use connector_core::model::{
    ClientAuth, ClientId, ClientSet, MacroUserId, OAuthClient, ProviderId, ProviderSecrets, Secret,
};
use connector_testkit::adapters::{
    FakeVault, MemClientRegistry, MemConnectionRepo, MemRefreshLock, MemSecrets, MemSessionRepo,
    RecordingAudit, RecordingEvents, TestMacroTokens,
};
use connector_testkit::{Canaries, ManualClock, SeededIds, contracts};
use macro_user_id::user_id::MacroUserIdStr;

#[path = "contracts/bite.rs"]
mod bite;

fn user(email: &str) -> MacroUserId {
    MacroUserIdStr::try_from_email(email).expect("a valid email")
}

#[tokio::test]
async fn connection_repo() {
    contracts::connection_repo(&MemConnectionRepo::new()).await;
}

#[tokio::test]
async fn session_repo() {
    contracts::session_repo(&MemSessionRepo::new()).await;
}

#[tokio::test]
async fn vault() {
    contracts::vault(&FakeVault::new(7)).await;
}

/// `MemSecrets` holding `provider` with a current client, a retired one and an
/// app key, all canaries.
fn secrets_with(provider: &ProviderId, canaries: &Canaries) -> MemSecrets {
    let secrets = MemSecrets::new();
    let client = |id: &str, auth| OAuthClient {
        id: ClientId(id.into()),
        secret: Some(Secret(canaries.mint(&format!("{id} secret")))),
        auth,
    };
    secrets.put(
        provider.clone(),
        ProviderSecrets {
            clients: Some(ClientSet {
                current: client("acme-current", ClientAuth::Basic),
                retired: vec![client("acme-retired", ClientAuth::Post)],
            }),
            keys: BTreeMap::from([("app_key".to_owned(), Secret(canaries.mint("app key")))]),
        },
    );
    secrets
}

#[tokio::test]
async fn secrets() {
    let acme = ProviderId("acme".into());
    let secrets = secrets_with(&acme, &Canaries::new(3));
    contracts::secrets(&secrets, &acme, &ProviderId("nobody".into())).await;
}

#[tokio::test]
async fn client_registry() {
    let registry = MemClientRegistry::new();
    contracts::client_registry_with_replace(&registry, async |issuer, client| {
        registry.replace(&issuer, client)
    })
    .await;
}

#[tokio::test]
async fn client_registry_without_replace() {
    contracts::client_registry(&MemClientRegistry::new()).await;
}

#[tokio::test(start_paused = true)]
async fn refresh_lock() {
    contracts::refresh_lock(Arc::new(MemRefreshLock::new())).await;
}

/// The same suite with tasks on several threads at once. Its timeouts never
/// fire on a working lock, so this never waits on the wall clock.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refresh_lock_in_parallel() {
    contracts::refresh_lock(Arc::new(MemRefreshLock::new())).await;
}

#[test]
fn macro_tokens() {
    let tokens = TestMacroTokens::new();
    let alice = user("tokens-alice@example.com");
    let _other = tokens.issue(&user("tokens-bob@example.com"));
    let valid = tokens.issue(&alice);
    contracts::macro_tokens(&tokens, &valid, &alice);
}

#[tokio::test]
async fn events() {
    let events = RecordingEvents::new();
    contracts::events(&events, &|| events.events()).await;
}

#[tokio::test]
async fn audit() {
    let audit = RecordingAudit::new();
    contracts::audit(&audit, &|| audit.entries()).await;
}

#[test]
fn clock() {
    contracts::clock(&ManualClock::default());
}

#[test]
fn ids() {
    contracts::ids(&SeededIds::new(11));
}
