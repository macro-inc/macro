use std::collections::HashMap;
use std::sync::Arc;

use macro_kms::{FakeKms, KmsCall, KmsError, KmsKeyArn, KmsOperation, Plaintext};

use super::*;
use uuid::Uuid;

const ACCOUNT: Uuid = Uuid::from_u128(0x0194b2a6_7c1e_7d3f_9a8b_1c2d3e4f5a6b);
const KMS_KEY: &str = "arn:aws:kms:us-east-1:123456789012:key/whatsapp-test";

#[test]
fn the_encryption_context_is_the_one_the_old_store_sent() {
    // crates/comms/whatsapp/whatsapp_store_pg/src/kms.rs, encryption_context, before
    // macro_kms.
    let context = encryption_context("macro|alice@example.com", ACCOUNT).unwrap();

    assert_eq!(
        context.kms_map(),
        HashMap::from([
            ("macro:purpose".to_owned(), "whatsapp-session".to_owned()),
            (
                "macro:user-id".to_owned(),
                "macro|alice@example.com".to_owned()
            ),
            (
                "macro:account-id".to_owned(),
                "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6b".to_owned()
            ),
            ("macro:encryption-version".to_owned(), "1".to_owned()),
        ])
    );
}

#[tokio::test]
async fn kms_is_called_with_the_configured_key_and_the_old_context() {
    let kms = Arc::new(FakeKms::new());
    let data_keys = WhatsAppDataKeys::new(kms.clone(), KmsKeyId::new(KMS_KEY.to_owned()).unwrap());
    let context = encryption_context("macro|alice@example.com", ACCOUNT).unwrap();

    let (_, wrapped) = data_keys.generate(&context).await.unwrap();
    // A row that recorded another key id still unwraps with the configured
    // one, as the old AWS adapter did.
    let recorded_elsewhere = WrappedDataKey {
        kms_key_id: KmsKeyArn::new("arn:aws:kms:us-east-1:123456789012:key/recorded".to_owned())
            .unwrap(),
        ..wrapped.clone()
    };
    data_keys
        .unwrap(&context, &recorded_elsewhere)
        .await
        .unwrap();

    let old_context = HashMap::from([
        ("macro:purpose".to_owned(), "whatsapp-session".to_owned()),
        (
            "macro:user-id".to_owned(),
            "macro|alice@example.com".to_owned(),
        ),
        (
            "macro:account-id".to_owned(),
            "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6b".to_owned(),
        ),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::GenerateDataKey,
                key_id: KMS_KEY.to_owned(),
                encryption_context: old_context.clone(),
            },
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: KMS_KEY.to_owned(),
                encryption_context: old_context,
            },
        ]
    );
    assert_eq!(wrapped.kms_key_id.as_str(), KMS_KEY);
    assert_eq!(wrapped.version, SchemeVersion::new(1));
}

#[tokio::test]
async fn a_data_key_unwraps_only_under_its_own_context_and_key() {
    let kms = Arc::new(FakeKms::new());
    let data_keys = WhatsAppDataKeys::new(kms.clone(), KmsKeyId::new(KMS_KEY.to_owned()).unwrap());
    let context = encryption_context("macro|alice", ACCOUNT).unwrap();
    let (_, wrapped) = data_keys.generate(&context).await.unwrap();

    for wrong_context in [
        encryption_context("macro|bob", ACCOUNT).unwrap(),
        encryption_context("macro|alice", Uuid::from_u128(2)).unwrap(),
    ] {
        assert!(matches!(
            data_keys.unwrap(&wrong_context, &wrapped).await,
            Err(WhatsAppStoreError::Kms(error)) if !error.is_retryable()
        ));
    }
    let other_key = WhatsAppDataKeys::new(
        kms.clone(),
        KmsKeyId::new("arn:aws:kms:us-east-1:123456789012:key/other".to_owned()).unwrap(),
    );
    assert!(matches!(
        other_key.unwrap(&context, &wrapped).await,
        Err(WhatsAppStoreError::Kms(error)) if !error.is_retryable()
    ));
}

