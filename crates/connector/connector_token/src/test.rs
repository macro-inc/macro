//! Minting, verifying and every refusal.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use p256::ecdsa::SigningKey;
use p256::ecdsa::signature::Signer as _;
use p256::pkcs8::DecodePrivateKey;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    Claims, Issue, KeyError, MAX_LIFETIME_SECS, MintError, PemSigner, PublicKey, SignError, Signer,
    Verifier, VerifyError, der_signature_to_raw, generate_keypair, mint,
};

const ISSUER: &str = "authentication-service-test.example.com";
const AUDIENCE: &str = "connector-service-test";
const NOW: u64 = 1_800_000_000;
const USER: &str = "macro|someone@example.com";

struct Key {
    kid: &'static str,
    private_pem: String,
    public: PublicKey,
}

fn key(kid: &'static str) -> Key {
    let pair = generate_keypair().expect("a key pair");
    Key {
        kid,
        private_pem: pair.private_pem.to_string(),
        public: PublicKey {
            kid: kid.into(),
            pem: pair.public_pem,
        },
    }
}

fn signer(key: &Key) -> PemSigner {
    PemSigner::from_pkcs8_pem(key.kid, &key.private_pem).expect("a signer")
}

fn verifier(keys: &[&Key]) -> Verifier {
    let public: Vec<PublicKey> = keys.iter().map(|k| k.public.clone()).collect();
    Verifier::new(ISSUER, AUDIENCE, &public).expect("a verifier")
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER)
        .expect("a user ID")
        .into_owned()
}

fn issue() -> Issue {
    Issue {
        issuer: ISSUER.into(),
        audience: AUDIENCE.into(),
        user: user(),
        agent_id: Some(Uuid::now_v7()),
        agent_session_id: None,
        routine_id: Some(Uuid::now_v7()),
        ttl_secs: MAX_LIFETIME_SECS,
    }
}

async fn minted(key: &Key) -> (Claims, String) {
    let claims = Claims::issue(issue(), NOW).expect("claims");
    let token = mint(&signer(key), &claims).await.expect("a token");
    (claims, token)
}

/// A token over any header and claims, signed by `key` as ES256.
fn forge(key: &Key, header: &Value, claims: &Value) -> String {
    let input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );
    let signing = SigningKey::from_pkcs8_pem(&key.private_pem).expect("a key");
    let signature: p256::ecdsa::Signature = signing.sign(input.as_bytes());
    format!("{input}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
}

fn header(kid: &str) -> Value {
    json!({ "alg": "ES256", "typ": "JWT", "kid": kid })
}

fn claims_json() -> Value {
    json!({
        "iss": ISSUER,
        "sub": USER,
        "aud": AUDIENCE,
        "iat": NOW,
        "exp": NOW + 300,
        "jti": Uuid::now_v7(),
    })
}

fn with(mut claims: Value, field: &str, value: Value) -> Value {
    claims[field] = value;
    claims
}

fn without(mut claims: Value, field: &str) -> Value {
    claims.as_object_mut().expect("an object").remove(field);
    claims
}

#[tokio::test]
async fn a_minted_token_round_trips() {
    let k = key("k1");
    let (claims, token) = minted(&k).await;
    let verified = verifier(&[&k]).verify(&token, NOW + 10).expect("verifies");
    assert_eq!(verified, claims);
    assert_eq!(verified.sub, user());
    assert_eq!(claims.jti.get_version_num(), 7);
}

#[tokio::test]
async fn the_header_names_es256_and_the_kid() {
    let k = key("k1");
    let (_, token) = minted(&k).await;
    let header = jsonwebtoken::decode_header(&token).expect("a header");
    assert_eq!(header.alg, jsonwebtoken::Algorithm::ES256);
    assert_eq!(header.kid.as_deref(), Some("k1"));
}

#[tokio::test]
async fn optional_claims_are_left_out_when_absent() {
    let k = key("k1");
    let claims = Claims::issue(
        Issue {
            agent_id: None,
            routine_id: None,
            ..issue()
        },
        NOW,
    )
    .expect("claims");
    let token = mint(&signer(&k), &claims).await.expect("a token");
    let body = token.split('.').nth(1).expect("claims part");
    let body: Value =
        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).expect("base64")).expect("json");
    assert!(body.get("agent_id").is_none());
    assert!(body.get("routine_id").is_none());
    assert_eq!(verifier(&[&k]).verify(&token, NOW), Ok(claims));
}

