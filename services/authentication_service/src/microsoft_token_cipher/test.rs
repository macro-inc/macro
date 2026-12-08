use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce as AesNonce};
use macro_kms::{CipherError, FakeKms, KmsCall, KmsOperation};

use super::*;

const OWNER: &str = "6f1c1a52-2b0e-4d8a-9c3f-0a1b2c3d4e5f";
const MAILBOX: &str = "alice@example.com";
const MICROSOFT_CMK: &str = "arn:aws:kms:us-east-1:123456789012:key/microsoft";
const REFRESH_TOKEN: &str = "M.C507_BAY.0.U.-refresh-token";

/// The compatibility gate: the exact `GenerateDataKey` and `Decrypt`
/// parameters `EnvelopeMicrosoftTokenCipher` sent before `macro_kms`, copied
/// from its `EncryptionIdentity::kms_encryption_context`. Rows already in
/// `microsoft_oauth_grants` decrypt only while this map is byte-for-byte the
/// same, including the owner and mailbox normalization.
#[tokio::test]
async fn a_token_is_sealed_and_opened_with_the_context_existing_rows_carry() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeMicrosoftTokenCipher::new(kms.clone(), MICROSOFT_CMK.parse().unwrap());

    let envelope = cipher
        .encrypt(
            "  6F1C1A52-2B0E-4D8A-9C3F-0A1B2C3D4E5F  ",
            "Alice+outlook@EXAMPLE.COM",
            MicrosoftRefreshToken::new(REFRESH_TOKEN.to_owned()),
        )
        .await
        .unwrap();
    let opened = cipher.decrypt(OWNER, MAILBOX, &envelope).await.unwrap();

    assert_eq!(opened.as_str(), REFRESH_TOKEN);
    assert_eq!(envelope.version, SchemeVersion::new(1));
    assert_eq!(envelope.kms_key_id.as_str(), MICROSOFT_CMK);
    assert_ne!(envelope.ciphertext.as_bytes(), REFRESH_TOKEN.as_bytes());
    let context = HashMap::from([
        (
            "macro:purpose".to_owned(),
            "microsoft-refresh-token".to_owned(),
        ),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
        (
            "macro:fusionauth-user-id".to_owned(),
            "6f1c1a52-2b0e-4d8a-9c3f-0a1b2c3d4e5f".to_owned(),
        ),
        (
            "macro:microsoft-mailbox".to_owned(),
            "alice@example.com".to_owned(),
        ),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::GenerateDataKey,
                key_id: MICROSOFT_CMK.to_owned(),
                encryption_context: context.clone(),
            },
            // Decrypt names the key the row recorded, as before.
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: MICROSOFT_CMK.to_owned(),
                encryption_context: context,
            },
        ]
    );
}

/// `EncryptionIdentity::aad`: the purpose with no length, then the `i16`
/// version, the user id and the mailbox, each after a big-endian `u64` length.
#[test]
fn the_associated_data_is_what_existing_rows_were_sealed_with() {
    let context = context("user-1", "a@example.com").unwrap();

    let expected: Vec<u8> = [
        b"microsoft-refresh-token".as_slice(),
        &[0, 0, 0, 0, 0, 0, 0, 2],
        &[0, 1],
        &[0, 0, 0, 0, 0, 0, 0, 6],
        b"user-1",
        &[0, 0, 0, 0, 0, 0, 0, 13],
        b"a@example.com",
    ]
    .concat();
    assert_eq!(context.associated_data(), expected);
}

