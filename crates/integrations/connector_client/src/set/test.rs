use serde_json::{Value, json};

use super::*;
use crate::jose::sign;
use crate::signer::{LocalSigner, Signer};

const ISSUER: &str = "https://connect.example.com";
const CLIENT: &str = "macro-test";

fn header(kid: &str) -> Value {
    json!({"alg": "ES256", "typ": "secevent+jwt", "kid": kid})
}

fn claims(events: Value) -> Value {
    json!({
        "iss": ISSUER,
        "aud": CLIENT,
        "iat": 1_700_000_000u64,
        "jti": "e1",
        "seq": 7,
        "events": events,
    })
}

/// A verifier with the connector's published set: `signer`'s key.
struct Published {
    verifier: SetVerifier,
    keys: JwkSet,
}

impl Published {
    fn verify(&self, body: &[u8]) -> Result<SecurityEvent, SetError> {
        self.verifier.verify(&self.keys, body)
    }
}

fn published(jwks: Value) -> JwkSet {
    serde_json::from_value(jwks).expect("a JWK set")
}

fn verifier(signer: &LocalSigner) -> Published {
    let mut jwk = serde_json::to_value(signer.public_jwk()).expect("a JWK");
    jwk["alg"] = json!("ES256");
    Published {
        verifier: SetVerifier::new(ISSUER, CLIENT),
        keys: published(json!({ "keys": [jwk] })),
    }
}

async fn set(signer: &LocalSigner, header: Value, claims: Value) -> Vec<u8> {
    sign(signer, &header, &claims)
        .await
        .expect("signed")
        .into_bytes()
}

#[tokio::test]
async fn each_grant_event_is_read() {
    let signer = LocalSigner::generate("connector-1").expect("a key");
    let verifier = verifier(&signer);
    for (events, expected) in [
        (
            json!({NEEDS_REAUTH: {"grant_id": "g1"}}),
            GrantEvent::NeedsReauth,
        ),
        (json!({ACTIVE: {"grant_id": "g1"}}), GrantEvent::Active),
        (
            json!({REVOKED: {"grant_id": "g1", "vendor_revoke": "failed"}}),
            GrantEvent::Revoked {
                vendor_revoke: VendorRevoke::Failed,
            },
        ),
    ] {
        let body = set(&signer, header("connector-1"), claims(events)).await;
        assert_eq!(
            verifier.verify(&body),
            Ok(SecurityEvent {
                jti: "e1".into(),
                seq: 7,
                iat: 1_700_000_000,
                grant_id: GrantId::parse("g1").expect("an id"),
                event: expected,
            })
        );
    }
}

#[tokio::test]
async fn a_set_is_refused_with_the_rfc_8935_code_that_fits() {
    let signer = LocalSigner::generate("connector-1").expect("a key");
    let stranger = LocalSigner::generate("connector-1").expect("a key");
    let verifier = verifier(&signer);
    let event = || json!({ACTIVE: {"grant_id": "g1"}});

    let unknown_kid = set(&signer, header("connector-2"), claims(event())).await;
    assert_eq!(verifier.verify(&unknown_kid), Err(SetError::InvalidKey));

    let forged = set(&stranger, header("connector-1"), claims(event())).await;
    assert_eq!(verifier.verify(&forged), Err(SetError::InvalidKey));

    let mut other_issuer = claims(event());
    other_issuer["iss"] = json!("https://evil.example.com");
    let body = set(&signer, header("connector-1"), other_issuer).await;
    assert_eq!(verifier.verify(&body), Err(SetError::InvalidIssuer));

    let mut other_client = claims(event());
    other_client["aud"] = json!(["macro-prod"]);
    let body = set(&signer, header("connector-1"), other_client).await;
    assert_eq!(verifier.verify(&body), Err(SetError::InvalidAudience));

    let two = claims(json!({ACTIVE: {"grant_id": "g1"}, NEEDS_REAUTH: {"grant_id": "g1"}}));
    let body = set(&signer, header("connector-1"), two).await;
    assert_eq!(verifier.verify(&body), Err(SetError::InvalidRequest));

    let unknown = claims(json!({"https://example.com/other": {"grant_id": "g1"}}));
    let body = set(&signer, header("connector-1"), unknown).await;
    assert_eq!(verifier.verify(&body), Err(SetError::InvalidRequest));

    let plain_jwt = json!({"alg": "ES256", "typ": "JWT", "kid": "connector-1"});
    let body = set(&signer, plain_jwt, claims(event())).await;
    assert_eq!(verifier.verify(&body), Err(SetError::InvalidRequest));

    assert_eq!(verifier.verify(b"not.a.jws"), Err(SetError::InvalidRequest));
    assert_eq!(SetError::InvalidKey.code(), "invalid_key");
}

#[tokio::test]
async fn an_audience_list_naming_the_client_is_accepted() {
    let signer = LocalSigner::generate("connector-1").expect("a key");
    let mut listed = claims(json!({ACTIVE: {"grant_id": "g1"}}));
    listed["aud"] = json!(["other", CLIENT]);
    let body = set(&signer, header("connector-1"), listed).await;
    assert!(verifier(&signer).verify(&body).is_ok());
}

/// Only ES256 verifies: a token under another algorithm, or a published key
/// of another type under the token's `kid`, is refused by `jsonwebtoken`.
#[tokio::test]
async fn another_algorithm_or_key_type_is_refused() {
    let signer = LocalSigner::generate("connector-1").expect("a key");
    let verifier = verifier(&signer);
    let event = json!({ACTIVE: {"grant_id": "g1"}});

    // An HS256 token whose kid names the connector's key.
    let hs256 = jsonwebtoken::encode(
        &jsonwebtoken::Header {
            alg: jsonwebtoken::Algorithm::HS256,
            typ: Some("secevent+jwt".into()),
            kid: Some("connector-1".into()),
            ..Default::default()
        },
        &claims(event.clone()),
        &jsonwebtoken::EncodingKey::from_secret(b"guessable"),
    )
    .expect("a token");
    assert_eq!(verifier.verify(hs256.as_bytes()), Err(SetError::InvalidKey));

    // A symmetric key published under the kid an ES256 token names.
    let octet = Published {
        verifier: SetVerifier::new(ISSUER, CLIENT),
        keys: published(
            json!({ "keys": [{"kty": "oct", "kid": "connector-1", "k": "Z3Vlc3NhYmxl"}] }),
        ),
    };
    let body = set(&signer, header("connector-1"), claims(event)).await;
    assert_eq!(octet.verify(&body), Err(SetError::InvalidKey));
}