#[tokio::test]
async fn rotation_verifies_both_kids_and_drops_the_removed_one() {
    let (old, new) = (key("old"), key("new"));
    let (_, old_token) = minted(&old).await;
    let (_, new_token) = minted(&new).await;

    let both = verifier(&[&old, &new]);
    assert!(both.verify(&old_token, NOW).is_ok());
    assert!(both.verify(&new_token, NOW).is_ok());

    let only_new = verifier(&[&new]);
    assert_eq!(
        only_new.verify(&old_token, NOW),
        Err(VerifyError::UnknownKid)
    );
    assert!(only_new.verify(&new_token, NOW).is_ok());
}

#[tokio::test]
async fn refuses_a_signature_by_another_key_under_a_known_kid() {
    let (k, impostor) = (key("k1"), key("k1"));
    let (_, token) = minted(&impostor).await;
    assert_eq!(
        verifier(&[&k]).verify(&token, NOW),
        Err(VerifyError::Signature)
    );
}

#[tokio::test]
async fn refuses_tampered_claims() {
    let k = key("k1");
    let (_, token) = minted(&k).await;
    let mut parts: Vec<&str> = token.split('.').collect();
    let other = URL_SAFE_NO_PAD
        .encode(with(claims_json(), "sub", json!("macro|other@example.com")).to_string());
    parts[1] = &other;
    assert_eq!(
        verifier(&[&k]).verify(&parts.join("."), NOW),
        Err(VerifyError::Signature)
    );
}

#[test]
fn refuses_alg_none() {
    let k = key("k1");
    let token = format!(
        "{}.{}.",
        URL_SAFE_NO_PAD.encode(json!({ "alg": "none", "kid": "k1" }).to_string()),
        URL_SAFE_NO_PAD.encode(claims_json().to_string())
    );
    assert_eq!(
        verifier(&[&k]).verify(&token, NOW),
        Err(VerifyError::Algorithm)
    );
}

#[test]
fn refuses_hs256_even_keyed_with_the_public_pem() {
    let k = key("k1");
    // The classic confusion: HMAC with the verifier's public key as secret.
    let header = jsonwebtoken::Header {
        kid: Some("k1".into()),
        ..jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256)
    };
    let token = jsonwebtoken::encode(
        &header,
        &claims_json(),
        &jsonwebtoken::EncodingKey::from_secret(k.public.pem.as_bytes()),
    )
    .expect("an HS256 token");
    assert_eq!(
        verifier(&[&k]).verify(&token, NOW),
        Err(VerifyError::Algorithm)
    );
}

#[test]
fn refuses_other_asymmetric_algorithms() {
    let k = key("k1");
    for alg in ["RS256", "ES384", "PS256", "EdDSA"] {
        let token = forge(&k, &json!({ "alg": alg, "kid": "k1" }), &claims_json());
        assert_eq!(
            verifier(&[&k]).verify(&token, NOW),
            Err(VerifyError::Algorithm),
            "{alg}"
        );
    }
}

#[test]
fn refuses_a_missing_or_unknown_kid() {
    let k = key("k1");
    let v = verifier(&[&k]);
    let no_kid = forge(&k, &json!({ "alg": "ES256" }), &claims_json());
    assert_eq!(v.verify(&no_kid, NOW), Err(VerifyError::MissingKid));
    let unknown = forge(&k, &header("k2"), &claims_json());
    assert_eq!(v.verify(&unknown, NOW), Err(VerifyError::UnknownKid));
}

#[test]
fn refuses_a_wrong_or_missing_audience() {
    let k = key("k1");
    let v = verifier(&[&k]);
    let h = header("k1");
    for claims in [
        with(claims_json(), "aud", json!("connector-service-prod")),
        with(claims_json(), "aud", json!(["connector-service-prod"])),
        // One audience only, as a string.
        with(
            claims_json(),
            "aud",
            json!([AUDIENCE, "connector-service-prod"]),
        ),
        without(claims_json(), "aud"),
    ] {
        assert_eq!(
            v.verify(&forge(&k, &h, &claims), NOW),
            Err(VerifyError::Audience),
            "{claims}"
        );
    }
}

