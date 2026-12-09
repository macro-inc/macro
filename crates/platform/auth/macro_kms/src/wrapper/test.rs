use std::collections::HashMap;
use std::sync::Arc;

use crate::context::EncryptionContext;
use crate::error::{CipherError, KmsError};
use crate::fake::{FakeKms, KmsCall, KmsOperation};
use crate::purpose::{ContextKey, Purpose};
use crate::types::{KmsKeyArn, KmsKeyId, SchemeVersion};

use super::{DataKeyWrapper, WrappedDataKey};

const DEVICE_STORE: Purpose = Purpose::new("device-store");
const ACCOUNT_ID: ContextKey = ContextKey::new("account-id");
const VERSION: SchemeVersion = SchemeVersion::new(1);

fn first_account() -> EncryptionContext {
    EncryptionContext::new(
        DEVICE_STORE,
        VERSION,
        &[(ACCOUNT_ID, "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6b")],
    )
    .unwrap()
}

#[tokio::test]
async fn an_unwrapped_key_opens_what_the_generated_key_sealed() {
    let kms = Arc::new(FakeKms::new());
    let wrapper = DataKeyWrapper::writer(
        kms.clone(),
        KmsKeyId::new("alias/devices".to_owned()).unwrap(),
    );
    let context = EncryptionContext::new(
        DEVICE_STORE,
        VERSION,
        &[(ACCOUNT_ID, "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6b")],
    )
    .unwrap();

    let (generated, wrapped) = wrapper.generate(&context).await.unwrap();
    let sealed = generated.seal(b"session/peer1", b"record").unwrap();
    let unwrapped = wrapper.unwrap(&context, &wrapped).await.unwrap();
    let opened = unwrapped
        .open(b"session/peer1", &sealed.nonce, &sealed.ciphertext)
        .unwrap();

    assert_eq!(opened.expose(), b"record");
    assert_eq!(wrapped.version, SchemeVersion::new(1));
    assert_eq!(wrapped.kms_key_id.as_str(), "alias/devices");
    let device_context = HashMap::from([
        ("macro:purpose".to_owned(), "device-store".to_owned()),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
        (
            "macro:account-id".to_owned(),
            "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6b".to_owned(),
        ),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::GenerateDataKey,
                key_id: "alias/devices".to_owned(),
                encryption_context: device_context.clone(),
            },
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: "alias/devices".to_owned(),
                encryption_context: device_context,
            },
        ]
    );
}

#[tokio::test]
async fn a_key_moved_to_another_account_does_not_unwrap() {
    let kms = Arc::new(FakeKms::new());
    let wrapper = DataKeyWrapper::pinned(kms, KmsKeyId::new("alias/devices".to_owned()).unwrap());
    let second_account = EncryptionContext::new(
        DEVICE_STORE,
        VERSION,
        &[(ACCOUNT_ID, "0194b2a6-7c1e-7d3f-9a8b-1c2d3e4f5a6c")],
    )
    .unwrap();

    let (_, wrapped) = wrapper.generate(&first_account()).await.unwrap();
    let result = wrapper.unwrap(&second_account, &wrapped).await;

    assert!(matches!(result, Err(CipherError::Kms(error)) if !error.is_retryable()));
}

#[tokio::test]
async fn a_pinned_wrapper_ignores_the_recorded_key() {
    let kms = Arc::new(FakeKms::new());
    let wrapper = DataKeyWrapper::pinned(
        kms.clone(),
        KmsKeyId::new("alias/devices".to_owned()).unwrap(),
    );
    let context = first_account();
    let (_, wrapped) = wrapper.generate(&context).await.unwrap();

    let relabelled = WrappedDataKey {
        kms_key_id: KmsKeyArn::new("alias/elsewhere".to_owned()).unwrap(),
        ..wrapped
    };
    let unwrapped = wrapper.unwrap(&context, &relabelled).await;

    assert!(unwrapped.is_ok());
    assert_eq!(kms.calls()[1].key_id, "alias/devices");
}

#[tokio::test]
async fn a_writer_unwraps_with_the_recorded_key() {
    let kms = Arc::new(FakeKms::new());
    let wrapper = DataKeyWrapper::writer(
        kms.clone(),
        KmsKeyId::new("alias/devices".to_owned()).unwrap(),
    );
    let context = first_account();
    let (_, wrapped) = wrapper.generate(&context).await.unwrap();

    let relabelled = WrappedDataKey {
        kms_key_id: KmsKeyArn::new("alias/elsewhere".to_owned()).unwrap(),
        ..wrapped
    };
    let unwrapped = wrapper.unwrap(&context, &relabelled).await;

    assert!(matches!(unwrapped, Err(CipherError::Kms(_))));
    assert_eq!(kms.calls()[1].key_id, "alias/elsewhere");
}

#[tokio::test]
async fn an_unknown_version_is_refused_before_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let wrapper = DataKeyWrapper::pinned(
        kms.clone(),
        KmsKeyId::new("alias/devices".to_owned()).unwrap(),
    );
    let context = first_account();
    let (_, wrapped) = wrapper.generate(&context).await.unwrap();

    let result = wrapper
        .unwrap(
            &context,
            &WrappedDataKey {
                version: SchemeVersion::new(2),
                ..wrapped
            },
        )
        .await;

    assert!(matches!(result, Err(CipherError::UnsupportedVersion(2))));
    assert_eq!(kms.calls().len(), 1);
}

#[tokio::test]
async fn an_unavailable_kms_is_retryable() {
    let kms = Arc::new(FakeKms::new());
    kms.fail_next(KmsError::unavailable());
    let wrapper = DataKeyWrapper::pinned(kms, KmsKeyId::new("alias/devices".to_owned()).unwrap());

    let result = wrapper.generate(&first_account()).await;

    assert!(result.is_err_and(|error| error.is_retryable()));
}
