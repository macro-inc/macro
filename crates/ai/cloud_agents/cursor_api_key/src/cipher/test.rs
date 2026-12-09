//! Tests for the cipher's own rules (context construction, identity
//! normalization, version checking, shape validation) against
//! `macro_kms::FakeKms`, which refuses a mismatched context the way KMS does.

use std::collections::HashMap;
use std::sync::Arc;

use macro_kms::{FakeKms, KmsCall, KmsCiphertext, KmsKeyArn, KmsOperation};

use super::*;

const OWNER: &str = "macro|alice@example.com";
const OTHER_OWNER: &str = "macro|bob@example.com";
const KEY: &str = "crsr_0123456789abcdef";
const CURSOR_CMK: &str = "arn:aws:kms:us-east-1:123456789012:key/cursor";

/// The compatibility gate: the exact `Encrypt` and `Decrypt` parameters the
/// hand-written cipher sent before `macro_kms`, copied from its
/// `KeyOwner::encryption_context`. Rows already in `cursor_configs` decrypt
/// only while this map is byte-for-byte the same.
#[tokio::test]
async fn a_key_is_encrypted_and_decrypted_with_the_context_existing_rows_carry() {
    let kms = Arc::new(FakeKms::new());
    let writer = CursorApiKeyCipher::writer(kms.clone(), CURSOR_CMK.parse().unwrap());
    let reader = CursorApiKeyCipher::reader(kms.clone());

    let sealed = writer
        .encrypt(OWNER, CursorApiKey::parse(KEY).unwrap())
        .await
        .unwrap();
    let decrypted = reader.decrypt(OWNER, &sealed).await.unwrap();

    assert_eq!(decrypted.expose(), KEY);
    assert_eq!(sealed.version, SchemeVersion::new(1));
    assert_eq!(sealed.kms_key_id.as_str(), CURSOR_CMK);
    let context = HashMap::from([
        ("macro:purpose".to_owned(), "cursor-api-key".to_owned()),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
        (
            "macro:user-id".to_owned(),
            "macro|alice@example.com".to_owned(),
        ),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::Encrypt,
                key_id: CURSOR_CMK.to_owned(),
                encryption_context: context.clone(),
            },
            // The harness names the key the row recorded, as before.
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: CURSOR_CMK.to_owned(),
                encryption_context: context,
            },
        ]
    );
}

/// The property the whole design rests on: a row moved to another user must
/// not decrypt. This is what `mcp_servers.credentials` gets wrong.
#[tokio::test]
async fn another_users_id_cannot_decrypt_the_row() {
    let cipher = CursorApiKeyCipher::writer(FakeKms::new(), CURSOR_CMK.parse().unwrap());
    let sealed = cipher
        .encrypt(OWNER, CursorApiKey::parse(KEY).unwrap())
        .await
        .unwrap();

    let error = cipher
        .decrypt(OTHER_OWNER, &sealed)
        .await
        .expect_err("a row belonging to someone else must not decrypt");

    assert!(matches!(error, CursorApiKeyCipherError::Cipher(_)));
}

/// A user id that only differs by surrounding whitespace is the same user; if
/// it were not, the row it wrote would be unreadable forever.
#[tokio::test]
async fn the_owner_id_is_trimmed_before_it_becomes_context() {
    let kms = Arc::new(FakeKms::new());
    let cipher = CursorApiKeyCipher::writer(kms.clone(), CURSOR_CMK.parse().unwrap());

    let sealed = cipher
        .encrypt(
            "  macro|alice@example.com\n",
            CursorApiKey::parse(KEY).unwrap(),
        )
        .await
        .unwrap();
    let decrypted = cipher.decrypt(OWNER, &sealed).await.unwrap();

    assert_eq!(decrypted.expose(), KEY);
    assert_eq!(
        kms.calls()[0].encryption_context.get("macro:user-id"),
        Some(&"macro|alice@example.com".to_owned())
    );
}

#[tokio::test]
async fn an_unusable_owner_id_is_rejected_before_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = CursorApiKeyCipher::writer(kms.clone(), CURSOR_CMK.parse().unwrap());

    for owner in ["", "   ", "macro\0user"] {
        let error = cipher
            .encrypt(owner, CursorApiKey::parse(KEY).unwrap())
            .await
            .expect_err("an id that cannot be encryption context must be refused");
        assert!(matches!(error, CursorApiKeyCipherError::MalformedOwner));
    }
    assert_eq!(kms.calls(), vec![], "a malformed owner must not reach KMS");
}

