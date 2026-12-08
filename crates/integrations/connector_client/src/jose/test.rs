use super::*;
use crate::signer::LocalSigner;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};

/// Whether `token` verifies under `jwk`, by `jsonwebtoken`.
fn verifies(token: &str, jwk: &Jwk) -> bool {
    let key = DecodingKey::from_ec_components(&jwk.x, &jwk.y).expect("a key");
    let mut validation = Validation::new(Algorithm::ES256);
    validation.validate_exp = false;
    validation.required_spec_claims.clear();
    decode::<serde_json::Value>(token, &key, &validation).is_ok()
}

#[derive(Serialize)]
struct Claims {
    sub: &'static str,
}

/// A JWS this module signs verifies with the signer's public JWK, and only
/// unaltered.
#[tokio::test]
async fn a_signed_jws_verifies_with_its_jwk_and_not_when_altered() {
    let signer = LocalSigner::generate("k1").expect("a key");
    let token = sign(
        &signer,
        &serde_json::json!({"alg": "ES256"}),
        &Claims { sub: "a" },
    )
    .await
    .expect("signed");
    assert!(verifies(&token, signer.public_jwk()));

    let other = LocalSigner::generate("k2").expect("a key");
    assert!(!verifies(&token, other.public_jwk()));

    let mut parts: Vec<&str> = token.split('.').collect();
    let forged = URL_SAFE_NO_PAD.encode(br#"{"sub":"b"}"#);
    parts[1] = &forged;
    let forged = parts.join(".");
    assert!(!verifies(&forged, signer.public_jwk()));
}

#[test]
fn a_jwk_that_is_not_p256_is_refused() {
    let signer = LocalSigner::generate("k").expect("a key");
    let mut jwk = signer.public_jwk().clone();
    jwk.crv = "P-384".into();
    assert_eq!(jwk.public_key(), Err(JoseError::Key));
    let mut jwk = signer.public_jwk().clone();
    jwk.x = "AAAA".into();
    assert_eq!(jwk.public_key(), Err(JoseError::Key));
}
