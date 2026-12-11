use super::*;
use crate::{ConnectorConfig, GrantsRepo};
use connector_client::jose::sign;
use connector_client::{GrantId, LocalSigner, Secret, Signer};
use integrations_outbound::parse_user;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde_json::{Value, json};
use sqlx::PgPool;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ISSUER: &str = "https://connect.example.com";
const CLIENT: &str = "macro-test";
const USER: &str = "macro|owner@example.com";

async fn set(signer: &LocalSigner, seq: u64, event: Value) -> Vec<u8> {
    sign(
        signer,
        &json!({"alg": "ES256", "typ": "secevent+jwt", "kid": signer.kid()}),
        &json!({
            "iss": ISSUER, "aud": CLIENT, "iat": 1_700_000_000u64,
            "jti": format!("e{seq}"), "seq": seq, "events": event,
        }),
    )
    .await
    .unwrap()
    .into_bytes()
}

async fn status(pool: &PgPool) -> Option<String> {
    sqlx::query_scalar!("SELECT status FROM connector_grants WHERE grant_id = 'g1'")
        .fetch_optional(pool)
        .await
        .unwrap()
}

/// Each event changes the grant as it says, in the grant's order; one the
/// connector's published keys don't verify changes nothing.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn events_apply_in_order_and_only_when_verified(pool: PgPool) {
    let connector = LocalSigner::generate("connector-1").unwrap();
    let stranger = LocalSigner::generate("connector-1").unwrap();
    let grants = GrantsRepo::new(pool.clone(), cipher());
    grants
        .put(
            &parse_user(USER).unwrap(),
            &GrantId::parse("g1").unwrap(),
            "linear",
            &Secret::new("rt"),
        )
        .await
        .unwrap();
    let config = ConnectorConfig {
        issuer: Url::parse(ISSUER).unwrap(),
        api_url: Url::parse(ISSUER).unwrap(),
        client_id: CLIENT.to_owned(),
        signer: Arc::new(LocalSigner::generate("macro").unwrap()),
        redirect_uri: Url::parse("http://localhost:3000/app/connectors/callback").unwrap(),
        grant_cipher: cipher(),
        authorize_origin: None,
    };
    // The stand-in connector publishes its key at `/jwks.json`.
    let jwks = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/jwks.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "keys": [connector.public_jwk()],
        })))
        .mount(&jwks)
        .await;
    let keys =
        ConnectorKeys::new(Url::parse(&format!("{}/jwks.json", jwks.uri())).unwrap()).unwrap();
    let events = ConnectorEvents::with_keys(
        keys,
        Arc::new(ConnectorAccess::new(
            config,
            grants,
            integrations_outbound::redirects::VendorRedirects::new(
                integrations_outbound::guarded_http::AddressPolicy::AnyAddress,
            )
            .unwrap(),
        )),
    );

    let forged = set(
        &stranger,
        1,
        json!({connector_client::set::NEEDS_REAUTH: {"grant_id": "g1"}}),
    )
    .await;
    assert!(matches!(
        events.receive(&forged).await,
        Err(EventRefusal::Invalid {
            code: "invalid_key"
        })
    ));
    assert_eq!(status(&pool).await.as_deref(), Some("active"));

    let needs = set(
        &connector,
        2,
        json!({connector_client::set::NEEDS_REAUTH: {"grant_id": "g1"}}),
    )
    .await;
    events.receive(&needs).await.unwrap();
    assert_eq!(status(&pool).await.as_deref(), Some("needs_reauth"));

    let late = set(
        &connector,
        1,
        json!({connector_client::set::ACTIVE: {"grant_id": "g1"}}),
    )
    .await;
    events.receive(&late).await.unwrap();
    assert_eq!(status(&pool).await.as_deref(), Some("needs_reauth"));

    let revoked = set(
        &connector,
        3,
        json!({connector_client::set::REVOKED: {"grant_id": "g1", "vendor_revoke": "revoked"}}),
    )
    .await;
    events.receive(&revoked).await.unwrap();
    events.receive(&revoked).await.unwrap();
    assert_eq!(status(&pool).await, None);
}

/// A cipher over an in-memory KMS.
fn cipher() -> macro_kms::DirectCipher<std::sync::Arc<dyn macro_kms::Kms>> {
    macro_kms::DirectCipher::writer(
        std::sync::Arc::new(macro_kms::FakeKms::new()) as std::sync::Arc<dyn macro_kms::Kms>,
        macro_kms::KmsKeyId::new("alias/test".to_owned()).unwrap(),
    )
}

/// With no key set ever fetched (the connector's `/jwks.json` down), an
/// event is refused as a failure, so the connector delivers it again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_the_connectors_keys_an_event_fails_closed(pool: PgPool) {
    let connector = LocalSigner::generate("connector-1").unwrap();
    let jwks = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/jwks.json"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&jwks)
        .await;
    let config = ConnectorConfig {
        issuer: Url::parse(ISSUER).unwrap(),
        api_url: Url::parse(&format!("{}/", jwks.uri())).unwrap(),
        client_id: CLIENT.to_owned(),
        signer: Arc::new(LocalSigner::generate("macro").unwrap()),
        redirect_uri: Url::parse("http://localhost:3000/app/connectors/callback").unwrap(),
        grant_cipher: cipher(),
        authorize_origin: None,
    };
    let events = ConnectorEvents::new(Arc::new(ConnectorAccess::new(
        config,
        GrantsRepo::new(pool, cipher()),
        integrations_outbound::redirects::VendorRedirects::new(
            integrations_outbound::guarded_http::AddressPolicy::AnyAddress,
        )
        .unwrap(),
    )))
    .unwrap();

    let event = set(
        &connector,
        1,
        json!({connector_client::set::NEEDS_REAUTH: {"grant_id": "g1"}}),
    )
    .await;
    assert!(matches!(
        events.receive(&event).await,
        Err(EventRefusal::Failed(_))
    ));
    assert!(
        jwks.received_requests()
            .await
            .unwrap()
            .iter()
            .any(|request| request.url.path() == "/jwks.json")
    );
}