/// A version this build cannot read is reported without spending a KMS call.
#[tokio::test]
async fn an_unsupported_version_is_rejected_before_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = CursorApiKeyCipher::reader(kms.clone());
    let sealed = SealedDirect {
        ciphertext: KmsCiphertext::for_tests(vec![1, 2, 3]),
        kms_key_id: KmsKeyArn::new(CURSOR_CMK.to_owned()).unwrap(),
        version: SchemeVersion::new(2),
    };

    let error = cipher
        .decrypt(OWNER, &sealed)
        .await
        .expect_err("an unknown scheme must not be guessed at");

    assert!(matches!(
        error,
        CursorApiKeyCipherError::Cipher(CipherError::UnsupportedVersion(2))
    ));
    assert_eq!(kms.calls(), vec![]);
}

/// Plaintext that is not a Cursor key means the row is not what we think it
/// is; that is a failure, not something to hand to the Cursor API.
#[tokio::test]
async fn plaintext_that_is_not_a_cursor_key_is_rejected() {
    let kms = Arc::new(FakeKms::new());
    let sealed = DirectCipher::writer(kms.clone(), CURSOR_CMK.parse().unwrap())
        .seal(
            &context(OWNER).unwrap(),
            &Plaintext::new(b"not-a-cursor-key".to_vec()),
        )
        .await
        .unwrap();
    let cipher = CursorApiKeyCipher::reader(kms);

    let error = cipher
        .decrypt(OWNER, &sealed)
        .await
        .expect_err("a decrypted non-key must be rejected");

    assert!(matches!(error, CursorApiKeyCipherError::MalformedPlaintext));
}

#[tokio::test]
async fn the_harness_reader_cannot_encrypt() {
    let cipher = CursorApiKeyCipher::reader(FakeKms::new());

    let error = cipher
        .encrypt(OWNER, CursorApiKey::parse(KEY).unwrap())
        .await
        .expect_err("a reader has no key to seal with");

    assert!(matches!(
        error,
        CursorApiKeyCipherError::Cipher(CipherError::ReadOnly)
    ));
}

#[test]
fn key_parsing_accepts_pasted_keys_and_rejects_the_rest() {
    assert_eq!(
        CursorApiKey::parse("  \"crsr_abc\"\n")
            .expect("quotes and whitespace are stripped")
            .expose(),
        "crsr_abc"
    );
    assert_eq!(
        CursorApiKey::parse("'grok_abc'\n")
            .expect("keys Cursor mints now are accepted")
            .expose(),
        "grok_abc"
    );
    for rejected in [
        "",
        "crsr_",
        "grok_",
        "sk-ant-abc",
        "xai-abc",
        "abc_crsr_abc",
        "abc_grok_abc",
    ] {
        assert!(
            CursorApiKey::parse(rejected).is_err(),
            "{rejected:?} should be rejected"
        );
    }
}

/// The key must never print itself: it used to be a bare `String` behind a
/// derived `Debug`, so one `tracing::debug!(?config)` leaked a live credential.
#[test]
fn a_key_never_prints_itself() {
    let key = CursorApiKey::parse(KEY).expect("well-formed key");
    let printed = format!("{key:?}");
    assert!(!printed.contains(KEY), "Debug leaked the key: {printed}");
    assert_eq!(printed, "CursorApiKey(redacted)");
}

/// What the hand-written cipher sent KMS before `macro_kms`, built from the
/// literal map it used, standing in for that code during a deploy where both run.
fn old_cipher_context() -> EncryptionContext {
    EncryptionContext::unmigrated(
        Purpose::new("cursor-api-key"),
        SchemeVersion::new(1),
        HashMap::from([
            ("macro:purpose".to_owned(), "cursor-api-key".to_owned()),
            ("macro:encryption-version".to_owned(), "1".to_owned()),
            ("macro:user-id".to_owned(), OWNER.to_owned()),
        ]),
        None,
    )
    .unwrap()
}

/// Mid-deploy, old and new code read each other's rows: a row the old cipher
/// sealed opens here, and a row sealed here opens under the old cipher's context.
#[tokio::test]
async fn rows_written_by_the_old_cipher_and_this_one_read_both_ways() {
    let kms = Arc::new(FakeKms::new());
    let key_id: KmsKeyId = CURSOR_CMK.parse().unwrap();

    let (old_ciphertext, old_arn) = kms
        .encrypt(
            &key_id,
            &old_cipher_context(),
            &Plaintext::new(KEY.as_bytes().to_vec()),
        )
        .await
        .unwrap();
    let old_row = SealedDirect {
        ciphertext: old_ciphertext,
        kms_key_id: old_arn,
        version: SchemeVersion::new(1),
    };
    let reader = CursorApiKeyCipher::reader(kms.clone());
    assert_eq!(reader.decrypt(OWNER, &old_row).await.unwrap().expose(), KEY);

    let writer = CursorApiKeyCipher::writer(kms.clone(), key_id.clone());
    let new_row = writer
        .encrypt(OWNER, CursorApiKey::parse(KEY).unwrap())
        .await
        .unwrap();
    let opened = kms
        .decrypt(&key_id, &new_row.ciphertext, &old_cipher_context())
        .await
        .unwrap();
    assert_eq!(opened.expose(), KEY.as_bytes());
}
