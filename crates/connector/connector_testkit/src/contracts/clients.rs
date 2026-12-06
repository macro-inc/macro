//! The `ClientRegistry` contract.

use std::future::Future;

use connector_core::model::{ClientAuth, ClientId, OAuthClient, Secret};
use connector_core::ports::outbound::ClientRegistry;
use futures::future::join_all;
use url::Url;

use super::support::same_client;

/// Nothing current at first; `put_if_absent` makes the first client current
/// and returns the winner to a later caller; replaced clients stay readable
/// with `get`; issuers don't share clients; concurrent first puts agree.
///
/// The port has no way to replace a client, so the replaced-client case runs
/// in [`client_registry_with_replace`], which takes one; this suite runs the
/// rest. Case by case (each panics as `client_registry/<case>`):
///
/// - `empty`: an issuer with nothing registered has no current client and
///   `get` finds nothing.
/// - `first_wins`: the first `put_if_absent` stores its client (secret and
///   auth style included) and makes it current; a later one gets the first
///   back and the current client doesn't change.
/// - `issuers_apart`: issuers that differ only in path are separate, and one
///   issuer's clients aren't found at another.
/// - `put_race`: of concurrent first puts at one issuer every caller gets the
///   same winner, which is current afterwards.
pub async fn client_registry<R: ClientRegistry + ?Sized>(registry: &R) {
    empty(registry).await;
    first_wins(registry).await;
    issuers_apart(registry).await;
    put_race(registry).await;
}

/// [`client_registry`], plus the `replaced` case, which needs `replace`: a
/// way outside the port to make a new client current at an issuer while
/// keeping the old ones (an operator registration, a re-registration after a
/// client secret expired). After a replacement the new client is current,
/// `put_if_absent` returns it, and every replaced client is still found by
/// `get`, because grants made on it still refresh with it.
pub async fn client_registry_with_replace<R, F, Fut>(registry: &R, replace: F)
where
    R: ClientRegistry + ?Sized,
    F: Fn(Url, OAuthClient) -> Fut,
    Fut: Future<Output = ()>,
{
    client_registry(registry).await;
    replaced(registry, replace).await;
}

fn issuer(s: &str) -> Url {
    Url::parse(s).unwrap_or_else(|e| panic!("{s} is not a URL: {e}"))
}

fn client(id: &str, secret: Option<&str>, auth: ClientAuth) -> OAuthClient {
    OAuthClient {
        id: ClientId(id.into()),
        secret: secret.map(|s| Secret(s.into())),
        auth,
    }
}

async fn current<R: ClientRegistry + ?Sized>(
    registry: &R,
    case: &str,
    at: &Url,
) -> Option<OAuthClient> {
    registry
        .current(at)
        .await
        .unwrap_or_else(|e| panic!("client_registry/{case}: current({at}) failed: {e}"))
}

async fn get<R: ClientRegistry + ?Sized>(
    registry: &R,
    case: &str,
    at: &Url,
    id: &ClientId,
) -> Option<OAuthClient> {
    registry
        .get(at, id)
        .await
        .unwrap_or_else(|e| panic!("client_registry/{case}: get({at}, {}) failed: {e}", id.0))
}

async fn put<R: ClientRegistry + ?Sized>(
    registry: &R,
    case: &str,
    at: &Url,
    c: &OAuthClient,
) -> OAuthClient {
    registry
        .put_if_absent(at, c.clone())
        .await
        .unwrap_or_else(|e| panic!("client_registry/{case}: put_if_absent({at}) failed: {e}"))
}

/// Panics unless `got` is `expected`.
fn assert_client(case: &str, what: &str, got: Option<&OAuthClient>, expected: &OAuthClient) {
    assert!(
        got.is_some_and(|g| same_client(g, expected)),
        "client_registry/{case}: {what} must be {expected:?} (same id, secret and auth), \
         got {got:?}"
    );
}

async fn empty<R: ClientRegistry + ?Sized>(registry: &R) {
    const CASE: &str = "empty";
    let at = issuer("https://empty.auth.example.com");
    let none = current(registry, CASE, &at).await;
    assert!(
        none.is_none(),
        "client_registry/{CASE}: an issuer with nothing registered has no current client, \
         got {none:?}"
    );
    let none = get(registry, CASE, &at, &ClientId("anything".into())).await;
    assert!(
        none.is_none(),
        "client_registry/{CASE}: get at an empty issuer finds nothing, got {none:?}"
    );
}

