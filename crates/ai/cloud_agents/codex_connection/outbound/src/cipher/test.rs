use std::collections::HashMap;
use std::sync::Arc;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use codex_cloud_agents_core::{Credentials, Secret};
use macro_kms::{FakeKms, Kms, KmsCall, KmsCiphertext, KmsKeyId, KmsOperation, Plaintext};

use super::*;
use codex_connection_core::StoredConnection;

const CODEX_CMK: &str = "arn:aws:kms:us-east-1:000000000000:key/codex";
const OWNER: &str = "macro|alice@example.com";

fn state() -> ConnectionState {
    ConnectionState {
        connection: Some(StoredConnection {
            id: uuid::Uuid::now_v7(),
            credentials: Credentials {
                version: 1,
                access_token: Secret::new("large-access-token".repeat(1000)).unwrap(),
                refresh_token: Secret::new("private-refresh-token".into()).unwrap(),
                expires_at: u64::MAX,
                account_id: "account-test".into(),
            },
            environment_id: Some("env-test".into()),
        }),
        attempt: None,
    }
}

fn refresh_token(state: ConnectionState) -> String {
    state
        .connection
        .unwrap()
        .credentials
        .refresh_token
        .expose()
        .to_owned()
}

/// The compatibility gate: the exact `GenerateDataKey` and `Decrypt`
/// parameters the hand-written cipher sent before `macro_kms`, copied from its
/// `context`. Rows already in `codex_connections` decrypt only while this map
/// is byte-for-byte the same.
#[tokio::test]
async fn state_is_sealed_and_opened_with_the_context_existing_rows_carry() {
    let kms = Arc::new(FakeKms::new());
    let cipher = KmsStateCipher::writer(kms.clone(), CODEX_CMK.parse().unwrap());

    let sealed = cipher.encrypt(OWNER, &state()).await.unwrap();
    let opened = cipher.decrypt(OWNER, &sealed).await.unwrap();

    assert_eq!(refresh_token(opened), "private-refresh-token");
    assert_eq!(sealed.version, SchemeVersion::new(1));
    assert_eq!(sealed.kms_key_id.as_str(), CODEX_CMK);
    let context = HashMap::from([
        ("purpose".to_owned(), "codex-oauth-connection".to_owned()),
        ("owner".to_owned(), "macro|alice@example.com".to_owned()),
        ("version".to_owned(), "1".to_owned()),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::GenerateDataKey,
                key_id: CODEX_CMK.to_owned(),
                encryption_context: context.clone(),
            },
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: CODEX_CMK.to_owned(),
                encryption_context: context,
            },
        ]
    );
}

/// The old cipher's associated data: `serde_json::to_vec(&(PURPOSE, VERSION,
/// owner))` with `VERSION: u8`, a JSON array that escapes the owner.
#[test]
fn associated_data_is_the_json_array_existing_rows_carry() {
    let context = context("macro|a\"b@example.com").unwrap();

    assert_eq!(
        context.associated_data(),
        br#"["codex-oauth-connection",1,"macro|a\"b@example.com"]"#.to_vec()
    );
    assert_eq!(
        context.kms_map(),
        HashMap::from([
            ("purpose".to_owned(), "codex-oauth-connection".to_owned()),
            ("owner".to_owned(), "macro|a\"b@example.com".to_owned()),
            ("version".to_owned(), "1".to_owned()),
        ])
    );
}

/// The old `EncryptedState`, as `codex_connections.encrypted_state` rows were
/// serialized before `macro_kms`.
#[derive(serde::Serialize)]
struct OldEncryptedState {
    version: u8,
    ciphertext: Vec<u8>,
    encrypted_data_key: Vec<u8>,
    nonce: Vec<u8>,
    kms_key_id: String,
}