/// Old writes, new reads: a refresh token sealed exactly as the hand-written
/// `EnvelopeMicrosoftTokenCipher::encrypt` sealed it, under a fixed data key
/// and nonce, opens with this cipher.
#[tokio::test]
async fn a_token_written_by_the_old_cipher_opens() {
    let data_key: [u8; 32] = [7; 32];
    let nonce: [u8; 12] = [9; 12];
    let mut old_associated_data = b"microsoft-refresh-token".to_vec();
    for part in [
        1_i16.to_be_bytes().as_slice(),
        b"6f1c1a52-2b0e-4d8a-9c3f-0a1b2c3d4e5f",
        b"alice@example.com",
    ] {
        old_associated_data.extend_from_slice(&(part.len() as u64).to_be_bytes());
        old_associated_data.extend_from_slice(part);
    }
    let old_ciphertext = Aes256Gcm::new_from_slice(&data_key)
        .unwrap()
        .encrypt(
            &AesNonce::from(nonce),
            Payload {
                msg: REFRESH_TOKEN.as_bytes(),
                aad: &old_associated_data,
            },
        )
        .unwrap();

    let kms = Arc::new(FakeKms::new());
    let (encrypted_data_key, kms_key_id) = kms
        .encrypt(
            &MICROSOFT_CMK.parse().unwrap(),
            &context(OWNER, MAILBOX).unwrap(),
            &Plaintext::new(data_key.to_vec()),
        )
        .await
        .unwrap();
    // The row's columns as `microsoft_oauth_grants` stores them.
    let envelope: SealedEnvelope = serde_json::from_value(serde_json::json!({
        "version": 1,
        "ciphertext": old_ciphertext,
        "encrypted_data_key": encrypted_data_key.as_bytes(),
        "nonce": nonce,
        "kms_key_id": kms_key_id.as_str(),
    }))
    .unwrap();
    let cipher = EnvelopeMicrosoftTokenCipher::new(kms, MICROSOFT_CMK.parse().unwrap());

    let opened = cipher.decrypt(OWNER, MAILBOX, &envelope).await.unwrap();

    assert_eq!(opened.as_str(), REFRESH_TOKEN);
}

/// New writes, old reads: a token this cipher seals opens the way the
/// hand-written cipher opened it, so a grant saved mid-deploy is still read by
/// a replica on the old code: the data key under the literal KMS context, then
/// AES-256-GCM with the literal old associated data.
#[tokio::test]
async fn a_token_written_by_this_cipher_opens_with_the_old_cipher() {
    let kms = Arc::new(FakeKms::new());
    let key_id: KmsKeyId = MICROSOFT_CMK.parse().unwrap();
    let cipher = EnvelopeMicrosoftTokenCipher::new(kms.clone(), key_id.clone());
    let envelope = cipher
        .encrypt(
            OWNER,
            MAILBOX,
            MicrosoftRefreshToken::new(REFRESH_TOKEN.to_owned()),
        )
        .await
        .unwrap();

    let old_kms_context = EncryptionContext::unmigrated(
        Purpose::new("microsoft-refresh-token"),
        SchemeVersion::new(1),
        HashMap::from([
            (
                "macro:purpose".to_owned(),
                "microsoft-refresh-token".to_owned(),
            ),
            ("macro:encryption-version".to_owned(), "1".to_owned()),
            ("macro:fusionauth-user-id".to_owned(), OWNER.to_owned()),
            ("macro:microsoft-mailbox".to_owned(), MAILBOX.to_owned()),
        ]),
        None,
    )
    .unwrap();
    let data_key = kms
        .decrypt(&key_id, &envelope.encrypted_data_key, &old_kms_context)
        .await
        .unwrap();
    let mut old_associated_data = b"microsoft-refresh-token".to_vec();
    for part in [
        1_i16.to_be_bytes().as_slice(),
        OWNER.as_bytes(),
        MAILBOX.as_bytes(),
    ] {
        old_associated_data.extend_from_slice(&(part.len() as u64).to_be_bytes());
        old_associated_data.extend_from_slice(part);
    }
    let opened = Aes256Gcm::new_from_slice(data_key.expose())
        .unwrap()
        .decrypt(
            &AesNonce::from(*envelope.nonce.as_bytes()),
            Payload {
                msg: envelope.ciphertext.as_bytes(),
                aad: &old_associated_data,
            },
        )
        .unwrap();

    assert_eq!(opened, REFRESH_TOKEN.as_bytes());
}

#[tokio::test]
async fn a_token_opens_only_for_its_owner_and_mailbox() {
    let cipher = EnvelopeMicrosoftTokenCipher::new(FakeKms::new(), MICROSOFT_CMK.parse().unwrap());
    let envelope = cipher
        .encrypt(
            OWNER,
            MAILBOX,
            MicrosoftRefreshToken::new(REFRESH_TOKEN.to_owned()),
        )
        .await
        .unwrap();

    let moved_to_another_owner = cipher
        .decrypt("another-owner", MAILBOX, &envelope)
        .await
        .err()
        .expect("a row moved to another owner must not open");
    let moved_to_another_mailbox = cipher
        .decrypt(OWNER, "bob@example.com", &envelope)
        .await
        .err()
        .expect("a row moved to another mailbox must not open");

    assert!(matches!(
        moved_to_another_owner,
        MicrosoftTokenCipherError::Cipher(CipherError::Kms(error)) if !error.is_retryable()
    ));
    assert!(matches!(
        moved_to_another_mailbox,
        MicrosoftTokenCipherError::Cipher(CipherError::Kms(error)) if !error.is_retryable()
    ));
}

