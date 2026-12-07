use std::collections::HashMap;
use std::sync::Arc;

use crate::context::EncryptionContext;
use crate::data_key::DataKey;
use crate::error::{CipherError, KmsError};
use crate::fake::{FakeKms, KmsCall, KmsOperation};
use crate::kms::Kms;
use crate::purpose::{ContextKey, Purpose};
use crate::secret::Plaintext;
use crate::types::{AeadCiphertext, KmsCiphertext, KmsKeyId, SchemeVersion};

use super::{EnvelopeCipher, SealedEnvelope};

const OAUTH_CONNECTION: Purpose = Purpose::new("oauth-connection");
const OWNER: ContextKey = ContextKey::new("owner");
const VERSION: SchemeVersion = SchemeVersion::new(1);

fn alice() -> EncryptionContext {
    EncryptionContext::new(
        OAUTH_CONNECTION,
        VERSION,
        &[(OWNER, "macro|alice@example.com")],
    )
    .unwrap()
}

#[tokio::test]
async fn an_envelope_round_trips_with_the_exact_kms_parameters() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::writer(
        kms.clone(),
        KmsKeyId::new("alias/oauth".to_owned()).unwrap(),
    );
    let context = EncryptionContext::new(
        OAUTH_CONNECTION,
        VERSION,
        &[(OWNER, "macro|alice@example.com")],
    )
    .unwrap();

    let sealed = cipher
        .seal(&context, &Plaintext::new(b"refresh-token".to_vec()))
        .await
        .unwrap();
    let opened = cipher.open(&context, &sealed).await.unwrap();

    assert_eq!(opened.expose(), b"refresh-token");
    assert_eq!(sealed.version, SchemeVersion::new(1));
    assert_eq!(sealed.kms_key_id.as_str(), "alias/oauth");
    let oauth_context = HashMap::from([
        ("macro:purpose".to_owned(), "oauth-connection".to_owned()),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
        (
            "macro:owner".to_owned(),
            "macro|alice@example.com".to_owned(),
        ),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::GenerateDataKey,
                key_id: "alias/oauth".to_owned(),
                encryption_context: oauth_context.clone(),
            },
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: "alias/oauth".to_owned(),
                encryption_context: oauth_context,
            },
        ]
    );
}

#[tokio::test]
async fn an_envelope_binds_the_contexts_associated_data() {
    let kms = Arc::new(FakeKms::new());
    let key = KmsKeyId::new("alias/oauth".to_owned()).unwrap();
    let cipher = EnvelopeCipher::writer(kms.clone(), key.clone());
    let context = alice();
    let sealed = cipher
        .seal(&context, &Plaintext::new(b"refresh-token".to_vec()))
        .await
        .unwrap();

    let data_key = kms
        .decrypt(&key, &sealed.encrypted_data_key, &context)
        .await
        .unwrap();
    let data_key = DataKey::from_bytes(data_key.expose()).unwrap();
    let opened = data_key
        .open(
            &context.associated_data(),
            &sealed.nonce,
            &sealed.ciphertext,
        )
        .unwrap();
    let without_context = data_key.open(b"", &sealed.nonce, &sealed.ciphertext);

    assert_eq!(opened.expose(), b"refresh-token");
    assert!(matches!(without_context, Err(CipherError::Open)));
}

