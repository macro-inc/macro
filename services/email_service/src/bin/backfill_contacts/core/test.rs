use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::Mutex;

use contacts_core::models::list::{InboxProvider, InboxSource};
use contacts_core::models::messages::ContactConnection;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid test macro id")
}

#[derive(Default)]
struct FakeStore {
    links: HashMap<String, Result<Option<BackfillLink>, &'static str>>,
    emails: HashMap<Uuid, Result<Vec<String>, &'static str>>,
}

impl ContactsBackfillStore for FakeStore {
    async fn fetch_link(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<BackfillLink>, Report> {
        match self.links.get(macro_id.as_ref()) {
            Some(Ok(link)) => Ok(link.clone()),
            Some(Err(msg)) => Err(report!("{msg}")),
            None => Ok(None),
        }
    }

    async fn fetch_contact_emails(&self, link_id: Uuid) -> Result<Vec<String>, Report> {
        match self.emails.get(&link_id) {
            Some(Ok(list)) => Ok(list.clone()),
            Some(Err(msg)) => Err(report!("{msg}")),
            None => Ok(Vec::new()),
        }
    }
}

#[derive(Default)]
struct FakePublisher {
    fail_connections_for: HashSet<String>,
    fail_inbox_for: HashSet<Uuid>,
    connections_published: Mutex<Vec<Vec<ContactConnection>>>,
    inbox_published: Mutex<Vec<(InboxSource, Vec<MacroUserIdStr<'static>>)>>,
}

impl ContactsBackfillPublisher for FakePublisher {
    async fn enqueue_contact_connections(
        &self,
        connections: Vec<ContactConnection>,
    ) -> Result<(), Report> {
        if let Some(first) = connections.first()
            && self.fail_connections_for.contains(first.first.as_ref())
        {
            return Err(report!("connection queue publish failed"));
        }
        self.connections_published
            .lock()
            .expect("lock connections")
            .push(connections);
        Ok(())
    }

