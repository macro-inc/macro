use chrono::{TimeZone, Utc};
use macro_kms::{FakeKms, KmsError};
use uuid::Uuid;

use super::{OldSeal, OpenError, derived_id, grant_aad};
use crate::fixtures::{MACRO, grant_json, id, seal_old, seal_old_with_aad};

fn plaintext() -> Vec<u8> {
    let at = Utc.with_ymd_and_hms(2026, 12, 6, 12, 0, 0).single();
    grant_json("access-1", Some("refresh-1"), "Bearer", at, &["a", "b"])
}

#[tokio::test]
async fn opens_a_grant_sealed_the_connect_way() {
    let kms = FakeKms::new();
    let envelope = seal_old(&kms, MACRO, id(1), &plaintext()).await;
    let seal = OldSeal::new(kms);
    let data = seal
        .open_grant(MACRO, id(1), &envelope)
        .await
        .expect("opens");
    assert_eq!(data.access_token.0, "access-1");
    assert_eq!(
        data.refresh_token.map(|s| s.0).as_deref(),
        Some("refresh-1")
    );
    assert_eq!(data.token_type, "Bearer");
    assert_eq!(
        data.expires_at,
        Utc.with_ymd_and_hms(2026, 12, 6, 12, 0, 0).single()
    );
    assert_eq!(data.scopes, ["a", "b"]);
}

#[tokio::test]
async fn sends_kms_connects_exact_context() {
    let kms = std::sync::Arc::new(FakeKms::new());
    let envelope = seal_old(&kms, MACRO, id(1), &plaintext()).await;
    let seal = OldSeal::new(kms.clone());
    seal.open_grant(MACRO, id(1), &envelope)
        .await
        .expect("opens");
    let decrypt = kms.calls().pop().expect("a decrypt call");
    assert_eq!(decrypt.key_id, crate::fixtures::OLD_KEY);
    assert_eq!(
        decrypt.encryption_context,
        std::collections::HashMap::from([
            ("customer_id".to_owned(), MACRO.to_string()),
            ("connection_id".to_owned(), id(1).to_string()),
        ])
    );
}

#[tokio::test]
async fn another_rows_binding_is_refused() {
    let kms = FakeKms::new();
    let envelope = seal_old(&kms, MACRO, id(1), &plaintext()).await;
    let seal = OldSeal::new(kms);
    let err = seal
        .open_grant(MACRO, id(2), &envelope)
        .await
        .expect_err("bound to row 1");
    assert_eq!(err, OpenError::Refused);
}

#[tokio::test]
async fn a_wrong_aad_is_refused() {
    let kms = FakeKms::new();
    // The KMS context is right; only the AES-GCM associated data differs.
    let wrong = format!("connect-grant-v1:{MACRO}:{}", id(2));
    let envelope = seal_old_with_aad(&kms, MACRO, id(1), &wrong, &plaintext()).await;
    let seal = OldSeal::new(kms);
    let err = seal
        .open_grant(MACRO, id(1), &envelope)
        .await
        .expect_err("wrong aad");
    assert_eq!(err, OpenError::Refused);
}

#[tokio::test]
async fn a_tampered_ciphertext_is_refused() {
    let kms = FakeKms::new();
    let mut envelope = seal_old(&kms, MACRO, id(1), &plaintext()).await;
    envelope.ciphertext[0] ^= 1;
    let seal = OldSeal::new(kms);
    let err = seal
        .open_grant(MACRO, id(1), &envelope)
        .await
        .expect_err("tampered");
    assert_eq!(err, OpenError::Refused);
}

#[tokio::test]
async fn an_unknown_version_or_short_nonce_is_malformed() {
    let kms = FakeKms::new();
    let envelope = seal_old(&kms, MACRO, id(1), &plaintext()).await;
    let seal = OldSeal::new(kms);
    let mut v2 = envelope.clone();
    v2.encryption_version = 2;
    assert_eq!(
        seal.open_grant(MACRO, id(1), &v2).await.err(),
        Some(OpenError::Malformed)
    );
    let mut short = envelope;
    short.nonce.pop();
    assert_eq!(
        seal.open_grant(MACRO, id(1), &short).await.err(),
        Some(OpenError::Malformed)
    );
}

#[tokio::test]
async fn kms_outage_is_unavailable_not_refused() {
    let kms = FakeKms::new();
    let envelope = seal_old(&kms, MACRO, id(1), &plaintext()).await;
    kms.fail_next(KmsError::unavailable());
    let seal = OldSeal::new(kms);
    let err = seal
        .open_grant(MACRO, id(1), &envelope)
        .await
        .expect_err("outage");
    assert_eq!(err, OpenError::Unavailable);
}

#[tokio::test]
async fn a_plaintext_that_isnt_grant_data_is_refused() {
    let kms = FakeKms::new();
    let envelope = seal_old(&kms, MACRO, id(1), b"{\"nope\":1}").await;
    let seal = OldSeal::new(kms);
    let err = seal
        .open_grant(MACRO, id(1), &envelope)
        .await
        .expect_err("not GrantData");
    assert_eq!(err, OpenError::BadPlaintext);
}

#[tokio::test]
async fn opens_a_dcr_client_secret_under_the_client_binding() {
    let kms = FakeKms::new();
    let old = crate::fixtures::dcr_client(
        &kms,
        "https://auth.example.com",
        "https://connect.macro.com/v1/oauth/callback",
        "dcr-1",
        Some("dcr-secret"),
        false,
    )
    .await;
    let seal = OldSeal::new(kms);
    let secret = seal
        .open_client_secret(
            &old.issuer,
            &old.redirect_uri,
            old.secret.as_ref().expect("sealed"),
        )
        .await
        .expect("opens");
    assert_eq!(secret.0, "dcr-secret");
}

#[test]
fn bindings_match_connects_strings() {
    let customer = Uuid::from_u128(1);
    let connection = Uuid::from_u128(2);
    assert_eq!(
        grant_aad(customer, connection),
        b"connect-grant-v1:00000000-0000-0000-0000-000000000001:00000000-0000-0000-0000-000000000002"
    );
    // SHA-256("a\0b")[..16] as a UUID (Connect's `state_context`), computed
    // with Python's hashlib.
    assert_eq!(
        derived_id("a\0b").to_string(),
        "59b271ae-1bbc-b1d3-1d41-929817f4b16f"
    );
}
