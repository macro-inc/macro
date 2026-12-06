use super::*;
use macro_kms::{FakeKms, KmsOperation};
use std::collections::HashMap;
use std::sync::Arc;

const SECRET: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";

const KEY: &str = "fake-kms-key";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).expect("valid user id")
}

fn writer(kms: &Arc<FakeKms>) -> KmsMcpSecretCipher<Arc<FakeKms>> {
    KmsMcpSecretCipher::writer(Arc::clone(kms), KEY.parse().expect("key id"))
}

#[tokio::test]
async fn a_secret_decrypts_only_for_its_subscriber() {
    let kms = Arc::new(FakeKms::new());
    let cipher = writer(&kms);
    let me = user("macro|me@example.com");
    let secret = SigningSecret::parse(SECRET).expect("valid secret");
    let encrypted = cipher
        .encrypt(&me, McpDeliveryProfile::Mcp, &secret)
        .await
        .expect("encrypted");
    assert_eq!(encrypted.kms_key_id, KEY);
    assert_eq!(encrypted.encryption_version, ENCRYPTION_VERSION.get());

    let reader = KmsMcpSecretCipher::reader(Arc::clone(&kms));
    let decrypted = reader.decrypt(&me, &encrypted).await.expect("decrypts");
    assert_eq!(decrypted.expose().as_str(), SECRET);

    assert!(
        reader
            .decrypt(&user("macro|other@example.com"), &encrypted)
            .await
            .is_err(),
        "a row moved to another user must not decrypt"
    );
}

/// Literal, not from the constants: stored rows were sealed under exactly
/// these contexts, so a changed version or key name would strand them.
#[tokio::test]
async fn the_context_names_purpose_version_and_subscriber() {
    for (profile, version) in [
        (McpDeliveryProfile::Mcp, 1),
        (McpDeliveryProfile::Chatgpt, 2),
    ] {
        let kms = Arc::new(FakeKms::new());
        let me = user("macro|me@example.com");
        let secret = SigningSecret::parse(SECRET).expect("valid secret");
        let encrypted = writer(&kms)
            .encrypt(&me, profile, &secret)
            .await
            .expect("encrypted");
        assert_eq!(encrypted.encryption_version, version);

        let calls = kms.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].operation, KmsOperation::Encrypt);
        assert_eq!(
            calls[0].encryption_context,
            HashMap::from([
                (
                    "macro:purpose".to_owned(),
                    "mcp-event-subscription-secret".to_owned()
                ),
                ("macro:encryption-version".to_owned(), version.to_string()),
                (
                    "macro:user-id".to_owned(),
                    "macro|me@example.com".to_owned()
                ),
            ])
        );
    }
}

#[tokio::test]
async fn an_unknown_scheme_is_refused() {
    let kms = Arc::new(FakeKms::new());
    let cipher = writer(&kms);
    let me = user("macro|me@example.com");
    let secret = SigningSecret::parse(SECRET).expect("valid secret");
    let mut encrypted = cipher
        .encrypt(&me, McpDeliveryProfile::Mcp, &secret)
        .await
        .expect("encrypted");
    encrypted.encryption_version = CHATGPT_ENCRYPTION_VERSION.get() + 1;
    assert!(cipher.decrypt(&me, &encrypted).await.is_err());
}

/// A ChatGPT secret is sealed under its own version, which a build from
/// before delivery profiles (accepting only version 1) refuses, so it can
/// never deliver a ChatGPT row unredacted. This build opens both.
#[tokio::test]
async fn a_chatgpt_secret_needs_a_profile_aware_build() {
    let kms = Arc::new(FakeKms::new());
    let cipher = writer(&kms);
    let me = user("macro|me@example.com");
    let secret = SigningSecret::parse(SECRET).expect("valid secret");
    let mut encrypted = cipher
        .encrypt(&me, McpDeliveryProfile::Chatgpt, &secret)
        .await
        .expect("encrypted");
    assert_eq!(
        encrypted.encryption_version,
        CHATGPT_ENCRYPTION_VERSION.get()
    );
    assert_ne!(encrypted.encryption_version, ENCRYPTION_VERSION.get());

    let decrypted = cipher.decrypt(&me, &encrypted).await.expect("decrypts");
    assert_eq!(decrypted.expose().as_str(), SECRET);

    // The version is bound into the context: relabelled, it does not open.
    encrypted.encryption_version = ENCRYPTION_VERSION.get();
    assert!(cipher.decrypt(&me, &encrypted).await.is_err());
}
