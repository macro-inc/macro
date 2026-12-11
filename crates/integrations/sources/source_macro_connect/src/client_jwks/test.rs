use super::*;
use crate::{ConnectorConfig, GrantsRepo};
use connector_client::LocalSigner;
use p256::pkcs8::EncodePublicKey as _;
use serde_json::json;
use std::collections::HashMap;
use url::Url;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Stand-in KMS: the public halves of fixed P-256 keys, by key id.
struct StandInKms(HashMap<String, p256::PublicKey>);

impl StandInKms {
    fn with(ids: &[(&str, u8)]) -> Self {
        Self(
            ids.iter()
                .map(|(id, seed)| {
                    let secret = p256::SecretKey::from_slice(&[*seed; 32]).unwrap();
                    ((*id).to_owned(), secret.public_key())
                })
                .collect(),
        )
    }
}

#[async_trait::async_trait]
impl PublicKeys for StandInKms {
    async fn public_key(&self, key: &KmsKeyId) -> Result<(Vec<u8>, String), KmsError> {
        // An ARN names the same key; KMS answers with its bare id.
        let id = key.as_str().rsplit('/').next().unwrap_or(key.as_str());
        let public = self.0.get(id).ok_or(KmsError::refused())?;
        let der = public.to_public_key_der().unwrap().as_bytes().to_vec();
        Ok((der, id.to_owned()))
    }
}

#[tokio::test]
async fn every_listed_key_is_published_under_its_bare_key_id() {
    let kms = StandInKms::with(&[("1111-current", 7), ("2222-next", 9)]);

    let jwks = client_jwks(
        &kms,
        &[
            "arn:aws:kms:us-east-1:123456789012:key/1111-current".to_owned(),
            "2222-next".to_owned(),
        ],
    )
    .await
    .unwrap();

    assert_eq!(jwks.keys.len(), 2);
    assert_eq!(jwks.keys[0].kid, "1111-current");
    assert_eq!(jwks.keys[1].kid, "2222-next");
    let expected = Jwk::from_public_key(kms.0.get("1111-current").unwrap());
    assert_eq!(jwks.keys[0].x, expected.x);
    assert_eq!(jwks.keys[0].y, expected.y);
    let published = serde_json::to_value(&jwks).unwrap();
    for key in published["keys"].as_array().unwrap() {
        assert!(key.get("d").is_none(), "a private member was published");
        assert_eq!(key["kty"], "EC");
        assert_eq!(key["crv"], "P-256");
        assert_eq!(key["use"], "sig");
        assert_eq!(key["alg"], "ES256");
    }
}

/// A key that can't be read fails the whole set, never a partial one.
#[tokio::test]
async fn an_unreadable_key_fails_the_set() {
    let kms = StandInKms::with(&[("1111-current", 7)]);

    let error = client_jwks(&kms, &["1111-current".to_owned(), "missing".to_owned()])
        .await
        .unwrap_err();

    assert!(format!("{error:?}").contains("missing"), "{error:?}");
}

/// The stand-in connector's metadata, with its token endpoint answering
/// a client-credentials login with `status`.
async fn connector(status: u16) -> MockServer {
    let server = MockServer::start().await;
    let base = server.uri();
    Mock::given(method("GET"))
        .and(path("/.well-known/oauth-authorization-server"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "pushed_authorization_request_endpoint": format!("{base}/par"),
            "token_endpoint": format!("{base}/token"),
            "revocation_endpoint": format!("{base}/revoke"),
            "grant_management_endpoint": format!("{base}/grants"),
            "jwks_uri": format!("{base}/jwks.json"),
            "connector_proxy_endpoint": format!("{base}/proxy"),
            "connector_providers_endpoint": format!("{base}/providers"),
        })))
        .mount(&server)
        .await;
    let answer = if status == 200 {
        ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "client-token", "token_type": "DPoP", "expires_in": 300,
        }))
    } else {
        ResponseTemplate::new(status).set_body_json(json!({
            "error": "invalid_client", "error_description": "unknown key id",
        }))
    };
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=client_credentials"))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

fn login_check(server: &MockServer) -> ConnectorLoginCheck {
    let base = Url::parse(&server.uri()).unwrap();
    let cipher = || {
        macro_kms::DirectCipher::writer(
            Arc::new(macro_kms::FakeKms::new()) as Arc<dyn macro_kms::Kms>,
            KmsKeyId::new("alias/test".to_owned()).unwrap(),
        )
    };
    let config = ConnectorConfig {
        issuer: base.clone(),
        api_url: base,
        client_id: "macro-test".to_owned(),
        signer: Arc::new(LocalSigner::generate("test-macro").unwrap()),
        redirect_uri: Url::parse("http://localhost:3000/app/connectors/callback").unwrap(),
        grant_cipher: cipher(),
        authorize_origin: None,
    };
    // The login check never touches the database.
    let pool = sqlx::PgPool::connect_lazy("postgres://unused@localhost/unused").unwrap();
    ConnectorLoginCheck::new(Arc::new(ConnectorAccess::new(
        config,
        GrantsRepo::new(pool, cipher()),
        integrations_outbound::redirects::VendorRedirects::new(
            integrations_outbound::guarded_http::AddressPolicy::AnyAddress,
        )
        .unwrap(),
    )))
}

#[tokio::test]
async fn the_login_check_signs_one_real_login() {
    let server = connector(200).await;

    assert!(login_check(&server).run().await);

    let logins = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| request.url.path() == "/token")
        .collect::<Vec<_>>();
    assert_eq!(logins.len(), 1);
    let body = String::from_utf8_lossy(&logins[0].body).into_owned();
    assert!(body.contains("client_assertion="), "{body}");
    assert!(logins[0].headers.contains_key("dpop"));
}

/// A refused login is reported, not raised: the service keeps running.
#[tokio::test]
async fn a_refused_login_is_reported_without_failing() {
    let server = connector(401).await;

    assert!(!login_check(&server).run().await);
}