#[tokio::test]
async fn an_unknown_version_is_refused_before_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let data_keys = WhatsAppDataKeys::new(kms.clone(), KmsKeyId::new(KMS_KEY.to_owned()).unwrap());
    let context = encryption_context("macro|alice", ACCOUNT).unwrap();
    let (_, wrapped) = data_keys.generate(&context).await.unwrap();

    let result = data_keys
        .unwrap(
            &context,
            &WrappedDataKey {
                version: SchemeVersion::new(2),
                ..wrapped
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(WhatsAppStoreError::UnsupportedVersion(2))
    ));
    assert_eq!(kms.calls().len(), 1, "only the GenerateDataKey");
}

#[tokio::test]
async fn kms_failures_keep_their_retryability() {
    let kms = Arc::new(FakeKms::new());
    let data_keys = WhatsAppDataKeys::new(kms.clone(), KmsKeyId::new(KMS_KEY.to_owned()).unwrap());
    let context = encryption_context("macro|alice", ACCOUNT).unwrap();

    kms.fail_next(KmsError::unavailable());
    let unavailable = data_keys.generate(&context).await.unwrap_err();
    kms.fail_next(KmsError::refused());
    let refused = data_keys.generate(&context).await.unwrap_err();

    assert!(!unavailable.is_unreadable_device(), "{unavailable:?}");
    assert!(matches!(unavailable, WhatsAppStoreError::Kms(error) if error.is_retryable()));
    assert!(refused.is_unreadable_device(), "{refused:?}");
}

/// What the old store sent KMS when wrapping a device's data key, built from
/// its literal map, standing in for that code during a deploy where both run.
fn old_store_context() -> EncryptionContext {
    EncryptionContext::unmigrated(
        Purpose::new("whatsapp-session"),
        SchemeVersion::new(1),
        HashMap::from([
            ("macro:purpose".to_owned(), "whatsapp-session".to_owned()),
            (
                "macro:user-id".to_owned(),
                "macro|alice@example.com".to_owned(),
            ),
            (
                "macro:account-id".to_owned(),
                "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6b".to_owned(),
            ),
            ("macro:encryption-version".to_owned(), "1".to_owned()),
        ]),
        None,
    )
    .unwrap()
}

/// Whether `data_key` is the AES-256 key `bytes`: a value it seals opens under them.
fn is_key(data_key: &macro_kms::DataKey, bytes: &[u8]) -> bool {
    use aes_gcm::aead::{Aead, Payload};
    use aes_gcm::{Aes256Gcm, KeyInit};
    let sealed = data_key.seal(b"aad", b"value").unwrap();
    Aes256Gcm::new_from_slice(bytes)
        .unwrap()
        .decrypt(
            sealed.nonce.as_bytes().into(),
            Payload {
                msg: sealed.ciphertext.as_bytes(),
                aad: b"aad",
            },
        )
        .is_ok_and(|opened| opened == b"value")
}

/// Mid-deploy, old and new code unwrap each other's device keys: a key the old
/// store wrapped unwraps here, and one wrapped here unwraps under the old
/// store's context to the same bytes.
#[tokio::test]
async fn data_keys_wrapped_by_the_old_store_and_this_one_unwrap_both_ways() {
    let kms = Arc::new(FakeKms::new());
    let key_id = KmsKeyId::new(KMS_KEY.to_owned()).unwrap();
    let data_keys = WhatsAppDataKeys::new(kms.clone(), key_id.clone());
    let context = encryption_context("macro|alice@example.com", ACCOUNT).unwrap();

    let old_bytes = [5_u8; 32];
    let (old_ciphertext, old_arn) = kms
        .encrypt(
            &key_id,
            &old_store_context(),
            &Plaintext::new(old_bytes.to_vec()),
        )
        .await
        .unwrap();
    let old_wrapped = WrappedDataKey {
        ciphertext: old_ciphertext,
        kms_key_id: old_arn,
        version: SchemeVersion::new(1),
    };
    let unwrapped = data_keys.unwrap(&context, &old_wrapped).await.unwrap();
    assert!(is_key(&unwrapped, &old_bytes));

    let (generated, wrapped) = data_keys.generate(&context).await.unwrap();
    let old_unwrapped = kms
        .decrypt(&key_id, &wrapped.ciphertext, &old_store_context())
        .await
        .unwrap();
    assert!(is_key(&generated, old_unwrapped.expose()));
}