#[tokio::test]
async fn an_unmigrated_envelope_binds_exactly_the_associated_data_it_was_given() {
    let kms = Arc::new(FakeKms::new());
    let key = KmsKeyId::new("alias/legacy".to_owned()).unwrap();
    let cipher = EnvelopeCipher::writer(kms.clone(), key.clone());
    let old_associated_data = br#"["legacy-token",1,"macro|alice@example.com"]"#.to_vec();
    let context = EncryptionContext::unmigrated(
        Purpose::new("legacy-token"),
        VERSION,
        HashMap::from([("owner".to_owned(), "macro|alice@example.com".to_owned())]),
        Some(old_associated_data.clone()),
    )
    .unwrap();
    let sealed = cipher
        .seal(&context, &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();

    let data_key = kms
        .decrypt(&key, &sealed.encrypted_data_key, &context)
        .await
        .unwrap();
    let opened = DataKey::from_bytes(data_key.expose())
        .unwrap()
        .open(&old_associated_data, &sealed.nonce, &sealed.ciphertext)
        .unwrap();

    assert_eq!(opened.expose(), b"{}");
    assert_eq!(
        kms.calls()[0].encryption_context,
        HashMap::from([("owner".to_owned(), "macro|alice@example.com".to_owned())])
    );
}

#[tokio::test]
async fn an_envelope_moved_to_another_owner_does_not_open() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::writer(kms, KmsKeyId::new("alias/oauth".to_owned()).unwrap());
    let bob = EncryptionContext::new(
        OAUTH_CONNECTION,
        VERSION,
        &[(OWNER, "macro|bob@example.com")],
    )
    .unwrap();

    let sealed = cipher
        .seal(&alice(), &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();
    let result = cipher.open(&bob, &sealed).await;

    assert!(matches!(result, Err(CipherError::Kms(error)) if !error.is_retryable()));
}

#[tokio::test]
async fn a_tampered_ciphertext_does_not_open() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::writer(kms, KmsKeyId::new("alias/oauth".to_owned()).unwrap());
    let context = alice();
    let sealed = cipher
        .seal(&context, &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();

    let mut flipped = sealed.ciphertext.as_bytes().to_vec();
    flipped[0] ^= 1;
    let tampered = SealedEnvelope {
        ciphertext: AeadCiphertext::new(flipped),
        ..sealed
    };
    let result = cipher.open(&context, &tampered).await;

    assert!(matches!(result, Err(CipherError::Open)));
}

#[tokio::test]
async fn an_envelope_serializes_as_a_json_object_of_number_arrays() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::writer(
        kms.clone(),
        KmsKeyId::new("arn:aws:kms:us-east-1:000000000000:key/oauth".to_owned()).unwrap(),
    );
    let context = alice();
    let sealed = cipher
        .seal(
            &context,
            &Plaintext::new(br#"{"access_token":"at"}"#.to_vec()),
        )
        .await
        .unwrap();

    let json = serde_json::to_value(&sealed).unwrap();
    let parsed: SealedEnvelope = serde_json::from_value(json.clone()).unwrap();
    let opened = EnvelopeCipher::reader(kms)
        .open(&context, &parsed)
        .await
        .unwrap();

    assert_eq!(
        json,
        serde_json::json!({
            "version": 1,
            "ciphertext": sealed.ciphertext.as_bytes(),
            "encrypted_data_key": sealed.encrypted_data_key.as_bytes(),
            "nonce": sealed.nonce.as_bytes(),
            "kms_key_id": "arn:aws:kms:us-east-1:000000000000:key/oauth",
        })
    );
    assert_eq!(opened.expose(), br#"{"access_token":"at"}"#);
}

#[tokio::test]
async fn a_pinned_cipher_unwraps_with_its_own_key_not_the_rows() {
    let kms = Arc::new(FakeKms::new());
    let writer = EnvelopeCipher::writer(
        kms.clone(),
        KmsKeyId::new("alias/other".to_owned()).unwrap(),
    );
    let pinned = EnvelopeCipher::pinned(
        kms.clone(),
        KmsKeyId::new("alias/configured".to_owned()).unwrap(),
    );
    let context = alice();
    let sealed = writer
        .seal(&context, &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();

    let result = pinned.open(&context, &sealed).await;

    // KMS answers another key's blob with IncorrectKeyException: a refusal,
    // not an invalid ciphertext.
    assert!(matches!(
        result,
        Err(CipherError::Kms(error)) if !error.is_retryable() && !error.is_invalid_ciphertext()
    ));
    assert_eq!(kms.calls()[1].key_id, "alias/configured");
}

#[tokio::test]
async fn a_reader_unwraps_with_the_key_the_row_recorded() {
    let kms = Arc::new(FakeKms::new());
    let writer = EnvelopeCipher::writer(
        kms.clone(),
        KmsKeyId::new("alias/recorded".to_owned()).unwrap(),
    );
    let context = alice();
    let sealed = writer
        .seal(&context, &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();

    let opened = EnvelopeCipher::reader(kms.clone())
        .open(&context, &sealed)
        .await
        .unwrap();

    assert_eq!(opened.expose(), b"{}");
    assert_eq!(kms.calls()[1].key_id, "alias/recorded");
}

#[tokio::test]
async fn a_reader_cannot_seal() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::reader(kms.clone());

    let result = cipher.seal(&alice(), &Plaintext::new(b"{}".to_vec())).await;

    assert!(matches!(result, Err(CipherError::ReadOnly)));
    assert!(kms.calls().is_empty());
}

#[tokio::test]
async fn plaintext_over_the_envelope_limit_is_refused_before_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::writer(
        kms.clone(),
        KmsKeyId::new("alias/oauth".to_owned()).unwrap(),
    );
    let context = alice();

    let at_limit = cipher
        .seal(&context, &Plaintext::new(vec![b'x'; 512 * 1024]))
        .await;
    let over_limit = cipher
        .seal(&context, &Plaintext::new(vec![b'x'; 512 * 1024 + 1]))
        .await;

    assert!(at_limit.is_ok());
    assert!(matches!(over_limit, Err(CipherError::PlaintextTooLarge)));
    assert_eq!(kms.calls().len(), 1);
}

#[tokio::test]
async fn malformed_envelopes_are_refused_before_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeCipher::writer(
        kms.clone(),
        KmsKeyId::new("alias/oauth".to_owned()).unwrap(),
    );
    let context = alice();
    let sealed = cipher
        .seal(&context, &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();

    let future_version = SealedEnvelope {
        version: SchemeVersion::new(2),
        ..sealed.clone()
    };
    let short_ciphertext = SealedEnvelope {
        ciphertext: AeadCiphertext::new(vec![0; 15]),
        ..sealed.clone()
    };
    let empty_data_key = SealedEnvelope {
        encrypted_data_key: KmsCiphertext::new(Vec::new()),
        ..sealed.clone()
    };
    let oversized_data_key = SealedEnvelope {
        encrypted_data_key: KmsCiphertext::new(vec![0; 16 * 1024 + 1]),
        ..sealed
    };

    assert!(matches!(
        cipher.open(&context, &future_version).await,
        Err(CipherError::UnsupportedVersion(2))
    ));
    assert!(matches!(
        cipher.open(&context, &short_ciphertext).await,
        Err(CipherError::MalformedEnvelope)
    ));
    assert!(matches!(
        cipher.open(&context, &empty_data_key).await,
        Err(CipherError::MalformedEnvelope)
    ));
    assert!(matches!(
        cipher.open(&context, &oversized_data_key).await,
        Err(CipherError::MalformedEnvelope)
    ));
    assert_eq!(kms.calls().len(), 1);
}

#[tokio::test]
async fn a_data_key_of_the_wrong_length_is_refused() {
    let kms = Arc::new(FakeKms::new());
    let key = KmsKeyId::new("alias/oauth".to_owned()).unwrap();
    let cipher = EnvelopeCipher::writer(kms.clone(), key.clone());
    let context = alice();
    let sealed = cipher
        .seal(&context, &Plaintext::new(b"{}".to_vec()))
        .await
        .unwrap();
    let (short_data_key, _) = kms
        .encrypt(&key, &context, &Plaintext::new(vec![7; 16]))
        .await
        .unwrap();

    let result = cipher
        .open(
            &context,
            &SealedEnvelope {
                encrypted_data_key: short_data_key,
                ..sealed
            },
        )
        .await;

    assert!(matches!(result, Err(CipherError::InvalidDataKey)));
}

#[tokio::test]
async fn a_refused_call_is_not_retryable_and_an_unavailable_one_is() {
    let kms = Arc::new(FakeKms::new());
    kms.fail_next(KmsError::refused());
    kms.fail_next(KmsError::unavailable());
    let cipher = EnvelopeCipher::writer(kms, KmsKeyId::new("alias/oauth".to_owned()).unwrap());
    let context = alice();

    let refused = cipher.seal(&context, &Plaintext::new(b"{}".to_vec())).await;
    let unavailable = cipher.seal(&context, &Plaintext::new(b"{}".to_vec())).await;

    assert!(refused.is_err_and(|error| !error.is_retryable()));
    assert!(unavailable.is_err_and(|error| error.is_retryable()));
}
