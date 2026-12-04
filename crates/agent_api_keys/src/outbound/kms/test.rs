use std::collections::HashMap;
use std::sync::Arc;

use macro_kms::{FakeKms, KmsCall, KmsCiphertext, KmsKeyArn, KmsOperation, SchemeVersion};

use super::*;

const BOT: &str = "00000000-0000-0000-0000-0000000000aa";
const OTHER_BOT: &str = "00000000-0000-0000-0000-0000000000bb";
const CURSOR_CMK: &str = "arn:aws:kms:us-east-1:123456789012:key/cursor";

/// The compatibility gate: these are the exact `Encrypt` and `Decrypt`
/// parameters the hand-written cipher sent before `macro_kms`, copied from its
/// `encryption_context`. Rows already in `agent_api_keys` decrypt only while
/// this map is byte-for-byte the same.
#[tokio::test]
async fn a_key_is_encrypted_and_decrypted_with_the_context_existing_rows_carry() {
    let kms = Arc::new(FakeKms::new());
    let writer = KmsAgentKeyCipher::writer(kms.clone(), CURSOR_CMK.parse().unwrap());
    let reader = KmsAgentKeyCipher::reader(kms.clone());
    let bot: Uuid = BOT.parse().unwrap();
    let key = ProviderApiKey::parse(ModelProvider::Anthropic, "sk-ant-api03-abc").unwrap();

    let sealed = writer.encrypt(bot, &key).await.unwrap();
    let decrypted = reader
        .decrypt(bot, ModelProvider::Anthropic, &sealed)
        .await
        .unwrap();

    assert_eq!(decrypted.expose(), "sk-ant-api03-abc");
    assert_eq!(sealed.version, SchemeVersion::new(1));
    assert_eq!(sealed.kms_key_id.as_str(), CURSOR_CMK);
    let context = HashMap::from([
        ("macro:purpose".to_owned(), "agent-api-key".to_owned()),
        ("macro:encryption-version".to_owned(), "1".to_owned()),
        (
            "macro:bot-id".to_owned(),
            "00000000-0000-0000-0000-0000000000aa".to_owned(),
        ),
        ("macro:provider".to_owned(), "anthropic".to_owned()),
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

#[tokio::test]
async fn a_key_decrypts_only_for_its_agent_and_provider() {
    let cipher = KmsAgentKeyCipher::writer(FakeKms::new(), CURSOR_CMK.parse().unwrap());
    let bot: Uuid = BOT.parse().unwrap();
    let key = ProviderApiKey::parse(ModelProvider::Anthropic, "sk-ant-api03-abc").unwrap();
    let sealed = cipher.encrypt(bot, &key).await.unwrap();

    assert!(
        cipher
            .decrypt(
                OTHER_BOT.parse().unwrap(),
                ModelProvider::Anthropic,
                &sealed
            )
            .await
            .is_err(),
        "a row moved to another agent must not decrypt"
    );
    assert!(
        cipher
            .decrypt(bot, ModelProvider::OpenAi, &sealed)
            .await
            .is_err(),
        "a row relabelled as another provider must not decrypt"
    );
}

#[tokio::test]
async fn a_row_from_an_unknown_scheme_is_refused_without_calling_kms() {
    let kms = Arc::new(FakeKms::new());
    let reader = KmsAgentKeyCipher::reader(kms.clone());
    let sealed = SealedDirect {
        ciphertext: KmsCiphertext::for_tests(vec![1, 2, 3]),
        kms_key_id: KmsKeyArn::new(CURSOR_CMK.to_owned()).unwrap(),
        version: SchemeVersion::new(2),
    };

    let result = reader
        .decrypt(BOT.parse().unwrap(), ModelProvider::Anthropic, &sealed)
        .await;

    assert!(result.is_err());
    assert_eq!(kms.calls(), vec![]);
}

#[tokio::test]
async fn the_harness_reader_cannot_encrypt() {
    let reader = KmsAgentKeyCipher::reader(FakeKms::new());
    let key = ProviderApiKey::parse(ModelProvider::OpenAi, "sk-proj-abc").unwrap();

    assert!(reader.encrypt(BOT.parse().unwrap(), &key).await.is_err());
}