#[tokio::test]
async fn a_tampered_ciphertext_does_not_open() {
    let cipher = EnvelopeMicrosoftTokenCipher::new(FakeKms::new(), MICROSOFT_CMK.parse().unwrap());
    let envelope = cipher
        .encrypt(
            OWNER,
            MAILBOX,
            MicrosoftRefreshToken::new(REFRESH_TOKEN.to_owned()),
        )
        .await
        .unwrap();
    let mut flipped = envelope.ciphertext.as_bytes().to_vec();
    flipped[0] ^= 1;
    let tampered: SealedEnvelope = serde_json::from_value(serde_json::json!({
        "version": 1,
        "ciphertext": flipped,
        "encrypted_data_key": envelope.encrypted_data_key.as_bytes(),
        "nonce": envelope.nonce.as_bytes(),
        "kms_key_id": envelope.kms_key_id.as_str(),
    }))
    .unwrap();

    let error = cipher
        .decrypt(OWNER, MAILBOX, &tampered)
        .await
        .err()
        .expect("a tampered ciphertext must not authenticate");

    assert!(matches!(
        error,
        MicrosoftTokenCipherError::Cipher(CipherError::Open)
    ));
}

#[tokio::test]
async fn malformed_rows_are_refused_without_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeMicrosoftTokenCipher::new(kms.clone(), MICROSOFT_CMK.parse().unwrap());
    let unknown_version: SealedEnvelope = serde_json::from_value(serde_json::json!({
        "version": 2,
        "ciphertext": vec![1_u8; 32],
        "encrypted_data_key": vec![2_u8; 32],
        "nonce": vec![3_u8; 12],
        "kms_key_id": MICROSOFT_CMK,
    }))
    .unwrap();
    let short_ciphertext: SealedEnvelope = serde_json::from_value(serde_json::json!({
        "version": 1,
        "ciphertext": vec![1_u8; 15],
        "encrypted_data_key": vec![2_u8; 32],
        "nonce": vec![3_u8; 12],
        "kms_key_id": MICROSOFT_CMK,
    }))
    .unwrap();
    let empty_data_key: SealedEnvelope = serde_json::from_value(serde_json::json!({
        "version": 1,
        "ciphertext": vec![1_u8; 32],
        "encrypted_data_key": Vec::<u8>::new(),
        "nonce": vec![3_u8; 12],
        "kms_key_id": MICROSOFT_CMK,
    }))
    .unwrap();

    let unknown_version = cipher.decrypt(OWNER, MAILBOX, &unknown_version).await;
    let short_ciphertext = cipher.decrypt(OWNER, MAILBOX, &short_ciphertext).await;
    let empty_data_key = cipher.decrypt(OWNER, MAILBOX, &empty_data_key).await;

    assert!(matches!(
        unknown_version,
        Err(MicrosoftTokenCipherError::Cipher(
            CipherError::UnsupportedVersion(2)
        ))
    ));
    assert!(matches!(
        short_ciphertext,
        Err(MicrosoftTokenCipherError::Cipher(
            CipherError::MalformedEnvelope
        ))
    ));
    assert!(matches!(
        empty_data_key,
        Err(MicrosoftTokenCipherError::Cipher(
            CipherError::MalformedEnvelope
        ))
    ));
    assert_eq!(kms.calls(), vec![]);
}

#[tokio::test]
async fn a_malformed_owner_or_mailbox_is_refused_without_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = EnvelopeMicrosoftTokenCipher::new(kms.clone(), MICROSOFT_CMK.parse().unwrap());

    for (owner, mailbox) in [
        ("   ", MAILBOX),
        ("owner\0", MAILBOX),
        (OWNER, "not an email address"),
    ] {
        let error = cipher
            .encrypt(
                owner,
                mailbox,
                MicrosoftRefreshToken::new(REFRESH_TOKEN.to_owned()),
            )
            .await
            .expect_err("a malformed identity must be refused");
        assert!(matches!(
            error,
            MicrosoftTokenCipherError::MalformedIdentity
        ));
    }
    assert_eq!(kms.calls(), vec![]);
}