#[test]
fn a_stored_jsonb_envelope_reads_and_writes_back_identically() {
    let stored = r#"{"version":1,"ciphertext":[0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,255],"encrypted_data_key":[1,2,3],"nonce":[9,9,9,9,9,9,9,9,9,9,9,9],"kms_key_id":"arn:aws:kms:us-east-1:000000000000:key/codex"}"#;
    let old = OldEncryptedState {
        version: 1,
        ciphertext: vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 255],
        encrypted_data_key: vec![1, 2, 3],
        nonce: vec![9; 12],
        kms_key_id: CODEX_CMK.to_owned(),
    };

    let envelope: SealedEnvelope = serde_json::from_str(stored).unwrap();

    assert_eq!(serde_json::to_string(&old).unwrap(), stored);
    assert_eq!(serde_json::to_string(&envelope).unwrap(), stored);
    assert_eq!(envelope.version, SchemeVersion::new(1));
    assert_eq!(envelope.nonce.as_bytes(), &[9; 12]);
    assert_eq!(envelope.encrypted_data_key.as_bytes(), &[1, 2, 3]);
    assert_eq!(envelope.kms_key_id.as_str(), CODEX_CMK);
}

/// Old writes, new reads: a row sealed exactly as the hand-written
/// `EnvelopeCipher::encrypt` sealed it, under a data key the fake wraps, then
/// stored as its JSONB object.
#[tokio::test]
async fn a_row_written_by_the_old_cipher_opens_with_the_key_it_recorded() {
    let data_key: [u8; 32] = [7; 32];
    let nonce: [u8; 12] = [9; 12];
    let plaintext = serde_json::to_vec(&state()).unwrap();
    let old_associated_data =
        serde_json::to_vec(&("codex-oauth-connection", 1_u8, "macro|alice@example.com")).unwrap();
    let old_ciphertext = Aes256Gcm::new_from_slice(&data_key)
        .unwrap()
        .encrypt(
            &nonce.into(),
            Payload {
                msg: &plaintext,
                aad: &old_associated_data,
            },
        )
        .unwrap();
    let kms = Arc::new(FakeKms::new());
    let recorded_key: KmsKeyId = CODEX_CMK.parse().unwrap();
    let (encrypted_data_key, _) = kms
        .encrypt(
            &recorded_key,
            &context(OWNER).unwrap(),
            &Plaintext::new(data_key.to_vec()),
        )
        .await
        .unwrap();
    let jsonb = serde_json::json!({
        "version": 1,
        "ciphertext": old_ciphertext,
        "encrypted_data_key": encrypted_data_key.as_bytes(),
        "nonce": nonce,
        "kms_key_id": CODEX_CMK,
    });
    // Configured under a newer key: the row's recorded key still unwraps it.
    let cipher = KmsStateCipher::writer(kms.clone(), "alias/codex-rotated".parse().unwrap());

    let envelope: SealedEnvelope = serde_json::from_value(jsonb.clone()).unwrap();
    let opened = cipher.decrypt(OWNER, &envelope).await.unwrap();

    assert_eq!(refresh_token(opened), "private-refresh-token");
    assert_eq!(serde_json::to_value(&envelope).unwrap(), jsonb);
    let decrypt = kms.calls().pop().unwrap();
    assert_eq!(decrypt.operation, KmsOperation::Decrypt);
    assert_eq!(decrypt.key_id, CODEX_CMK);
}

#[tokio::test]
async fn large_oauth_payload_roundtrips_with_fresh_nonces_and_no_plaintext_at_rest() {
    let cipher = KmsStateCipher::writer(FakeKms::new(), CODEX_CMK.parse().unwrap());

    let first = cipher.encrypt(OWNER, &state()).await.unwrap();
    let second = cipher.encrypt(OWNER, &state()).await.unwrap();
    let decrypted = cipher.decrypt(OWNER, &first).await.unwrap();

    assert_ne!(first.nonce, second.nonce);
    let serialized = serde_json::to_string(&first).unwrap();
    assert!(!serialized.contains("private-refresh-token"));
    assert_eq!(refresh_token(decrypted), "private-refresh-token");
}

