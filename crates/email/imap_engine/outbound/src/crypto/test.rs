mod fleet;
use super::*;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// A cipher whose KMS is a synthetic server at `address`, through the real
/// AWS adapter, so its refusals and outages are classified as in production.
fn aws_cipher(address: std::net::SocketAddr) -> KmsCipher<macro_kms::AwsKms> {
    use aws_sdk_kms::config::{
        BehaviorVersion, Credentials as AwsCredentials, Region, SharedCredentialsProvider,
        retry::RetryConfig,
    };
    let config = macro_aws_config::SdkConfig::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(SharedCredentialsProvider::new(AwsCredentials::new(
            "test",
            "test",
            None,
            None,
            "synthetic",
        )))
        .endpoint_url(format!("http://{address}"))
        .retry_config(RetryConfig::standard().with_max_attempts(1))
        .build();
    KmsCipher::new(
        macro_kms::AwsKms::new(&config),
        "alias/synthetic".parse().unwrap(),
    )
    .unwrap()
}

#[test]
fn the_kms_context_binds_the_owner_without_logging_their_address() {
    let id = Uuid::from_u128(7);
    let context = context(id, "macro|owner@example.com").unwrap().kms_map();
    assert!(context.values().all(|value| !value.contains('@')));
    assert_eq!(
        context,
        super::context(id, "macro|owner@example.com")
            .unwrap()
            .kms_map()
    );
    assert_ne!(
        context["owner_sha256"],
        super::context(id, "macro|other@example.com")
            .unwrap()
            .kms_map()["owner_sha256"]
    );
}

#[tokio::test]
async fn kms_decrypt_distinguishes_unreadable_ciphertext_from_service_outages() {
    for (code, status, expected) in [
        (
            "IncorrectKeyException",
            400,
            Some("credentials_unavailable"),
        ),
        (
            "InvalidCiphertextException",
            400,
            Some("credentials_unavailable"),
        ),
        ("KMSInternalException", 500, Some("credentials_unavailable")),
        (
            "KeyUnavailableException",
            500,
            Some("credentials_unavailable"),
        ),
        ("NotFoundException", 400, Some("credentials_unavailable")),
        ("DisabledException", 400, Some("credentials_unavailable")),
        ("Malformed", 200, Some("credentials_unavailable")),
        ("Recovered", 200, None),
    ] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let login = Login {
            endpoint: Endpoint {
                host: "mail.example.com".into(),
                port: 993,
                tls: TlsMode::Implicit,
                username: "user@example.com".into(),
            },
            password: Secret("synthetic-password".into()),
        };
        let credentials = Credentials {
            features: None,
            binding: None,
            user_id: "owner".into(),
            email: "user@example.com".into(),
            imap: login.clone(),
            smtp: login,
        };
        let plaintext = if code == "Malformed" {
            b"[".to_vec()
        } else {
            serde_json::to_vec(&credentials).unwrap()
        };
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut length = 0;
            loop {
                let mut line = String::new();
                assert!(socket.read_line(&mut line).await.unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse::<usize>().unwrap();
                }
            }
            // Consume only this synthetic request; never log authorization or payloads.
            assert!(length < 16 * 1024);
            let mut body = vec![0; length];
            socket.read_exact(&mut body).await.unwrap();
            use base64::{Engine as _, engine::general_purpose::STANDARD};
            let response = if status == 200 {
                serde_json::json!({"Plaintext": STANDARD.encode(plaintext)})
            } else {
                serde_json::json!({"__type": code, "message": "synthetic key service failure"})
            }
            .to_string();
            socket.get_mut().write_all(format!(
                "HTTP/1.1 {status} Synthetic\r\nContent-Type: application/x-amz-json-1.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                response.len(),
            ).as_bytes()).await.unwrap();
            socket.get_mut().flush().await.unwrap();
        });
        let cipher = aws_cipher(address);
        let result = cipher
            .decrypt(Uuid::now_v7(), "synthetic-owner", &[1, 2, 3])
            .await;
        if let Some(expected) = expected {
            assert_eq!(serde_json::to_value(result.unwrap_err()).unwrap(), expected);
        } else {
            let recovered = result.unwrap();
            assert_eq!(recovered.imap.endpoint.host, credentials.imap.endpoint.host);
            assert_eq!(
                recovered.smtp.endpoint.username,
                credentials.smtp.endpoint.username
            );
            assert_eq!(recovered.imap.endpoint.tls, credentials.imap.endpoint.tls);
        }
        server.await.unwrap();
    }
}

fn synthetic_credentials(owner: &str) -> Credentials {
    let login = Login {
        endpoint: Endpoint {
            host: "mail.example.com".into(),
            port: 993,
            tls: TlsMode::Implicit,
            username: "user@example.com".into(),
        },
        password: Secret("synthetic-password".into()),
    };
    Credentials {
        features: None,
        binding: None,
        user_id: owner.into(),
        email: "user@example.com".into(),
        imap: login.clone(),
        smtp: login,
    }
}

/// What the hand-written cipher sent KMS before `macro_kms`, from its literal
/// map: dev already holds rows written under it, and it stands in for that
/// code during a deploy where both run.
fn old_cipher_context(id: Uuid, owner: &str) -> EncryptionContext {
    let owner_digest: String = Sha256::digest(owner.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    EncryptionContext::unmigrated(
        Purpose::new("imap-credentials-v1"),
        SchemeVersion::new(1),
        HashMap::from([
            ("purpose".to_owned(), "imap-credentials-v1".to_owned()),
            ("object_id".to_owned(), id.to_string()),
            ("owner_sha256".to_owned(), owner_digest),
        ]),
        None,
    )
    .unwrap()
}

/// Old and new code read each other's credential documents: one the old
/// cipher sealed (its literal context, its JSON) opens here, and one sealed
/// here opens under the old context as the same JSON.
#[tokio::test]
async fn documents_written_by_the_old_cipher_and_this_one_read_both_ways() {
    use std::sync::Arc;
    let kms = Arc::new(macro_kms::FakeKms::new());
    let key: KmsKeyId = "alias/imap-credentials".parse().unwrap();
    let cipher = KmsCipher::new(kms.clone(), key.clone()).unwrap();
    let id = Uuid::from_u128(7);
    let owner = "macro|owner@example.com";

    let (old_ciphertext, _) = kms
        .encrypt(
            &key,
            &old_cipher_context(id, owner),
            &Plaintext::new(serde_json::to_vec(&synthetic_credentials(owner)).unwrap()),
        )
        .await
        .unwrap();
    let opened = cipher
        .decrypt(id, owner, old_ciphertext.as_bytes())
        .await
        .unwrap();
    assert_eq!(opened.user_id, owner);
    assert_eq!(opened.imap.endpoint.host, "mail.example.com");

    let sealed = cipher
        .encrypt(id, owner, &synthetic_credentials(owner))
        .await
        .unwrap();
    let old_opened = kms
        .decrypt(
            &key,
            &KmsCiphertext::from_stored(sealed),
            &old_cipher_context(id, owner),
        )
        .await
        .unwrap();
    let document: Credentials = serde_json::from_slice(old_opened.expose()).unwrap();
    assert_eq!(document.user_id, owner);
    assert_eq!(document.smtp.endpoint.username, "user@example.com");
}