async fn first_wins<R: ClientRegistry + ?Sized>(registry: &R) {
    const CASE: &str = "first_wins";
    let at = issuer("https://first.auth.example.com");
    let first = client("dcr-first", Some("first-client-secret"), ClientAuth::Basic);
    let later = client("dcr-later", Some("later-client-secret"), ClientAuth::Post);

    let won = put(registry, CASE, &at, &first).await;
    assert_client(CASE, "the first put's answer", Some(&won), &first);
    let now = current(registry, CASE, &at).await;
    assert_client(CASE, "the current client", now.as_ref(), &first);
    let found = get(registry, CASE, &at, &first.id).await;
    assert_client(CASE, "get of the first client", found.as_ref(), &first);

    let lost = put(registry, CASE, &at, &later).await;
    assert_client(CASE, "a later put's answer", Some(&lost), &first);
    let now = current(registry, CASE, &at).await;
    assert_client(
        CASE,
        "the current client after a later put",
        now.as_ref(),
        &first,
    );

    let missing = get(registry, CASE, &at, &ClientId("never-registered".into())).await;
    assert!(
        missing.is_none(),
        "client_registry/{CASE}: get of an unknown client finds nothing, got {missing:?}"
    );
}

async fn issuers_apart<R: ClientRegistry + ?Sized>(registry: &R) {
    const CASE: &str = "issuers_apart";
    let a = issuer("https://shared.auth.example.com/tenant-a");
    let b = issuer("https://shared.auth.example.com/tenant-b");
    let at_a = client(
        "tenant-a-client",
        Some("tenant-a-secret"),
        ClientAuth::Basic,
    );
    let at_b = client("tenant-b-client", None, ClientAuth::None);

    let won = put(registry, CASE, &a, &at_a).await;
    assert_client(CASE, "the put at tenant-a", Some(&won), &at_a);
    let won = put(registry, CASE, &b, &at_b).await;
    assert_client(
        CASE,
        "the first put at tenant-b (a public client)",
        Some(&won),
        &at_b,
    );
    let now = current(registry, CASE, &a).await;
    assert_client(CASE, "tenant-a's current client", now.as_ref(), &at_a);
    let now = current(registry, CASE, &b).await;
    assert_client(CASE, "tenant-b's current client", now.as_ref(), &at_b);

    let crossed = get(registry, CASE, &b, &at_a.id).await;
    assert!(
        crossed.is_none(),
        "client_registry/{CASE}: tenant-a's client must not be found at tenant-b, got {crossed:?}"
    );
    let crossed = get(registry, CASE, &a, &at_b.id).await;
    assert!(
        crossed.is_none(),
        "client_registry/{CASE}: tenant-b's client must not be found at tenant-a, got {crossed:?}"
    );
}

async fn put_race<R: ClientRegistry + ?Sized>(registry: &R) {
    const CASE: &str = "put_race";
    let at = issuer("https://race.auth.example.com");
    let candidates: Vec<OAuthClient> = (0..8)
        .map(|i| {
            client(
                &format!("racer-{i}"),
                Some(&format!("racer-{i}-secret")),
                ClientAuth::Basic,
            )
        })
        .collect();
    let answers = join_all(
        candidates
            .iter()
            .map(|c| registry.put_if_absent(&at, c.clone())),
    )
    .await;
    let answers: Vec<OAuthClient> = answers
        .into_iter()
        .map(|a| {
            a.unwrap_or_else(|e| panic!("client_registry/{CASE}: a concurrent put failed: {e}"))
        })
        .collect();
    let winner = &answers[0];
    assert!(
        candidates.iter().any(|c| same_client(c, winner)),
        "client_registry/{CASE}: the winner must be one of the clients put, got {winner:?}"
    );
    assert!(
        answers.iter().all(|a| same_client(a, winner)),
        "client_registry/{CASE}: every concurrent put must get the same winner, got {:?}",
        answers.iter().map(|a| &a.id).collect::<Vec<_>>()
    );
    let now = current(registry, CASE, &at).await;
    assert_client(
        CASE,
        "the current client after the race",
        now.as_ref(),
        winner,
    );
}

async fn replaced<R, F, Fut>(registry: &R, replace: F)
where
    R: ClientRegistry + ?Sized,
    F: Fn(Url, OAuthClient) -> Fut,
    Fut: Future<Output = ()>,
{
    const CASE: &str = "replaced";
    let at = issuer("https://replaced.auth.example.com");
    let first = client("gen-1", Some("gen-1-secret"), ClientAuth::Basic);
    let second = client("gen-2", Some("gen-2-secret"), ClientAuth::Post);
    let third = client("gen-3", None, ClientAuth::None);

    put(registry, CASE, &at, &first).await;
    replace(at.clone(), second.clone()).await;
    let now = current(registry, CASE, &at).await;
    assert_client(
        CASE,
        "the current client after a replacement",
        now.as_ref(),
        &second,
    );
    let won = put(registry, CASE, &at, &third).await;
    assert_client(
        CASE,
        "put_if_absent after a replacement",
        Some(&won),
        &second,
    );

    replace(at.clone(), third.clone()).await;
    let now = current(registry, CASE, &at).await;
    assert_client(
        CASE,
        "the current client after two replacements",
        now.as_ref(),
        &third,
    );
    for c in [&first, &second, &third] {
        let found = get(registry, CASE, &at, &c.id).await;
        assert_client(
            CASE,
            &format!("get of {} (replaced clients still back grants)", c.id.0),
            found.as_ref(),
            c,
        );
    }
}