#[tokio::test]
async fn owner_swaps_tampering_and_unknown_versions_fail_closed() {
    let cipher = KmsStateCipher::writer(FakeKms::new(), CODEX_CMK.parse().unwrap());
    let sealed = cipher.encrypt(OWNER, &state()).await.unwrap();
    let mut stored = serde_json::to_value(&sealed).unwrap();

    assert!(
        cipher
            .decrypt("macro|bob@example.com", &sealed)
            .await
            .is_err(),
        "a row moved to another owner must not decrypt"
    );

    stored["ciphertext"][0] = serde_json::json!(stored["ciphertext"][0].as_u64().unwrap() ^ 1);
    let tampered: SealedEnvelope = serde_json::from_value(stored.clone()).unwrap();
    assert!(cipher.decrypt(OWNER, &tampered).await.is_err());

    let mut future = serde_json::to_value(&sealed).unwrap();
    future["version"] = serde_json::json!(2);
    let future: SealedEnvelope = serde_json::from_value(future).unwrap();
    assert!(cipher.decrypt(OWNER, &future).await.is_err());

    let mut no_nonce = serde_json::to_value(&sealed).unwrap();
    no_nonce["nonce"] = serde_json::json!([]);
    assert!(serde_json::from_value::<SealedEnvelope>(no_nonce).is_err());

    let mut no_key_id = serde_json::to_value(&sealed).unwrap();
    no_key_id["kms_key_id"] = serde_json::json!("");
    assert!(serde_json::from_value::<SealedEnvelope>(no_key_id).is_err());
}

#[tokio::test]
async fn state_over_512_kib_is_refused_before_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = KmsStateCipher::writer(kms.clone(), CODEX_CMK.parse().unwrap());
    let mut oversized = state();
    if let Some(connection) = oversized.connection.as_mut() {
        connection.credentials.account_id = "a".repeat(512 * 1024);
    }

    let result = cipher.encrypt(OWNER, &oversized).await;

    assert!(matches!(result, Err(ConnectionError::Encryption)));
    assert!(kms.calls().is_empty());
}

/// The old `EncryptedState` as the hand-written cipher read it back.
#[derive(serde::Deserialize)]
struct OldEncryptedStateRead {
    version: u8,
    ciphertext: Vec<u8>,
    encrypted_data_key: Vec<u8>,
    nonce: Vec<u8>,
    kms_key_id: String,
}

/// New writes, old reads: a row this cipher seals is read the way the
/// hand-written cipher read it, so a replica still on the old code opens a
/// connection saved mid-deploy: its JSONB parses as the old struct, the data
/// key unwraps under the literal old context, and AES-256-GCM opens with the
/// literal old JSON associated data.
#[tokio::test]
async fn a_row_written_by_this_cipher_opens_with_the_old_cipher() {
    let kms = Arc::new(FakeKms::new());
    let key_id: KmsKeyId = CODEX_CMK.parse().unwrap();
    let cipher = KmsStateCipher::writer(kms.clone(), key_id.clone());
    let sealed = cipher.encrypt(OWNER, &state()).await.unwrap();
    let jsonb = serde_json::to_value(&sealed).unwrap();

    let old: OldEncryptedStateRead = serde_json::from_value(jsonb).unwrap();
    assert_eq!(old.version, 1);
    assert_eq!(old.kms_key_id, CODEX_CMK);
    let old_context = EncryptionContext::unmigrated(
        Purpose::new("codex-oauth-connection"),
        SchemeVersion::new(1),
        HashMap::from([
            ("purpose".to_owned(), "codex-oauth-connection".to_owned()),
            ("owner".to_owned(), OWNER.to_owned()),
            ("version".to_owned(), "1".to_owned()),
        ]),
        None,
    )
    .unwrap();
    let data_key = kms
        .decrypt(
            &old.kms_key_id.parse().unwrap(),
            &KmsCiphertext::for_tests(old.encrypted_data_key),
            &old_context,
        )
        .await
        .unwrap();
    let nonce: [u8; 12] = old.nonce.try_into().unwrap();
    let old_associated_data = serde_json::to_vec(&("codex-oauth-connection", 1_u8, OWNER)).unwrap();
    let plaintext = Aes256Gcm::new_from_slice(data_key.expose())
        .unwrap()
        .decrypt(
            &nonce.into(),
            Payload {
                msg: &old.ciphertext,
                aad: &old_associated_data,
            },
        )
        .unwrap();
    let opened: ConnectionState = serde_json::from_slice(&plaintext).unwrap();

    assert_eq!(refresh_token(opened), "private-refresh-token");
}