#[test]
fn refuses_a_wrong_or_missing_issuer() {
    let k = key("k1");
    let v = verifier(&[&k]);
    let h = header("k1");
    for claims in [
        with(claims_json(), "iss", json!("someone-else")),
        without(claims_json(), "iss"),
    ] {
        assert_eq!(
            v.verify(&forge(&k, &h, &claims), NOW),
            Err(VerifyError::Issuer),
            "{claims}"
        );
    }
}

#[test]
fn refuses_an_expired_token() {
    let k = key("k1");
    let token = forge(&k, &header("k1"), &claims_json());
    let v = verifier(&[&k]);
    let exp = NOW + 300;
    assert!(v.verify(&token, exp + crate::CLOCK_SKEW_SECS - 1).is_ok());
    assert_eq!(
        v.verify(&token, exp + crate::CLOCK_SKEW_SECS),
        Err(VerifyError::Expired)
    );
}

#[test]
fn refuses_a_token_issued_in_the_future() {
    let k = key("k1");
    let token = forge(&k, &header("k1"), &claims_json());
    let v = verifier(&[&k]);
    assert!(v.verify(&token, NOW - crate::CLOCK_SKEW_SECS).is_ok());
    assert_eq!(
        v.verify(&token, NOW - crate::CLOCK_SKEW_SECS - 1),
        Err(VerifyError::IssuedInFuture)
    );
}

#[test]
fn refuses_a_lifetime_over_the_maximum() {
    let k = key("k1");
    let claims = with(claims_json(), "exp", json!(NOW + MAX_LIFETIME_SECS + 1));
    assert_eq!(
        verifier(&[&k]).verify(&forge(&k, &header("k1"), &claims), NOW),
        Err(VerifyError::Lifetime)
    );
}

#[test]
fn refuses_a_bad_or_missing_subject() {
    let k = key("k1");
    let v = verifier(&[&k]);
    let h = header("k1");
    for claims in [
        with(claims_json(), "sub", json!("someone@example.com")),
        with(claims_json(), "sub", json!("macro|not-an-email")),
        without(claims_json(), "sub"),
    ] {
        assert_eq!(
            v.verify(&forge(&k, &h, &claims), NOW),
            Err(VerifyError::Subject),
            "{claims}"
        );
    }
}

#[test]
fn restricted_kids_verify_only_the_subjects_they_allow() {
    let (test, other) = (key("test-1"), key("k1"));
    let v = verifier(&[&test, &other]).restrict_kids("test-", |sub| sub.ends_with("@example.com"));
    let for_user = |user: &str| with(claims_json(), "sub", json!(user));

    let allowed = v.verify(&forge(&test, &header("test-1"), &for_user(USER)), NOW);
    assert_eq!(
        allowed.map(|claims| claims.sub.to_string()),
        Ok(USER.to_owned())
    );
    assert_eq!(
        v.verify(
            &forge(
                &test,
                &header("test-1"),
                &for_user("macro|someone@macro.example")
            ),
            NOW
        ),
        Err(VerifyError::Subject)
    );
    // Unrestricted kids are unaffected.
    assert!(
        v.verify(
            &forge(
                &other,
                &header("k1"),
                &for_user("macro|someone@macro.example")
            ),
            NOW
        )
        .is_ok()
    );
}

#[test]
fn refuses_missing_times_or_id() {
    let k = key("k1");
    let v = verifier(&[&k]);
    let h = header("k1");
    for claims in [
        without(claims_json(), "iat"),
        without(claims_json(), "exp"),
        without(claims_json(), "jti"),
        with(claims_json(), "jti", json!("not-a-uuid")),
        with(claims_json(), "exp", json!(NOW)),
    ] {
        assert_eq!(
            v.verify(&forge(&k, &h, &claims), NOW),
            Err(VerifyError::Malformed),
            "{claims}"
        );
    }
}

#[test]
fn refuses_garbage() {
    let k = key("k1");
    let v = verifier(&[&k]);
    for token in ["", "a", "a.b", "a.b.c", "....", "not a token"] {
        assert_eq!(v.verify(token, NOW), Err(VerifyError::Malformed), "{token}");
    }
}

