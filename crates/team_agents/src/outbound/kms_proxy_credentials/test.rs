use std::sync::Arc;

use macro_kms::{FakeKms, KmsCall, KmsCiphertext, KmsKeyArn, KmsOperation};

use super::*;

const PROXY: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0001);
const OTHER_PROXY: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0002);
const PROXY_CMK: &str = "arn:aws:kms:us-east-1:1:key/proxy";

/// The compatibility gate: the exact `Encrypt` and `Decrypt` parameters and
/// plaintext encoding the hand-written cipher used before `macro_kms` (PR
/// #12800). Rows already in `agent_browser_proxies` decrypt only while these
/// are byte-for-byte the same: no `macro:encryption-version`, and
/// `macro:proxy_id` with an underscore.
#[tokio::test]
async fn a_sign_in_is_encrypted_and_decrypted_with_the_context_existing_rows_carry() {
    let kms = Arc::new(FakeKms::new());
    let cipher = KmsProxyCredentials::new(kms.clone(), PROXY_CMK.parse().unwrap());
    // A password may hold colons; the username's length keeps them apart.
    let credentials = ProxyCredentials {
        username: ProxySecret::new("user:one".to_owned()),
        password: ProxySecret::new("pa:ss:word".to_owned()),
    };

    let sealed = cipher.encrypt(PROXY, &credentials).await.unwrap();
    let decrypted = cipher.decrypt(PROXY, &sealed).await.unwrap();

    assert_eq!(decrypted, credentials);
    assert_eq!(sealed.version, SchemeVersion::new(1));
    assert_eq!(sealed.kms_key_id.as_str(), PROXY_CMK);
    let kms_context = HashMap::from([
        ("macro:purpose".to_owned(), "agent-browser-proxy".to_owned()),
        (
            "macro:proxy_id".to_owned(),
            "0193a1b2-0000-7000-8000-000000000001".to_owned(),
        ),
    ]);
    assert_eq!(
        kms.calls(),
        vec![
            KmsCall {
                operation: KmsOperation::Encrypt,
                key_id: PROXY_CMK.to_owned(),
                encryption_context: kms_context.clone(),
            },
            // Decrypt names the key the row recorded, as before.
            KmsCall {
                operation: KmsOperation::Decrypt,
                key_id: PROXY_CMK.to_owned(),
                encryption_context: kms_context,
            },
        ]
    );
    let plaintext = DirectCipher::reader(kms.clone())
        .open(&context(PROXY).unwrap(), &sealed)
        .await
        .unwrap();
    assert_eq!(plaintext.expose(), b"\x00\x08user:onepa:ss:word");
}

#[tokio::test]
async fn a_sign_in_copied_to_another_proxy_does_not_decrypt() {
    let cipher = KmsProxyCredentials::new(FakeKms::new(), PROXY_CMK.parse().unwrap());
    let credentials = ProxyCredentials {
        username: ProxySecret::new("shared".to_owned()),
        password: ProxySecret::new("s3cret".to_owned()),
    };
    let sealed = cipher.encrypt(PROXY, &credentials).await.unwrap();

    let error = cipher.decrypt(OTHER_PROXY, &sealed).await.unwrap_err();

    assert!(matches!(error, ProxyCredentialsError::Cipher(_)));
    assert!(!format!("{error} {error:?}").contains("s3cret"));
}

#[tokio::test]
async fn an_unknown_encryption_version_is_refused_before_kms() {
    let kms = Arc::new(FakeKms::new());
    let cipher = KmsProxyCredentials::new(kms.clone(), PROXY_CMK.parse().unwrap());
    let sealed = SealedDirect {
        ciphertext: KmsCiphertext::for_tests(vec![0]),
        kms_key_id: KmsKeyArn::new(PROXY_CMK.to_owned()).unwrap(),
        version: SchemeVersion::new(2),
    };

    let error = cipher.decrypt(PROXY, &sealed).await.unwrap_err();

    assert!(matches!(
        error,
        ProxyCredentialsError::Cipher(CipherError::UnsupportedVersion(2))
    ));
    assert_eq!(kms.calls(), vec![]);
}

#[tokio::test]
async fn plaintext_shorter_than_its_username_is_malformed() {
    let kms = Arc::new(FakeKms::new());
    let sealed = DirectCipher::writer(kms.clone(), PROXY_CMK.parse().unwrap())
        .seal(
            &context(PROXY).unwrap(),
            &Plaintext::new(b"\x00\x09short".to_vec()),
        )
        .await
        .unwrap();
    let cipher = KmsProxyCredentials::new(kms, PROXY_CMK.parse().unwrap());

    let error = cipher.decrypt(PROXY, &sealed).await.unwrap_err();

    assert!(matches!(error, ProxyCredentialsError::MalformedPlaintext));
    assert!(!format!("{error} {error:?}").contains("short"));
}