    async fn record_inbox_contacts(
        &self,
        inbox: InboxSource,
        contacts: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), Report> {
        if self.fail_inbox_for.contains(&inbox.link_id) {
            return Err(report!("inbox contacts publish failed"));
        }
        self.inbox_published
            .lock()
            .expect("lock inbox")
            .push((inbox, contacts));
        Ok(())
    }
}

#[test]
fn ambient_environment_validation_enforces_exact_agreement() {
    assert!(validate_ambient_environment(Environment::Local, None).is_ok());
    assert!(validate_ambient_environment(Environment::Local, Some("local")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Production, Some("prod")).is_ok());

    assert!(matches!(
        validate_ambient_environment(Environment::Develop, Some("prod")),
        Err(TargetRefusal::EnvironmentDisagrees { .. })
    ));
    assert!(matches!(
        validate_ambient_environment(Environment::Local, Some("dev")),
        Err(TargetRefusal::EnvironmentDisagrees { .. })
    ));
    assert!(matches!(
        validate_ambient_environment(Environment::Production, Some("staging")),
        Err(TargetRefusal::InvalidAmbientEnvironment { .. })
    ));
}

#[test]
fn process_override_guard_refuses_pg_sensitive_and_remote_aws_overrides() {
    assert!(
        validate_process_overrides(
            Environment::Local,
            [OsString::from("LOCAL_AWS_URL"), OsString::from("RUST_LOG")]
        )
        .is_ok()
    );

    for pg_key in [
        "PGHOST",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGOPTIONS",
        "PGSSLMODE",
    ] {
        assert!(matches!(
            validate_process_overrides(Environment::Local, [OsString::from(pg_key)]),
            Err(TargetRefusal::AmbientOverride { ref name }) if name == pg_key
        ));
    }

    assert!(matches!(
        validate_process_overrides(
            Environment::Develop,
            [OsString::from("LOG_SENSITIVE_BODIES")]
        ),
        Err(TargetRefusal::AmbientOverride { ref name }) if name == "LOG_SENSITIVE_BODIES"
    ));

    for aws_key in ["LOCAL_AWS_URL", "AWS_ENDPOINT_URL", "AWS_ENDPOINT_URL_SQS"] {
        assert!(matches!(
            validate_process_overrides(Environment::Production, [OsString::from(aws_key)]),
            Err(TargetRefusal::AmbientOverride { ref name }) if name == aws_key
        ));
    }
}

#[test]
fn parse_postgres_url_validates_local_loopback_and_redacts_secrets() {
    let secret = "super-secret-pg-password";
    let target = parse_postgres_url(
        Environment::Local,
        &format!("postgres://localuser:{secret}@127.0.0.1:5433/macrodb?sslmode=disable"),
    )
    .expect("valid local postgres url");

    assert_eq!(target.host(), "127.0.0.1");
    assert_eq!(target.port(), 5433);
    assert_eq!(target.database(), "macrodb");
    assert_eq!(target.username(), Some("localuser"));
    assert_eq!(target.password(), Some(secret));
    assert_eq!(target.ssl_mode(), SslMode::Disable);
    assert_eq!(target.sanitized_display(), "127.0.0.1:5433/macrodb");

    let debug = format!("{target:?}");
    assert!(!debug.contains(secret));
    assert!(!debug.contains("localuser"));

    let ipv6 = parse_postgres_url(Environment::Local, "postgresql://[::1]/macrodb")
        .expect("ipv6 loopback");
    assert_eq!(ipv6.sanitized_display(), "[::1]:5432/macrodb");
    assert_eq!(ipv6.ssl_mode(), SslMode::Prefer);

    for bad in [
        "postgres://user:pw@db.dev.example.com:5432/macrodb",
        "postgres://user:pw@127.0.0.1:5432/macrodb?host=evil.example.com",
        "postgres://user:pw@127.0.0.1:5432/macrodb?sslmode=disable&sslmode=require",
        "postgres://user:pw@127.0.0.1:5432/macrodb?",
        "postgres://user:pw@127.0.0.1:5432/macrodb#frag",
        "postgres://user:pw@127.0.0.1:0/macrodb",
        "postgres://user:pw@127.0.0.1:5432/",
        "postgres://user:pw@127.0.0.1:5432/macrodb\n",
        "http://127.0.0.1:5432/macrodb",
    ] {
        let err = parse_postgres_url(Environment::Local, bad).expect_err(bad);
        let msg = err.to_string();
        assert!(!msg.contains("pw"), "leaked password for {bad}: {msg}");
    }
}

#[test]
fn parse_postgres_url_validates_remote_env_and_forbids_loopback_or_cross_env() {
    let dev = parse_postgres_url(
        Environment::Develop,
        "postgres://admin:secret@macro-db-dev.abc123.example.com:5432/macrodb",
    )
    .expect("valid dev rds url");
    assert_eq!(dev.ssl_mode(), SslMode::Require);
    assert_eq!(
        dev.sanitized_display(),
        "macro-db-dev.abc123.example.com:5432/macrodb"
    );

    let prod = parse_postgres_url(
        Environment::Production,
        "postgresql://admin:secret@macro-db-prod.xyz789.example.com:5432/macrodb?sslmode=verify-full",
    )
    .expect("valid prod rds url");
    assert_eq!(prod.ssl_mode(), SslMode::VerifyFull);

    for (env, bad) in [
        (
            Environment::Develop,
            "postgres://u:s@127.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@localhost.:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@[::1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@[::ffff:127.0.0.1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@macro-db-prod.abc.example.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://u:s@macro-db-dev.abc.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://u:s@db.dev.example.com:5432/macrodb?sslmode=disable",
        ),
        (
            Environment::Production,
            "postgres://u:s@db.prod.example.com:5432/macrodb?options=-c%20foo=bar",
        ),
    ] {
        assert!(
            parse_postgres_url(env, bad).is_err(),
            "expected refusal for {env}: {bad}"
        );
    }
}

#[test]
fn resolve_contacts_queue_enforces_environment_binding() {
    assert_eq!(
        resolve_contacts_queue(Environment::Local, None, None, None)
            .expect("local default")
            .as_str(),
        "contacts-queue"
    );
    assert_eq!(
        resolve_contacts_queue(Environment::Develop, None, None, None)
            .expect("dev default")
            .as_str(),
        "contacts-queue-dev"
    );
    assert_eq!(
        resolve_contacts_queue(Environment::Production, None, None, None)
            .expect("prod default")
            .as_str(),
        "contacts-queue-prod"
    );

    let local_url = resolve_contacts_queue(
        Environment::Local,
        None,
        Some("http://127.0.0.1:4566/000000000000/contacts-queue"),
        None,
    )
    .expect("local loopback url");
    assert_eq!(local_url.local_origin(), Some("http://127.0.0.1:4566"));

    assert!(
        resolve_contacts_queue(
            Environment::Develop,
            None,
            Some("https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue-dev"),
            None,
        )
        .is_ok()
    );
    assert!(
        resolve_contacts_queue(
            Environment::Production,
            Some("https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue-prod"),
            None,
            None,
        )
        .is_ok()
    );

    // Cross-env mismatches must be refused.
    for (env, bad) in [
        (Environment::Local, "contacts-queue-dev"),
        (Environment::Local, "contacts-queue-prod"),
        (
            Environment::Local,
            "https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue",
        ),
        (
            Environment::Local,
            "http://127.0.0.1:4566/000000000000/contacts-queue-prod",
        ),
        (Environment::Develop, "contacts-queue"),
        (Environment::Develop, "contacts-queue-prod"),
        (
            Environment::Develop,
            "http://127.0.0.1:4566/000000000000/contacts-queue-dev",
        ),
        (
            Environment::Develop,
            "https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue-prod",
        ),
        (Environment::Production, "contacts-queue"),
        (Environment::Production, "contacts-queue-dev"),
        (
            Environment::Production,
            "https://localhost:4566/000000000000/contacts-queue-prod",
        ),
        (
            Environment::Production,
            "https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue-dev",
        ),
    ] {
        assert!(
            validate_contacts_queue(env, bad).is_err(),
            "expected refusal for {env}: {bad}"
        );
    }

    // Conflicting env vars refused.
    assert!(
        resolve_contacts_queue(
            Environment::Develop,
            None,
            Some("contacts-queue-dev"),
            Some("https://sqs.us-east-1.amazonaws.com/123456789012/contacts-queue-dev"),
        )
        .is_err()
    );
}

#[test]
fn resolve_local_aws_endpoint_requires_local_target_for_execute() {
    let bare_queue =
        validate_contacts_queue(Environment::Local, "contacts-queue").expect("bare local queue");
    assert!(
        resolve_local_aws_endpoint(
            Environment::Local,
            Mode::DryRun,
            &bare_queue,
            None,
            None,
            None
        )
        .expect("dry-run without endpoint allowed")
        .is_none()
    );
    assert!(
        resolve_local_aws_endpoint(
            Environment::Local,
            Mode::Execute,
            &bare_queue,
            None,
            None,
            None
        )
        .is_err()
    );

    let url_queue = validate_contacts_queue(
        Environment::Local,
        "http://127.0.0.1:4566/000000000000/contacts-queue",
    )
    .expect("loopback url queue");
    let derived = resolve_local_aws_endpoint(
        Environment::Local,
        Mode::Execute,
        &url_queue,
        None,
        None,
        None,
    )
    .expect("derived local endpoint")
    .expect("some endpoint");
    assert_eq!(derived.as_str(), "http://127.0.0.1:4566");

    assert!(
        resolve_local_aws_endpoint(
            Environment::Local,
            Mode::DryRun,
            &bare_queue,
            Some("https://sqs.us-east-1.amazonaws.com"),
            None,
            None,
        )
        .is_err()
    );
}

#[test]
fn posthog_config_redacts_api_key_and_validates_host() {
    let key = "phc_secret_project_key_12345";
    let cfg = validate_posthog_config(
        Environment::Production,
        Some(key),
        Some("https://us.i.posthog.com"),
    )
    .expect("valid posthog config");
    assert_eq!(cfg.api_key(), Some(key));
    assert!(!format!("{cfg:?}").contains(key));

    let blank = validate_posthog_config(Environment::Develop, Some("   "), None)
        .expect("blank key treated as none");
    assert_eq!(blank.api_key(), None);

    let bad_key = validate_posthog_config(Environment::Develop, Some("phc_bad\nkey"), None)
        .expect_err("control char in key rejected");
    assert!(!bad_key.to_string().contains("phc_bad"));

    assert!(
        validate_posthog_config(Environment::Production, None, Some("http://localhost:8000"))
            .is_err()
    );
}

#[test]
fn resolve_macro_ids_prefers_cli_deduplicates_and_redacts_bad_env_entries() {
    let alice = macro_id("macro|alice@example.com");
    let bob = macro_id("macro|bob@example.com");

    let resolved = resolve_macro_ids(&[alice.clone(), bob.clone(), alice.clone()], Some("bad"))
        .expect("cli overrides env");
    assert_eq!(resolved, vec![alice.clone(), bob.clone()]);

    let from_env = resolve_macro_ids(
        &[],
        Some(" macro|Alice@Example.com , macro|bob@example.com, macro|alice@example.com "),
    )
    .expect("parsed from env");
    assert_eq!(from_env, vec![alice, bob]);

    assert_eq!(
        resolve_macro_ids(&[], None),
        Err(ConfigError::EmptyMacroIds)
    );
    assert_eq!(
        resolve_macro_ids(&[], Some("   ")),
        Err(ConfigError::EmptyMacroIds)
    );

    let err = resolve_macro_ids(&[], Some("macro|alice@example.com,not-an-id@example.com"))
        .expect_err("invalid second entry");
    assert_eq!(err, ConfigError::InvalidMacroIdInEnv { position: 2 });
    assert!(!err.to_string().contains("not-an-id@example.com"));
}

#[tokio::test]
async fn run_backfill_dry_run_discovers_without_publishing() {
    let alice = macro_id("macro|alice@example.com");
    let bob = macro_id("macro|bob@example.com");
    let alice_link_id = Uuid::now_v7();
    let bob_link_id = Uuid::now_v7();

    let mut store = FakeStore::default();
    store.links.insert(
        alice.as_ref().to_owned(),
        Ok(Some(BackfillLink {
            id: alice_link_id,
            owner: alice.clone(),
            inbox_source: InboxSource {
                owner: alice.clone(),
                link_id: alice_link_id,
                provider: InboxProvider::Gmail,
            },
        })),
    );
    store.links.insert(
        bob.as_ref().to_owned(),
        Ok(Some(BackfillLink {
            id: bob_link_id,
            owner: bob.clone(),
            inbox_source: InboxSource {
                owner: bob.clone(),
                link_id: bob_link_id,
                provider: InboxProvider::Outlook,
            },
        })),
    );
    store.emails.insert(
        alice_link_id,
        Ok(vec![
            "friend1@example.com".to_owned(),
            "friend2@example.com".to_owned(),
        ]),
    );
    store.emails.insert(bob_link_id, Ok(Vec::new()));

    let mut progress_events = Vec::new();
    let report = run_backfill(
        &store,
        BackfillExecution::<NoPublisher>::DryRun,
        BackfillRequest {
            environment: Environment::Local,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            contacts_queue: "contacts-queue".to_owned(),
        },
        &[alice, bob],
        |event| progress_events.push(event),
    )
    .await;

    assert_eq!(report.outcome(), Outcome::Success);
    assert_eq!(report.total_requested, 2);
    assert_eq!(report.succeeded, 2);
    assert_eq!(report.missing_links, 0);
    assert_eq!(report.failed, 0);
    assert_eq!(report.contacts_discovered, 2);
    assert_eq!(report.contacts_published, 0);
    assert_eq!(report.results[0].status, BackfillItemStatus::DryRunReady);
    assert_eq!(report.results[1].status, BackfillItemStatus::NoContacts);
    assert_eq!(progress_events.len(), 2);
}

#[tokio::test]
async fn run_backfill_execute_publishes_and_records_partial_failures_without_panicking() {
    let ok_user = macro_id("macro|ok@example.com");
    let missing_user = macro_id("macro|missing@example.com");
    let bad_email_user = macro_id("macro|bademail@example.com");
    let conn_fail_user = macro_id("macro|connfail@example.com");
    let inbox_fail_user = macro_id("macro|inboxfail@example.com");

    let ok_link_id = Uuid::now_v7();
    let bad_email_link_id = Uuid::now_v7();
    let conn_fail_link_id = Uuid::now_v7();
    let inbox_fail_link_id = Uuid::now_v7();

    let mut store = FakeStore::default();
    for (user, link_id, provider) in [
        (&ok_user, ok_link_id, InboxProvider::Gmail),
        (&bad_email_user, bad_email_link_id, InboxProvider::Gmail),
        (&conn_fail_user, conn_fail_link_id, InboxProvider::Outlook),
        (&inbox_fail_user, inbox_fail_link_id, InboxProvider::Imap),
    ] {
        store.links.insert(
            user.as_ref().to_owned(),
            Ok(Some(BackfillLink {
                id: link_id,
                owner: user.clone(),
                inbox_source: InboxSource {
                    owner: user.clone(),
                    link_id,
                    provider,
                },
            })),
        );
    }

    store
        .emails
        .insert(ok_link_id, Ok(vec!["peer@example.com".to_owned()]));
    store
        .emails
        .insert(bad_email_link_id, Ok(vec!["not-a-valid-email".to_owned()]));
    store
        .emails
        .insert(conn_fail_link_id, Ok(vec!["peer2@example.com".to_owned()]));
    store
        .emails
        .insert(inbox_fail_link_id, Ok(vec!["peer3@example.com".to_owned()]));

    let mut publisher = FakePublisher::default();
    publisher
        .fail_connections_for
        .insert(conn_fail_user.as_ref().to_owned());
    publisher.fail_inbox_for.insert(inbox_fail_link_id);

    let report = run_backfill(
        &store,
        BackfillExecution::Execute(&publisher),
        BackfillRequest {
            environment: Environment::Develop,
            database: "macro-db-dev.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
            contacts_queue: "contacts-queue-dev".to_owned(),
        },
        &[
            ok_user.clone(),
            missing_user,
            bad_email_user,
            conn_fail_user,
            inbox_fail_user,
        ],
        |_| {},
    )
    .await;

    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.total_requested, 5);
    assert_eq!(report.succeeded, 1);
    assert_eq!(report.missing_links, 1);
    assert_eq!(report.failed, 3);
    assert_eq!(report.contacts_discovered, 3);
    assert_eq!(report.contacts_published, 1);

    assert_eq!(report.results[0].status, BackfillItemStatus::Published);
    assert_eq!(report.results[1].status, BackfillItemStatus::MissingLink);
    assert_eq!(report.results[2].status, BackfillItemStatus::Failed);
    assert!(
        !report.results[2]
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("not-a-valid-email")
    );
    assert_eq!(report.results[3].status, BackfillItemStatus::Failed);
    assert_eq!(report.results[4].status, BackfillItemStatus::Failed);

    // Confirm connections were published for ok_user and inbox_fail_user (not conn_fail_user).
    let published_connections = publisher
        .connections_published
        .lock()
        .expect("lock connections");
    assert_eq!(published_connections.len(), 2);
    assert_eq!(
        published_connections[0],
        vec![ContactConnection::new(
            ok_user,
            macro_id("macro|peer@example.com")
        )]
    );

    // Confirm record_inbox_contacts was only succeeded for ok_user (and never called for conn_fail_user).
    let published_inbox = publisher.inbox_published.lock().expect("lock inbox");
    assert_eq!(published_inbox.len(), 1);
    assert_eq!(published_inbox[0].0.link_id, ok_link_id);
}
