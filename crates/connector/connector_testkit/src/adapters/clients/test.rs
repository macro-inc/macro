use connector_core::model::{ClientAuth, Secret};

use super::*;

fn issuer() -> Url {
    Url::parse("https://auth.example.com").unwrap()
}

fn client(id: &str) -> OAuthClient {
    OAuthClient {
        id: ClientId(id.into()),
        secret: Some(Secret(format!("{id}-secret"))),
        auth: ClientAuth::Basic,
    }
}

fn ids(clients: Vec<OAuthClient>) -> Vec<String> {
    clients.into_iter().map(|c| c.id.0).collect()
}

#[tokio::test]
async fn all_lists_every_client_that_was_ever_current_oldest_first() {
    let registry = MemClientRegistry::new();
    assert!(registry.all(&issuer()).is_empty());
    registry
        .put_if_absent(&issuer(), client("one"))
        .await
        .unwrap();
    registry
        .put_if_absent(&issuer(), client("loser"))
        .await
        .unwrap();
    registry.replace(&issuer(), client("two"));
    registry.replace(&issuer(), client("three"));
    assert_eq!(ids(registry.all(&issuer())), ["one", "two", "three"]);
}

#[tokio::test]
async fn a_losing_put_stores_nothing() {
    let registry = MemClientRegistry::new();
    registry
        .put_if_absent(&issuer(), client("one"))
        .await
        .unwrap();
    let won = registry
        .put_if_absent(&issuer(), client("loser"))
        .await
        .unwrap();
    assert_eq!(won.id, ClientId("one".into()));
    assert!(
        registry
            .get(&issuer(), &ClientId("loser".into()))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn replacing_with_a_known_id_makes_that_client_current_once() {
    let registry = MemClientRegistry::new();
    registry.replace(&issuer(), client("one"));
    registry.replace(&issuer(), client("two"));
    let mut again = client("one");
    again.secret = Some(Secret("rotated".into()));
    registry.replace(&issuer(), again);
    assert_eq!(ids(registry.all(&issuer())), ["two", "one"]);
    let current = registry.current(&issuer()).await.unwrap().unwrap();
    assert_eq!(current.secret, Some(Secret("rotated".into())));
}
