//! The gateway over a real engine, in one process: the email domain's draft
//! port reaches the engine's typed inbound ports and its PostgreSQL state.
use super::*;
use email_api_client_core::models::{DraftRequest, SendRequest};
use email_core::mailbox::drafts::ports::DraftGateway;
use imap_engine_core::service::Engine;
use imap_engine_core::service::RuntimePorts;
use imap_engine_core::service::VerificationScopeKey;
use imap_engine_outbound::crypto::KmsCipher;
use imap_engine_outbound::discovery::MailDiscovery;
use imap_engine_outbound::network::Connector;
use imap_engine_outbound::postgres::PgConfigurationFeed;
use imap_engine_outbound::postgres::PgRepository;
use imap_engine_outbound::protocol::ProtocolTransport;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use uuid::Uuid;

/// An engine over the scenario database. Drafts never decrypt credentials
/// or open a provider connection, so KMS and the network stay unused.
fn engine(db: &PgPool) -> Arc<Engine> {
    let repository = Arc::new(PgRepository::new(db.clone()));
    let kms = aws_sdk_kms::Config::builder()
        .behavior_version(aws_sdk_kms::config::BehaviorVersion::latest())
        .region(aws_sdk_kms::config::Region::new("us-east-1"))
        .build();
    Arc::new(Engine::new(
        VerificationScopeKey::derive("synthetic-internal-key").unwrap(),
        repository.clone(),
        Arc::new(KmsCipher::new(
            aws_sdk_kms::Client::from_conf(kms),
            "alias/unused".into(),
        )),
        Arc::new(ProtocolTransport::new(
            Connector::new(Default::default()).unwrap(),
        )),
        TaskTracker::new(),
        CancellationToken::new(),
        RuntimePorts {
            settings: repository,
            notifier: Arc::new(crate::outbound::imap_notifier::InProcessImapNotifier::new(
                db.clone(),
            )),
            discovery: Arc::new(MailDiscovery::new(
                service_urls::ThunderbirdAutoconfigUrl::new_for_environment(
                    macro_env::Environment::Local,
                )
                .unwrap(),
            )),
            configuration: Arc::new(PgConfigurationFeed::new(db.clone())),
        },
    ))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_draft_port_creates_and_finds_drafts_through_the_in_process_engine(db: PgPool) {
    let link = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, grant_generation)
            VALUES ($1, 'macro|imap@example.com', 'imap-owner', 'imap@example.com', 'IMAP', 1)
        "#,
        link,
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO imap_accounts (link_id, user_id, sync_generation, grant_generation, credential_ciphertext, state)
            VALUES ($1, 'macro|imap@example.com', 1, 1, decode('01', 'hex'), $2)
        "#,
        link,
        serde_json::to_value(imap_engine_core::models::AccountState::default()).unwrap(),
    )
    .execute(&db)
    .await
    .unwrap();
    let gateway = ImapMailboxGateway {
        engine: engine(&db),
        class: models::OperationClass::Interactive,
        health: email_outbound::mailbox_pg::PgMailboxSync::new(
            db.clone(),
            email_core::models::UserProvider::Imap,
        ),
    };
    let mailbox = MailboxKey {
        link_id: link,
        sync_generation: 1,
        grant_generation: 1,
    };
    let correlation = Uuid::now_v7();
    let content: SendRequest = serde_json::from_value(serde_json::json!({
        "message_id": "in-process@example.net",
        "message": {
            "link_id": link,
            "subject": "Synthetic draft",
            "to": [{"email": "recipient@example.net", "name": null, "photo_url": null}],
            "body_text": "Synthetic body"
        },
        "from": {"email": "imap@example.com", "name": null, "photo_url": null},
        "parent_message_id": null,
        "references": null
    }))
    .unwrap();
    let request = DraftRequest {
        correlation,
        revision: 1,
        reply_to: None,
        content,
    };
    let created = gateway.create_draft(mailbox, &request).await.unwrap();
    assert!(created.is_draft);
    // Creation is idempotent per correlation.
    let again = gateway.create_draft(mailbox, &request).await.unwrap();
    assert_eq!(again.id, created.id);
    let found = gateway.find_drafts(mailbox, correlation).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, created.id);
    let read = gateway
        .get_draft(mailbox, &created.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read.version, created.version);

    // Another credential generation is refused, not answered from this one.
    let stale = MailboxKey {
        grant_generation: 2,
        ..mailbox
    };
    assert!(gateway.find_drafts(stale, correlation).await.is_err());
}
