mod localstack;
mod stub;

use std::time::Duration;

use connector_core::model::{ClientAuth, ClientId, ConnectionId, Error, ProviderId, Secret};
use connector_core::ports::outbound::{Secrets, Vault};
use macro_kms::{AwsKms, KmsKeyId};

use super::*;
use crate::vault::KmsVault;
use localstack::LocalStack;
use stub::StubSecretsManager;

const KEY_1: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";

/// The documented example: a service section, a provider with a retired
/// client, one with keys, one public client.
const DOCUMENT: &str = r#"{
  "service": {
    "sealer": { "current": 1, "keys": { "1": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=" } }
  },
  "providers": {
    "notion": {
      "clients": {
        "current": { "id": "client-2", "secret": "notion-secret-2", "auth": "basic" },
        "retired": [{ "id": "client-1", "secret": "notion-secret-1", "auth": "post" }]
      }
    },
    "github-app": {
      "clients": { "current": { "id": "Iv1.abc", "secret": "github-client-secret", "auth": "post" } },
      "keys": { "app_id": "12345", "private_key": "github-private-key-pem" }
    },
    "acme-public": {
      "clients": { "current": { "id": "public-client", "auth": "none" } }
    }
  }
}"#;

/// Every secret value in `DOCUMENT`.
const SECRET_VALUES: [&str; 6] = [
    KEY_1,
    "notion-secret-2",
    "notion-secret-1",
    "github-client-secret",
    "12345",
    "github-private-key-pem",
];

fn notion() -> ProviderId {
    ProviderId("notion".into())
}

fn nobody() -> ProviderId {
    ProviderId("nobody".into())
}

#[test]
fn reads_the_documented_shape() {
    let document = SecretsDocument::parse("example", DOCUMENT).unwrap();

    let notion = document.provider(&notion()).unwrap();
    let clients = notion.clients.unwrap();
    assert_eq!(clients.current.id, ClientId("client-2".into()));
    assert_eq!(
        clients.current.secret,
        Some(Secret("notion-secret-2".into()))
    );
    assert_eq!(clients.current.auth, ClientAuth::Basic);
    assert_eq!(clients.retired.len(), 1);
    assert_eq!(clients.retired[0].id, ClientId("client-1".into()));
    assert_eq!(clients.retired[0].auth, ClientAuth::Post);
    assert!(notion.keys.is_empty());

    let github = document.provider(&ProviderId("github-app".into())).unwrap();
    assert_eq!(github.keys["app_id"], Secret("12345".into()));
    assert_eq!(
        github.keys["private_key"],
        Secret("github-private-key-pem".into())
    );

    let public = document
        .provider(&ProviderId("acme-public".into()))
        .unwrap();
    let public = public.clients.unwrap().current;
    assert_eq!((public.secret, public.auth), (None, ClientAuth::None));

    let service = document.service().unwrap();
    assert_eq!(service.sealer.current, 1);

    assert_eq!(document.provider(&nobody()).err(), Some(Error::NotFound));

    let debug = format!("{document:?}");
    for value in SECRET_VALUES {
        assert!(!debug.contains(value), "{value} is in the Debug output");
    }
}

#[test]
fn refuses_invalid_documents_without_quoting_secrets() {
    let client =
        |body: &str| format!(r#"{{ "providers": {{ "p": {{ "clients": {{ {body} }} }} }} }}"#);
    let cases = [
        (
            client(
                r#""current": { "id": "a", "secret": "s1-value", "auth": "basic" },
                   "retired": [{ "id": "a", "secret": "s2-value", "auth": "post" }]"#,
            ),
            "provider p lists client a twice",
        ),
        (
            client(r#""current": { "id": "a", "auth": "basic" }"#),
            "client a of provider p must have a secret",
        ),
        (
            client(r#""current": { "id": "a", "secret": "", "auth": "post" }"#),
            "client a of provider p must have a secret",
        ),
        (
            client(r#""current": { "id": "a", "secret": "s1-value", "auth": "none" }"#),
            "client a of provider p must have a secret",
        ),
        (
            client(r#""current": { "id": "a", "secret": "s1-value", "auth": "bearer" }"#),
            "is not the documented JSON",
        ),
        (
            client(r#""current": { "id": "a", "secret": "s1-value", "auth": "post", "scret": 1 }"#),
            "is not the documented JSON",
        ),
        (
            // A secret where an object belongs: serde would quote it.
            r#"{ "providers": { "p": { "keys": { "private_key": { "s1-value": 1 } } } } }"#
                .to_owned(),
            "is not the documented JSON",
        ),
        (
            r#"{ "service": { "sealer": { "current": 2, "keys": { "1": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=" } },
                 "webhook_signing_key": "a-key-written-before" } }"#
                .to_owned(),
            "sealer key 2 is current but missing",
        ),
    ];

    for (json, expected) in cases {
        let error = SecretsDocument::parse("secret-name", &json).unwrap_err();
        let message = error.to_string();
        assert!(message.contains(expected), "{message:?} for {json}");
        assert!(!message.contains("-value"), "{message:?} quotes a secret");
    }
}

#[test]
fn merges_documents_with_disjoint_providers_and_one_service_section() {
    let service = SecretsDocument::parse("service", DOCUMENT).unwrap();
    let more = SecretsDocument::parse(
        "more",
        r#"{ "providers": { "linear": { "keys": { "k": "v" } } } }"#,
    )
    .unwrap();

    let merged = SecretsDocument::merge([service.clone(), more.clone()]).unwrap();
    assert!(merged.provider(&ProviderId("linear".into())).is_ok());
    assert!(merged.provider(&notion()).is_ok());
    assert!(merged.service().is_ok());

    assert!(matches!(
        SecretsDocument::merge([more.clone(), more]),
        Err(DocumentError::DuplicateProvider(p)) if p == "linear"
    ));
    let bare_service = SecretsDocument::parse(
        "bare",
        &format!(
            r#"{{ "service": {{ "sealer": {{ "current": 1, "keys": {{ "1": "{KEY_1}" }} }} }} }}"#
        ),
    )
    .unwrap();
    // A document from before the signing key moved to the environment
    // still parses; the key in it is ignored.
    assert!(
        SecretsDocument::parse(
            "legacy",
            &format!(
                r#"{{ "service": {{ "sealer": {{ "current": 1, "keys": {{ "1": "{KEY_1}" }} }}, "webhook_signing_key": "w" }} }}"#
            ),
        )
        .is_ok()
    );
    assert!(matches!(
        SecretsDocument::merge([service, bare_service]),
        Err(DocumentError::DuplicateService)
    ));
}

#[tokio::test]
async fn local_secrets_pass_the_contract_from_a_file() {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), DOCUMENT).unwrap();

    let secrets = LocalSecrets::from_file(file.path()).unwrap();
    connector_testkit::contracts::secrets(&secrets, &notion(), &nobody()).await;
    assert!(secrets.service().is_ok());

    let missing = file.path().with_extension("missing");
    assert!(matches!(
        LocalSecrets::from_file(&missing),
        Err(DocumentError::Read(path)) if path == missing
    ));
}

#[tokio::test]
async fn aws_secrets_pass_the_contract_through_the_real_sdk() {
    let stub = StubSecretsManager::start().await;
    stub.put("connector/main", DOCUMENT);
    stub.put(
        "connector/more",
        r#"{ "providers": { "linear": { "keys": { "k": "v" } } } }"#,
    );
    let secrets = AwsSecrets::new(
        &stub.config().await,
        vec!["connector/main".into(), "connector/more".into()],
        DEFAULT_TTL,
    );

    connector_testkit::contracts::secrets(&secrets, &notion(), &nobody()).await;
    assert!(secrets.provider(&ProviderId("linear".into())).await.is_ok());
    assert_eq!(secrets.service().await.unwrap().sealer.current, 1);
    // Both secrets were fetched once, and every later read hit the cache.
    assert_eq!(stub.requests(), 2);
}

#[tokio::test]
async fn aws_secrets_refetch_after_the_ttl_and_keep_the_last_good_document() {
    let stub = StubSecretsManager::start().await;
    stub.put("connector/main", DOCUMENT);
    let secrets = AwsSecrets::new(
        &stub.config().await,
        vec!["connector/main".into()],
        Duration::ZERO,
    );

    secrets.provider(&notion()).await.unwrap();
    secrets.provider(&notion()).await.unwrap();
    assert_eq!(stub.requests(), 2, "an expired cache refetches");

    // A rotated secret shows up on the next fetch.
    stub.put(
        "connector/main",
        r#"{ "providers": { "notion": { "clients": { "current": { "id": "client-3", "secret": "s3", "auth": "basic" } } } } }"#,
    );
    let rotated = secrets.provider(&notion()).await.unwrap();
    assert_eq!(
        rotated.clients.unwrap().current.id,
        ClientId("client-3".into())
    );

    // Secrets Manager refuses: the last good document is still served.
    stub.refuse();
    let stale = secrets.provider(&notion()).await.unwrap();
    assert_eq!(
        stale.clients.unwrap().current.id,
        ClientId("client-3".into())
    );
    assert_eq!(stub.requests(), 4);
}

/// A refetch in flight holds up nobody else: callers meanwhile get the cached
/// copy, and only one of them fetches.
#[tokio::test]
async fn aws_secrets_serve_the_cached_copy_while_one_caller_refetches() {
    let stub = StubSecretsManager::start().await;
    stub.put("connector/main", DOCUMENT);
    let secrets = std::sync::Arc::new(AwsSecrets::new(
        &stub.config().await,
        vec!["connector/main".into()],
        Duration::ZERO,
    ));
    secrets.load().await.unwrap();

    stub.stall(Duration::from_secs(2));
    let refresher = tokio::spawn({
        let secrets = secrets.clone();
        async move { secrets.provider(&notion()).await.map(drop) }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;

    for _ in 0..3 {
        let cached = tokio::time::timeout(Duration::from_millis(500), secrets.provider(&notion()))
            .await
            .expect("served without waiting for the refetch")
            .expect("the cached copy");
        assert_eq!(
            cached.clients.unwrap().current.id,
            ClientId("client-2".into())
        );
    }
    assert_eq!(refresher.await.unwrap(), Ok(()));
    assert_eq!(stub.requests(), 2, "one load, one refetch");
}

#[tokio::test]
async fn aws_secrets_without_a_good_document_are_unavailable() {
    let stub = StubSecretsManager::start().await;
    stub.put("connector/broken", r#"{ "providers": "not an object" }"#);
    let config = stub.config().await;

    let missing = AwsSecrets::new(&config, vec!["connector/missing".into()], DEFAULT_TTL);
    let error = missing.load().await.unwrap_err().to_string();
    assert!(
        error.contains("connector/missing") && error.contains("ResourceNotFoundException"),
        "{error}"
    );
    assert_eq!(
        missing.provider(&notion()).await.err(),
        Some(Error::Unavailable)
    );

    let broken = AwsSecrets::new(&config, vec!["connector/broken".into()], DEFAULT_TTL);
    assert!(matches!(
        broken.load().await,
        Err(DocumentError::Json { .. })
    ));
    assert_eq!(
        broken.provider(&notion()).await.err(),
        Some(Error::Unavailable)
    );
}

/// The production adapters against LocalStack's KMS and Secrets Manager.
/// Needs Docker and `localstack/localstack:4`; run as the outbound AGENTS.md
/// says. The stub above covers the Secrets Manager client by default, and
/// `FakeKms` the vault.
#[tokio::test]
#[ignore = "needs Docker and localstack/localstack:4: cargo test -p connector_outbound -- --ignored"]
async fn adapters_pass_their_contracts_on_localstack() {
    let stack = LocalStack::start().await;
    let config = stack.config().await;

    let secrets_manager = aws_sdk_secretsmanager::Client::new(&config);
    secrets_manager
        .create_secret()
        .name("connector/main")
        .secret_string(DOCUMENT)
        .send()
        .await
        .unwrap();
    let secrets = AwsSecrets::new(&config, vec!["connector/main".into()], DEFAULT_TTL);
    connector_testkit::contracts::secrets(&secrets, &notion(), &nobody()).await;

    let kms = aws_sdk_kms::Client::new(&config);
    let key = kms.create_key().send().await.unwrap();
    let arn = key.key_metadata().unwrap().arn().unwrap().to_owned();
    let vault = KmsVault::new(AwsKms::new(&config), KmsKeyId::new(arn).unwrap());
    connector_testkit::contracts::vault(&vault).await;

    // A value sealed under the real KMS context opens only for its binding.
    let user = macro_user_id::user_id::MacroUserIdStr::try_from_email("ls@example.com").unwrap();
    let id = ConnectionId("conn_ls".into());
    let sealed = vault
        .seal(
            &user,
            &id,
            &connector_core::model::Credential::Key(Secret("k".into())),
        )
        .await
        .unwrap();
    let other = ConnectionId("conn_other".into());
    assert_eq!(
        vault.open(&user, &other, &sealed).await.err(),
        Some(Error::NeedsReauth(other))
    );
}
