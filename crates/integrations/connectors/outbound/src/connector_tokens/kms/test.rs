use super::*;
use crate::connector_tokens::{
    Clock, SigningConnectorTokens, SystemClock, connector_token_audience,
};
use aws_sdk_kms::types::{KeySpec, KeyUsageType};
use base64::Engine;
use connector_token::{PublicKey, Verifier};
use connectors_core::tokens::{ConnectorTokens, TokenSubject};
use macro_env::Environment;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

const ISSUER: &str = "authentication-service-local.example.com";

fn client() -> aws_sdk_kms::Client {
    aws_sdk_kms::Client::new(
        &aws_types::SdkConfig::builder()
            .behavior_version(aws_sdk_kms::config::BehaviorVersion::latest())
            .build(),
    )
}

#[test]
fn takes_a_bare_key_id() {
    for key_id in [
        "1234abcd-12ab-34cd-56ef-1234567890ab",
        "mrk-1234abcd12ab34cd56ef1234567890ab",
        " 1234abcd-12ab-34cd-56ef-1234567890ab\n",
    ] {
        let signer = KmsSigner::new(client(), key_id).unwrap();
        assert_eq!(signer.kid(), key_id.trim());
    }
}

#[test]
fn refuses_an_alias_or_arn() {
    for key_id in [
        "",
        "alias/connector-token-key",
        "arn:aws:kms:us-east-1:111122223333:key/1234abcd-12ab-34cd-56ef-1234567890ab",
        "arn:aws:kms:us-east-1:111122223333:alias/connector-token-key",
        "1234abcd12ab34cd56ef1234567890ab",
        "1234abcd-12ab-34cd-56ef-1234567890ag",
        "mrk-1234",
    ] {
        assert!(KmsSigner::new(client(), key_id).is_err(), "{key_id:?}");
    }
}

/// Mints through LocalStack's KMS with a fresh P-256 signing key and
/// verifies the token with the key's public half under `kid` = its key id,
/// as the connector service trusts it. Needs LocalStack with KMS at
/// `LOCAL_AWS_URL`, e.g. `docker run -d -p 127.0.0.1:4566:4566 -e
/// SERVICES=kms localstack/localstack:4`, then `LOCAL_AWS_URL=http://127.0.0.1:4566
/// cargo test -p connectors_outbound kms -- --ignored`.
#[tokio::test]
#[ignore = "needs LocalStack with KMS at LOCAL_AWS_URL"]
async fn tokens_signed_through_kms_verify_with_its_public_key() {
    let url =
        macro_aws_config::LocalAwsUrl::new().expect("set LOCAL_AWS_URL to a LocalStack with KMS");
    let aws = macro_aws_config::local_aws_config(url.as_ref()).await;
    let kms = aws_sdk_kms::Client::new(&aws);
    let key_id = kms
        .create_key()
        .key_spec(KeySpec::EccNistP256)
        .key_usage(KeyUsageType::SignVerify)
        .send()
        .await
        .unwrap()
        .key_metadata
        .unwrap()
        .key_id;
    let public_der = kms
        .get_public_key()
        .key_id(&key_id)
        .send()
        .await
        .unwrap()
        .public_key
        .unwrap();
    let pem = spki_pem(public_der.as_ref());

    let audience = connector_token_audience(Environment::Local);
    let tokens = SigningConnectorTokens::new(
        KmsSigner::new(kms, &key_id).unwrap(),
        ISSUER,
        audience,
        Arc::new(SystemClock),
    );
    let subject = TokenSubject::user(
        MacroUserIdStr::parse_from_str("macro|kms-test@example.com")
            .unwrap()
            .into_owned(),
    );
    let token = tokens.token(&subject).await.unwrap();

    let verifier = Verifier::new(ISSUER, audience, &[PublicKey { kid: key_id, pem }]).unwrap();
    let claims = verifier.verify(token.expose(), SystemClock.now()).unwrap();
    assert_eq!(claims.sub.as_ref(), "macro|kms-test@example.com");
}

/// An SPKI DER public key as PEM, as `CONNECTOR_TOKEN_PUBLIC_KEYS` holds it.
fn spki_pem(der: &[u8]) -> String {
    let body = base64::engine::general_purpose::STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect();
    format!(
        "-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n",
        lines.join("\n")
    )
}