#[test]
fn issue_refuses_a_lifetime_out_of_range() {
    for ttl_secs in [0, MAX_LIFETIME_SECS + 1] {
        assert!(matches!(
            Claims::issue(
                Issue {
                    ttl_secs,
                    ..issue()
                },
                NOW
            ),
            Err(MintError::Lifetime)
        ));
    }
}

#[tokio::test]
async fn mint_refuses_claims_living_too_long() {
    let k = key("k1");
    let mut claims = Claims::issue(issue(), NOW).expect("claims");
    claims.exp = claims.iat + MAX_LIFETIME_SECS + 1;
    assert!(matches!(
        mint(&signer(&k), &claims).await,
        Err(MintError::Lifetime)
    ));
}

#[test]
fn verifier_refuses_unusable_configuration() {
    let k = key("k1");
    let keys = [k.public.clone()];
    assert!(matches!(
        Verifier::new("", AUDIENCE, &keys),
        Err(KeyError::Empty("issuer"))
    ));
    assert!(matches!(
        Verifier::new(ISSUER, "", &keys),
        Err(KeyError::Empty("audience"))
    ));
    assert!(matches!(
        Verifier::new(ISSUER, AUDIENCE, &[]),
        Err(KeyError::NoKeys)
    ));
    assert!(matches!(
        Verifier::new(ISSUER, AUDIENCE, &[k.public.clone(), k.public.clone()]),
        Err(KeyError::DuplicateKid(_))
    ));
    let empty_kid = PublicKey {
        kid: String::new(),
        ..k.public.clone()
    };
    assert!(matches!(
        Verifier::new(ISSUER, AUDIENCE, &[empty_kid]),
        Err(KeyError::EmptyKid)
    ));
    let not_a_key = PublicKey {
        kid: "k2".into(),
        pem: "-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n".into(),
    };
    assert!(matches!(
        Verifier::new(ISSUER, AUDIENCE, &[not_a_key]),
        Err(KeyError::Public { .. })
    ));
    // The private PEM is not a public key.
    let private = PublicKey {
        kid: "k3".into(),
        pem: k.private_pem.clone(),
    };
    assert!(matches!(
        Verifier::new(ISSUER, AUDIENCE, &[private]),
        Err(KeyError::Public { .. })
    ));
}

#[test]
fn signer_refuses_an_empty_kid_or_a_bad_key() {
    let k = key("k1");
    assert!(matches!(
        PemSigner::from_pkcs8_pem("", &k.private_pem),
        Err(KeyError::EmptyKid)
    ));
    assert!(matches!(
        PemSigner::from_pkcs8_pem("k1", &k.public.pem),
        Err(KeyError::Private)
    ));
}

#[test]
fn keygen_writes_pems_and_debug_hides_the_private_key() {
    let pair = generate_keypair().expect("a pair");
    assert!(PemSigner::from_pkcs8_pem("k1", &pair.private_pem).is_ok());
    let public = PublicKey {
        kid: "k1".into(),
        pem: pair.public_pem.clone(),
    };
    assert!(Verifier::new(ISSUER, AUDIENCE, &[public]).is_ok());
    assert!(!format!("{pair:?}").contains(pair.private_pem.as_str()));
    let other = generate_keypair().expect("another pair");
    assert_ne!(pair.public_pem, other.public_pem);
}

/// A KMS-shaped signer: answers DER, as KMS `Sign` does.
struct DerSigner(SigningKey);

impl Signer for DerSigner {
    fn kid(&self) -> &str {
        "kms"
    }

    async fn sign(&self, input: &[u8]) -> Result<[u8; 64], SignError> {
        let signature: p256::ecdsa::Signature = self.0.sign(input);
        der_signature_to_raw(signature.to_der().as_bytes())
    }
}

#[tokio::test]
async fn a_der_signer_converted_to_raw_verifies() {
    let k = key("kms");
    let signing = SigningKey::from_pkcs8_pem(&k.private_pem).expect("a key");
    let claims = Claims::issue(issue(), NOW).expect("claims");
    let token = mint(&DerSigner(signing), &claims).await.expect("a token");
    assert_eq!(verifier(&[&k]).verify(&token, NOW), Ok(claims));
    assert!(matches!(
        der_signature_to_raw(&[0x30, 0x01, 0x00]),
        Err(SignError::Der)
    ));
}
