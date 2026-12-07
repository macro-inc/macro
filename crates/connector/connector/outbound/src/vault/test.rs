use std::collections::HashMap;
use std::sync::Arc;

use connector_core::model::{ConnectionId, Credential, Error, Sealed, Secret};
use connector_core::ports::outbound::Vault;
use macro_kms::{EnvelopeCipher, FakeKms, KmsError, KmsKeyId, KmsOperation};
use macro_user_id::user_id::MacroUserIdStr;

use super::{KmsVault, context, decode};

const KEY: &str = "alias/connector-credentials";

fn key() -> KmsKeyId {
    KmsKeyId::new(KEY.to_owned()).unwrap()
}

fn alice() -> connector_core::model::MacroUserId {
    MacroUserIdStr::try_from_email("vault-ctx-alice@example.com").unwrap()
}

fn token() -> Credential {
    Credential::Token {
        access: Secret("access-token".into()),
        refresh: Some(Secret("refresh-token".into())),
        expires_at: Some(1_900_000_000),
    }
}

#[tokio::test]
async fn passes_the_vault_contract_on_fake_kms() {
    connector_testkit::contracts::vault(&KmsVault::new(FakeKms::new(), key())).await;
}

/// The exact KMS context: never change it, stored credentials stop opening.
/// The user is bound by digest, so CloudTrail never sees the email address.
#[tokio::test]
async fn binds_the_user_digest_and_connection_in_the_kms_context() {
    let kms = Arc::new(FakeKms::new());
    let vault = KmsVault::new(kms.clone(), key());
    let id = ConnectionId("conn_1".into());

    vault.seal(&alice(), &id, &token()).await.unwrap();

    let calls = kms.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].operation, KmsOperation::GenerateDataKey);
    assert_eq!(calls[0].key_id, KEY);
    assert_eq!(
        calls[0].encryption_context,
        HashMap::from([
            (
                "macro:purpose".to_owned(),
                "connector-credential".to_owned()
            ),
            ("macro:encryption-version".to_owned(), "1".to_owned()),
            (
                "macro:user-sha256".to_owned(),
                "6c338bc5642f3d519a5e385c5dbf948c1bdcb06d9101aae45eaa979bb8222a03".to_owned()
            ),
            ("macro:connection-id".to_owned(), "conn_1".to_owned()),
        ])
    );
    assert!(
        !format!("{:?}", calls[0].encryption_context).contains("example.com"),
        "the email reached the KMS context"
    );
}

/// Pins the stored layout and the sealed JSON.
#[tokio::test]
async fn stores_the_documented_layout_and_json() {
    let kms = Arc::new(FakeKms::new());
    let vault = KmsVault::new(kms.clone(), key());
    let id = ConnectionId("conn_layout".into());
    let credentials = Credential::ClientCredentials {
        client_id: "typed-id".into(),
        client_secret: Secret("typed-secret".into()),
        token: Some((Secret("minted".into()), 42)),
    };

    for (credential, json) in [
        (
            token(),
            r#"{"v":1,"credential":{"kind":"token","access":"access-token","refresh":"refresh-token","expires_at":1900000000}}"#,
        ),
        (
            credentials,
            r#"{"v":1,"credential":{"kind":"client_credentials","client_id":"typed-id","client_secret":"typed-secret","token":{"token":"minted","expires_at":42}}}"#,
        ),
    ] {
        let sealed = vault.seal(&alice(), &id, &credential).await.unwrap();

        assert_eq!(sealed.0[0], 1, "format byte");
        assert_eq!(&sealed.0[1..3], &(KEY.len() as u16).to_be_bytes());
        assert_eq!(&sealed.0[3..3 + KEY.len()], KEY.as_bytes());

        let envelope = decode(&sealed.0).unwrap();
        let plaintext = EnvelopeCipher::reader(kms.clone())
            .open(&context(&alice(), &id).unwrap(), &envelope)
            .await
            .unwrap();
        assert_eq!(std::str::from_utf8(plaintext.expose()).unwrap(), json);
    }
}

#[tokio::test]
async fn an_outage_or_a_key_refusal_is_unavailable_and_a_bad_ciphertext_needs_reauth() {
    let kms = Arc::new(FakeKms::new());
    let vault = KmsVault::new(kms.clone(), key());
    let id = ConnectionId("conn_outage".into());
    let sealed = vault.seal(&alice(), &id, &token()).await.unwrap();

    kms.fail_next(KmsError::unavailable());
    assert_eq!(
        vault.open(&alice(), &id, &sealed).await.err(),
        Some(Error::Unavailable)
    );

    // Access denied, key disabled or gone: the KMS cut, or a policy slip.
    kms.fail_next(KmsError::refused());
    assert_eq!(
        vault.open(&alice(), &id, &sealed).await.err(),
        Some(Error::Unavailable)
    );

    kms.fail_next(KmsError::bad_ciphertext());
    assert_eq!(
        vault.open(&alice(), &id, &sealed).await.err(),
        Some(Error::NeedsReauth(id.clone()))
    );

    // Sealed for another connection: KMS refuses the context.
    let other = ConnectionId("conn_other".into());
    assert_eq!(
        vault.open(&alice(), &other, &sealed).await.err(),
        Some(Error::NeedsReauth(other.clone()))
    );

    kms.fail_next(KmsError::unavailable());
    assert_eq!(
        vault.seal(&alice(), &id, &token()).await.err(),
        Some(Error::Unavailable)
    );

    // Nothing was spent: the value still opens.
    assert!(vault.open(&alice(), &id, &sealed).await.is_ok());
}

#[tokio::test]
async fn an_unknown_format_or_payload_version_needs_reauth() {
    let kms = Arc::new(FakeKms::new());
    let vault = KmsVault::new(kms.clone(), key());
    let id = ConnectionId("conn_version".into());

    let mut sealed = vault.seal(&alice(), &id, &token()).await.unwrap();
    sealed.0[0] = 2;
    assert_eq!(
        vault.open(&alice(), &id, &sealed).await.err(),
        Some(Error::NeedsReauth(id.clone()))
    );

    // A well-sealed payload with another version.
    let envelope = EnvelopeCipher::writer(kms.clone(), key())
        .seal(
            &context(&alice(), &id).unwrap(),
            &macro_kms::Plaintext::new(
                br#"{"v":2,"credential":{"kind":"key","key":"k"}}"#.to_vec(),
            ),
        )
        .await
        .unwrap();
    let sealed = Sealed(super::encode(&envelope).unwrap());
    assert_eq!(
        vault.open(&alice(), &id, &sealed).await.err(),
        Some(Error::NeedsReauth(id.clone()))
    );
}
