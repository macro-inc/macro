use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce as AesNonce};
use macro_kms::{FakeKms, Kms, KmsKeyId, Plaintext, WrappedDataKey};
use uuid::Uuid;

use super::*;
use crate::kms::{ENCRYPTION_VERSION, WhatsAppDataKeys, encryption_context};

const ACCOUNT: Uuid = Uuid::from_u128(1);
const OTHER_ACCOUNT: Uuid = Uuid::from_u128(2);
const KMS_KEY: &str = "arn:aws:kms:us-east-1:123456789012:key/whatsapp-test";

/// The data key and nonce of the fixture carried over from
/// `macro_kms/src/data_key/test.rs`.
const FIXTURE_KEY: [u8; 32] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
];
const FIXTURE_NONCE: [u8; 12] = [
    0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab,
];
const FIXTURE_ACCOUNT: Uuid = Uuid::from_u128(0x0194b2a6_7c1e_7d3f_9a8b_1c2d3e4f5a6b);

/// A data key holding exactly `bytes`: wrapped by the fake KMS, then unwrapped
/// the way the store unwraps a device's key.
async fn data_key(bytes: &[u8]) -> Result<DataKey, WhatsAppStoreError> {
    let kms = FakeKms::new();
    let key = KmsKeyId::new(KMS_KEY.to_owned()).unwrap();
    let context = encryption_context("macro|alice", ACCOUNT).unwrap();
    let (ciphertext, kms_key_id) = kms
        .encrypt(&key, &context, &Plaintext::new(bytes.to_vec()))
        .await
        .unwrap();
    WhatsAppDataKeys::new(kms, key)
        .unwrap(
            &context,
            &WrappedDataKey {
                ciphertext,
                kms_key_id,
                version: ENCRYPTION_VERSION,
            },
        )
        .await
}

async fn cipher(account_id: Uuid) -> ValueCipher {
    ValueCipher::new(account_id, data_key(&[42; 32]).await.unwrap())
}

#[test]
fn the_associated_data_is_the_account_then_the_length_prefixed_store_and_key() {
    assert_eq!(
        associated_data(FIXTURE_ACCOUNT, StoreName::Session, &[b"peer1"]),
        [
            0x01, 0x94, 0xb2, 0xa6, 0x7c, 0x1e, 0x7d, 0x3f, 0x9a, 0x8b, 0x1c, 0x2d, 0x3e, 0x4f,
            0x5a, 0x6b, 0, 0, 0, 7, b's', b'e', b's', b's', b'i', b'o', b'n', 0, 0, 0, 5, b'p',
            b'e', b'e', b'r', b'1',
        ]
    );
}

#[tokio::test]
async fn a_value_the_old_value_cipher_sealed_still_opens() {
    // The hand-written ValueCipher::seal: AES-256-GCM under the data key, with
    // the account's 16 bytes, then the store name and each key part after a
    // big-endian u32 length, as associated data.
    let old_associated_data: Vec<u8> = [
        FIXTURE_ACCOUNT.as_bytes().as_slice(),
        &[0, 0, 0, 7],
        b"session",
        &[0, 0, 0, 5],
        b"peer1",
    ]
    .concat();
    let old_value = Aes256Gcm::new(&FIXTURE_KEY.into())
        .encrypt(
            &AesNonce::from(FIXTURE_NONCE),
            Payload {
                msg: b"signal session record",
                aad: &old_associated_data,
            },
        )
        .unwrap();

    let opened = ValueCipher::new(FIXTURE_ACCOUNT, data_key(&FIXTURE_KEY).await.unwrap())
        .open(StoreName::Session, &[b"peer1"], &FIXTURE_NONCE, &old_value)
        .unwrap();

    assert_eq!(opened, b"signal session record");
}

