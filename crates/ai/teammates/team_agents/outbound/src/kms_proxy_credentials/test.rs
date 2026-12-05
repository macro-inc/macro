use std::sync::Mutex;

use super::*;

/// What the fake has encrypted: each plaintext with its context.
type Encrypted = Vec<(HashMap<String, String>, Vec<u8>)>;

/// Stands in for KMS: "encrypts" by keeping the plaintext with its context,
/// and decrypts only under the same key and context, as KMS does.
#[derive(Default)]
struct FakeKms {
    encrypted: Mutex<Encrypted>,
    decrypts: Mutex<u32>,
}

impl KmsCiphertexts for FakeKms {
    async fn encrypt(
        &self,
        encryption_context: HashMap<String, String>,
        plaintext: &[u8],
    ) -> Result<(Vec<u8>, String), KmsError> {
        let mut encrypted = self.encrypted.lock().unwrap();
        encrypted.push((encryption_context, plaintext.to_vec()));
        let index = u8::try_from(encrypted.len() - 1).unwrap();
        Ok((vec![index], "arn:aws:kms:us-east-1:1:key/proxy".to_owned()))
    }

    async fn decrypt(
        &self,
        kms_key_id: &str,
        ciphertext: &[u8],
        encryption_context: HashMap<String, String>,
    ) -> Result<Zeroizing<Vec<u8>>, KmsError> {
        *self.decrypts.lock().unwrap() += 1;
        if kms_key_id != "arn:aws:kms:us-east-1:1:key/proxy" {
            return Err(KmsError);
        }
        let encrypted = self.encrypted.lock().unwrap();
        let (context, plaintext) = encrypted.get(usize::from(ciphertext[0])).ok_or(KmsError)?;
        if *context != encryption_context {
            return Err(KmsError);
        }
        Ok(Zeroizing::new(plaintext.clone()))
    }
}

const PROXY: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0001);
const OTHER_PROXY: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0002);

#[tokio::test]
async fn a_sign_in_round_trips_bound_to_its_proxy() {
    let cipher = KmsProxyCredentials::new(FakeKms::default());
    // A password may hold colons; the username's length keeps them apart.
    let credentials = ProxyCredentials {
        username: ProxySecret::new("user:one".to_owned()),
        password: ProxySecret::new("pa:ss:word".to_owned()),
    };

    let encrypted = cipher.encrypt(PROXY, &credentials).await.unwrap();

    assert_eq!(encrypted.encryption_version, 1);
    assert_eq!(encrypted.kms_key_id, "arn:aws:kms:us-east-1:1:key/proxy");
    assert_eq!(
        cipher.kms.encrypted.lock().unwrap()[0].0,
        HashMap::from([
            ("macro:purpose".to_owned(), "agent-browser-proxy".to_owned()),
            (
                "macro:proxy_id".to_owned(),
                "0193a1b2-0000-7000-8000-000000000001".to_owned()
            ),
        ])
    );
    assert_eq!(
        cipher.kms.encrypted.lock().unwrap()[0].1,
        b"\x00\x08user:onepa:ss:word".to_vec()
    );
    assert_eq!(
        cipher.decrypt(PROXY, &encrypted).await.unwrap(),
        credentials
    );
}

#[tokio::test]
async fn a_sign_in_copied_to_another_proxy_does_not_decrypt() {
    let cipher = KmsProxyCredentials::new(FakeKms::default());
    let credentials = ProxyCredentials {
        username: ProxySecret::new("shared".to_owned()),
        password: ProxySecret::new("s3cret".to_owned()),
    };
    let encrypted = cipher.encrypt(PROXY, &credentials).await.unwrap();

    let error = cipher.decrypt(OTHER_PROXY, &encrypted).await.unwrap_err();

    assert!(matches!(error, ProxyCredentialsError::Kms(_)));
    assert!(!format!("{error} {error:?}").contains("s3cret"));
}

#[tokio::test]
async fn an_unknown_encryption_version_is_refused_before_kms() {
    let cipher = KmsProxyCredentials::new(FakeKms::default());
    let encrypted = EncryptedProxyCredentials {
        ciphertext: vec![0],
        kms_key_id: "arn:aws:kms:us-east-1:1:key/proxy".to_owned(),
        encryption_version: 2,
    };

    let error = cipher.decrypt(PROXY, &encrypted).await.unwrap_err();

    assert!(matches!(
        error,
        ProxyCredentialsError::UnsupportedVersion(2)
    ));
    assert_eq!(*cipher.kms.decrypts.lock().unwrap(), 0);
}

#[tokio::test]
async fn plaintext_shorter_than_its_username_is_malformed() {
    let kms = FakeKms::default();
    kms.encrypted
        .lock()
        .unwrap()
        .push((encryption_context(PROXY), b"\x00\x09short".to_vec()));
    let cipher = KmsProxyCredentials::new(kms);
    let encrypted = EncryptedProxyCredentials {
        ciphertext: vec![0],
        kms_key_id: "arn:aws:kms:us-east-1:1:key/proxy".to_owned(),
        encryption_version: 1,
    };

    let error = cipher.decrypt(PROXY, &encrypted).await.unwrap_err();

    assert!(matches!(error, ProxyCredentialsError::MalformedPlaintext));
    assert!(!format!("{error} {error:?}").contains("short"));
}
