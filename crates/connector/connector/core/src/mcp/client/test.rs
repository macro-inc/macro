use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio::sync::Barrier;

use super::super::discovery::Discovery;
use super::super::fakes::{CALLBACK, CIMD, ISS, Registry, TestClock, World, u};
use super::*;

async fn metadata(world: &World) -> AuthServerMetadata {
    let clock = Arc::new(TestClock(1_000.into()));
    Discovery::new(clock).auth_server(world, ISS).await.unwrap()
}

#[tokio::test]
async fn two_first_connects_at_once_both_use_the_winner() {
    let world = Arc::new(World::new());
    let registry = Arc::new(Registry::default());
    let auth = Arc::new(metadata(&world).await);
    let barrier = Arc::new(Barrier::new(2));
    let tasks: Vec<_> = (0..2)
        .map(|_| {
            let (world, registry, auth, barrier) = (
                world.clone(),
                registry.clone(),
                auth.clone(),
                barrier.clone(),
            );
            tokio::spawn(async move {
                barrier.wait().await;
                client_for(
                    registry.as_ref(),
                    world.as_ref(),
                    &u(CALLBACK),
                    &auth,
                    false,
                )
                .await
                .unwrap()
            })
        })
        .collect();
    let mut ids = Vec::new();
    for task in tasks {
        ids.push(task.await.unwrap().id);
    }
    assert_eq!(ids[0], ids[1], "both flows use one client");
    let registrations = world.registrations.load(Ordering::SeqCst);
    assert!((1..=2).contains(&registrations), "{registrations}");
    assert_eq!(
        registry.current(&u(ISS)).await.unwrap().map(|c| c.id),
        Some(ids[0].clone())
    );
}

#[tokio::test]
async fn a_current_client_is_reused_and_cimd_needs_none() {
    let world = World::new();
    let registry = Registry::default();
    let operator = OAuthClient {
        id: ClientId("operator-1".into()),
        secret: Some(Secret("x".into())),
        auth: ClientAuth::Post,
    };
    registry.add(ISS, operator, true);
    let auth = metadata(&world).await;
    let client = client_for(&registry, &world, &u(CALLBACK), &auth, false)
        .await
        .unwrap();
    assert_eq!(client.id.0, "operator-1");
    assert_eq!(world.registrations.load(Ordering::SeqCst), 0);

    let mut cimd = auth.clone();
    cimd.client_id_metadata_document_supported = true;
    let client = client_for(&registry, &world, &u(CALLBACK), &cimd, false)
        .await
        .unwrap();
    assert_eq!(
        (client.id.0.as_str(), client.auth, client.secret.is_none()),
        (CIMD, ClientAuth::None, true)
    );
}

#[tokio::test]
async fn registration_refusals_and_outages() {
    for (status, body, want_invalid) in [
        (
            400,
            r#"{"error":"invalid_redirect_uri","error_description":"no"}"#,
            true,
        ),
        (201, r#"{"client_secret":"x"}"#, true),
        (503, "", false),
    ] {
        let mut world = World::new();
        world.routes.insert(
            "POST https://auth.example.com/register".into(),
            (status, body.into()),
        );
        let auth = metadata(&world).await;
        let registry = Registry::default();
        let res = client_for(&registry, &world, &u(CALLBACK), &auth, false).await;
        if want_invalid {
            assert!(matches!(res, Err(Error::Invalid(_))), "{status}: {res:?}");
        } else {
            assert!(matches!(res, Err(Error::Unavailable)), "{status}: {res:?}");
        }
        assert!(
            registry.current(&u(ISS)).await.unwrap().is_none(),
            "nothing saved"
        );
    }
}

#[tokio::test]
async fn a_public_registration_and_a_post_registration() {
    for (answer, want) in [
        (r#"{"client_id":"pub"}"#, ClientAuth::None),
        (
            r#"{"client_id":"p","client_secret":"s","token_endpoint_auth_method":"client_secret_post"}"#,
            ClientAuth::Post,
        ),
        (
            r#"{"client_id":"b","client_secret":"s"}"#,
            ClientAuth::Basic,
        ),
    ] {
        let mut world = World::new();
        world.routes.insert(
            "POST https://auth.example.com/register".into(),
            (201, answer.into()),
        );
        let auth = metadata(&world).await;
        let client = client_for(&Registry::default(), &world, &u(CALLBACK), &auth, false)
            .await
            .unwrap();
        assert_eq!(client.auth, want, "{answer}");
    }
}

#[tokio::test]
async fn the_issuing_client_is_looked_up_by_id() {
    let registry = Registry::default();
    let old = OAuthClient {
        id: ClientId("old".into()),
        secret: Some(Secret("s".into())),
        auth: ClientAuth::Basic,
    };
    registry.add(ISS, old, false);
    let found = issuing_client(&registry, ISS, &ClientId("old".into()))
        .await
        .unwrap();
    assert_eq!(found.map(|c| c.id.0), Some("old".to_owned()));
    let gone = issuing_client(&registry, ISS, &ClientId("new".into()))
        .await
        .unwrap();
    assert!(gone.is_none());
    let cimd = issuing_client(&registry, ISS, &ClientId(CIMD.into()))
        .await
        .unwrap();
    assert_eq!(cimd.map(|c| c.auth), Some(ClientAuth::None));
}

#[tokio::test]
async fn a_migrated_per_customer_document_is_a_public_client() {
    let registry = Registry::default();
    let partitioned = "https://connect.macro.com/v1/oauth/clients/0123456789abcdef0123456789abcdef/client-metadata.json";
    let found = issuing_client(&registry, ISS, &ClientId(partitioned.into()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id.0, partitioned, "the exact stored client ID");
    assert_eq!(
        (found.auth, found.secret.is_none()),
        (ClientAuth::None, true)
    );

    for not_ours in [
        "https://connect.macro.com/v1/oauth/clients/0123456789ABCDEF0123456789abcdef/client-metadata.json",
        "https://connect.macro.com/v1/oauth/clients/0123456789abcdef/client-metadata.json",
        "https://connect.macro.com/v1/oauth/clients/0123456789abcdef0123456789abcdef0/client-metadata.json",
        "https://connect.macro.com/v1/oauth/clients/0123456789abcdef0123456789abcdeg/client-metadata.json",
        "https://connect.macro.com/v1/oauth/clients/0123456789abcdef0123456789abcdef/x/client-metadata.json",
        "http://connect.macro.com/v1/oauth/clients/0123456789abcdef0123456789abcdef/client-metadata.json",
        "https://connect.macro.com/v1/oauth/client-metadata.json?x=1",
    ] {
        let found = issuing_client(&registry, ISS, &ClientId(not_ours.into()))
            .await
            .unwrap();
        assert!(
            found.is_none(),
            "{not_ours}: looked up in the registry, not found"
        );
    }
}