#[tokio::test]
async fn a_value_sealed_now_opens_the_way_the_old_value_cipher_opened_it() {
    let sealed = ValueCipher::new(FIXTURE_ACCOUNT, data_key(&FIXTURE_KEY).await.unwrap())
        .seal(StoreName::Session, &[b"peer1"], b"signal session record")
        .unwrap();

    let nonce: [u8; 12] = sealed.nonce.as_slice().try_into().unwrap();
    let opened = Aes256Gcm::new(&FIXTURE_KEY.into())
        .decrypt(
            &AesNonce::from(nonce),
            Payload {
                msg: &sealed.value,
                aad: &associated_data(FIXTURE_ACCOUNT, StoreName::Session, &[b"peer1"]),
            },
        )
        .unwrap();

    assert_eq!(opened, b"signal session record");
}

#[tokio::test]
async fn a_sealed_value_opens_only_under_its_account_store_and_key() {
    let sealed = cipher(ACCOUNT)
        .await
        .seal(StoreName::Session, &[b"111:0"], b"session")
        .unwrap();

    assert_eq!(
        cipher(ACCOUNT)
            .await
            .open(
                StoreName::Session,
                &[b"111:0"],
                &sealed.nonce,
                &sealed.value
            )
            .unwrap(),
        b"session"
    );
    for (account, store, key) in [
        (OTHER_ACCOUNT, StoreName::Session, b"111:0".as_slice()),
        (ACCOUNT, StoreName::Identity, b"111:0".as_slice()),
        (ACCOUNT, StoreName::Session, b"111:1".as_slice()),
    ] {
        assert!(matches!(
            cipher(account)
                .await
                .open(store, &[key], &sealed.nonce, &sealed.value),
            Err(WhatsAppStoreError::Decrypt)
        ));
    }
}

#[tokio::test]
async fn key_parts_are_length_prefixed_so_splits_differ() {
    let cipher = cipher(ACCOUNT).await;
    let sealed = cipher
        .seal(StoreName::MessageSecret, &[b"ab", b"c"], b"secret")
        .unwrap();
    assert!(
        cipher
            .open(
                StoreName::MessageSecret,
                &[b"a", b"bc"],
                &sealed.nonce,
                &sealed.value
            )
            .is_err()
    );
    assert!(
        cipher
            .open(
                StoreName::MessageSecret,
                &[b"abc"],
                &sealed.nonce,
                &sealed.value
            )
            .is_err()
    );
}

#[tokio::test]
async fn another_data_key_or_a_tampered_value_does_not_open() {
    let cipher = cipher(ACCOUNT).await;
    let sealed = cipher
        .seal(StoreName::Session, &[b"111:0"], b"session")
        .unwrap();
    let other_key = ValueCipher::new(ACCOUNT, data_key(&[43; 32]).await.unwrap());
    assert!(
        other_key
            .open(
                StoreName::Session,
                &[b"111:0"],
                &sealed.nonce,
                &sealed.value
            )
            .is_err()
    );

    let mut tampered = sealed.value.clone();
    tampered[0] ^= 1;
    assert!(
        cipher
            .open(StoreName::Session, &[b"111:0"], &sealed.nonce, &tampered)
            .is_err()
    );
    assert!(matches!(
        cipher.open(
            StoreName::Session,
            &[b"111:0"],
            &sealed.nonce[..11],
            &sealed.value
        ),
        Err(WhatsAppStoreError::Decrypt)
    ));
}

#[tokio::test]
async fn every_seal_uses_a_fresh_nonce() {
    let cipher = cipher(ACCOUNT).await;
    let first = cipher
        .seal(StoreName::Session, &[b"111:0"], b"same")
        .unwrap();
    let second = cipher
        .seal(StoreName::Session, &[b"111:0"], b"same")
        .unwrap();
    assert_eq!(first.nonce.len(), 12);
    assert_ne!(first.nonce, second.nonce);
    assert_ne!(first.value, second.value);
}

#[tokio::test]
async fn the_data_key_is_32_bytes_and_never_printed() {
    assert!(matches!(
        data_key(&[1; 31]).await,
        Err(WhatsAppStoreError::Malformed)
    ));
    let key = data_key(&[0xab; 32]).await.unwrap();
    assert_eq!(format!("{key:?}"), "DataKey(redacted)");
}
