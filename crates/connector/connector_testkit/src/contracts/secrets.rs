//! The `Secrets` contract.

use connector_core::model::{Error, ProviderId, ProviderSecrets};
use connector_core::ports::outbound::Secrets;

/// `known` was stored by the caller with a current client (and maybe retired
/// ones): it comes back, and its `Debug` shows no secret; `unknown` is `NotFound`.
///
/// Case by case (each panics as `secrets/<case>`):
///
/// - `known`: `known` has a client set; every client in it, current or
///   retired, is found by `ClientSet::by_id`, and no two share an ID; two
///   reads agree.
/// - `no_secret_in_debug`: no client secret or provider key appears in the
///   `Debug` output.
/// - `unknown`: `unknown` is `NotFound`.
pub async fn secrets<S: Secrets + ?Sized>(secrets: &S, known: &ProviderId, unknown: &ProviderId) {
    let read = known_provider(secrets, known).await;
    no_secret_in_debug(&read, known);
    unknown_provider(secrets, unknown).await;
}

async fn read<S: Secrets + ?Sized>(secrets: &S, case: &str, id: &ProviderId) -> ProviderSecrets {
    secrets
        .provider(id)
        .await
        .unwrap_or_else(|e| panic!("secrets/{case}: provider({}) failed: {e}", id.0))
}

async fn known_provider<S: Secrets + ?Sized>(secrets: &S, known: &ProviderId) -> ProviderSecrets {
    const CASE: &str = "known";
    let first = read(secrets, CASE, known).await;
    let Some(clients) = &first.clients else {
        panic!(
            "secrets/{CASE}: {} was stored with clients, but none came back",
            known.0
        );
    };
    let all: Vec<_> = std::iter::once(&clients.current)
        .chain(&clients.retired)
        .collect();
    for c in &all {
        assert!(
            clients
                .by_id(&c.id)
                .is_some_and(|found| found.secret == c.secret),
            "secrets/{CASE}: client {} isn't found by its ID",
            c.id.0
        );
        assert_eq!(
            all.iter().filter(|o| o.id == c.id).count(),
            1,
            "secrets/{CASE}: client {} appears twice",
            c.id.0
        );
    }

    let second = read(secrets, CASE, known).await;
    let ids = |s: &ProviderSecrets| {
        s.clients.as_ref().map(|c| {
            (
                c.current.id.clone(),
                c.retired.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            )
        })
    };
    assert_eq!(
        ids(&first),
        ids(&second),
        "secrets/{CASE}: two reads of {} must agree",
        known.0
    );
    assert!(
        first.keys.keys().eq(second.keys.keys()),
        "secrets/{CASE}: two reads of {} must agree on keys",
        known.0
    );
    first
}

fn no_secret_in_debug(read: &ProviderSecrets, known: &ProviderId) {
    const CASE: &str = "no_secret_in_debug";
    let debug = format!("{read:?}");
    let client_secrets = read.clients.iter().flat_map(|set| {
        std::iter::once(&set.current)
            .chain(&set.retired)
            .filter_map(|c| c.secret.as_ref())
    });
    for (n, secret) in client_secrets.chain(read.keys.values()).enumerate() {
        if secret.0.is_empty() {
            continue;
        }
        assert!(
            !debug.contains(&secret.0),
            "secrets/{CASE}: secret number {n} of {} appears in its Debug output",
            known.0
        );
    }
}

async fn unknown_provider<S: Secrets + ?Sized>(secrets: &S, unknown: &ProviderId) {
    const CASE: &str = "unknown";
    let got = secrets.provider(unknown).await;
    assert!(
        matches!(got, Err(Error::NotFound)),
        "secrets/{CASE}: an unknown provider must be NotFound, got {}",
        match &got {
            Ok(_) => "secrets".to_owned(),
            Err(e) => format!("{e:?}"),
        }
    );
}
