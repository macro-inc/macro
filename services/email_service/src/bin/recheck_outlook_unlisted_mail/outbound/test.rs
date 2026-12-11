use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest as _, Sha256};

const DEV_HOST: &str = "macro-db-dev.example.us-east-1.rds.amazonaws.com";
const DEV_DSN: &str = concat!(
    "postgres://operator:placeholder",
    "@macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"
);

fn target(environment: Environment) -> Target {
    Target::new(environment, None).expect("target without a tunnel")
}

#[test]
fn tunnels_keep_the_rds_hostname_and_full_verification_on_another_port() {
    let port = NonZeroU16::new(18041).expect("non-zero port");
    let dev = Target::new(Environment::Develop, Some(port)).expect("dev tunnel");
    let resolved = dev
        .parse_remote_options("macro-db-dev", DEV_DSN)
        .expect("valid dev DSN");
    assert_eq!(resolved.host, DEV_HOST);
    assert_eq!(resolved.options.get_host(), DEV_HOST);
    assert_eq!(resolved.options.get_port(), 18041);
    assert_eq!(resolved.options.get_database(), Some("macrodb"));
    assert!(matches!(
        resolved.options.get_ssl_mode(),
        PgSslMode::VerifyFull
    ));
    assert_eq!(resolved.tunnel().as_deref(), Some("127.0.0.1:18041"));

    let prod = Target::new(Environment::Production, Some(port)).expect("prod tunnel");
    assert!(
        prod.parse_remote_options("macro-db-prod", DEV_DSN).is_err(),
        "a tunnel still binds the secret to its deployment"
    );

    let Err(error) = Target::new(Environment::Local, Some(port)) else {
        panic!("local run accepted --tunnel-port");
    };
    assert!(format!("{error:?}").contains("--tunnel-port"));
}

#[test]
fn tunnels_dial_only_a_host_mapped_to_loopback() {
    let loopback: [IpAddr; 2] = ["127.0.0.1".parse().expect("ip"), "::1".parse().expect("ip")];
    ensure_tunnel(DEV_HOST, loopback).expect("mapped to loopback");

    for addresses in [
        vec![],
        vec!["10.0.3.7".parse().expect("ip")],
        vec![
            "127.0.0.1".parse().expect("ip"),
            "10.0.3.7".parse().expect("ip"),
        ],
    ] {
        let Err(error) = ensure_tunnel(DEV_HOST, addresses.clone()) else {
            panic!("dialled {addresses:?}");
        };
        assert!(format!("{error:?}").contains("runbook"), "{addresses:?}");
    }
}

#[test]
fn binds_remote_secrets_to_their_deployment_and_account() {
    assert_eq!(target(Environment::Develop).secret(), Some("macro-db-dev"));
    assert_eq!(
        target(Environment::Production).secret(),
        Some("macro-db-prod")
    );
    assert_eq!(target(Environment::Local).secret(), None);

    let dev_arn = format!("{SECRET_ARN_PREFIX}macro-db-dev-Ab12Cd");
    assert!(matches_secret_arn(&dev_arn, "macro-db-dev"));
    assert!(!matches_secret_arn(&dev_arn, "macro-db-prod"));
    assert!(!matches_secret_arn(
        &dev_arn.replace("569036502058", "000000000000"),
        "macro-db-dev"
    ));
    assert!(!matches_secret_arn(
        &dev_arn.replace("dev-", "dev-copy-"),
        "macro-db-dev"
    ));
}

#[test]
fn verifies_the_rds_primary_without_echoing_the_secret() {
    let target = target(Environment::Develop);
    let resolved = target
        .parse_remote_options("macro-db-dev", DEV_DSN)
        .expect("valid dev DSN");
    assert_eq!(resolved.host, DEV_HOST);
    assert_eq!(resolved.options.get_host(), DEV_HOST);
    assert_eq!(resolved.options.get_port(), 5432);
    assert_eq!(resolved.options.get_database(), Some("macrodb"));
    assert!(matches!(
        resolved.options.get_ssl_mode(),
        PgSslMode::VerifyFull
    ));
    assert_eq!(resolved.tunnel(), None);

    for value in [
        DEV_DSN.replace("macro-db-dev", "macro-db-prod"),
        DEV_DSN.replace("macro-db-dev", "macro-db-dev-read-replica"),
        DEV_DSN.replace("amazonaws.com", "amazonaws.com.example.org"),
        DEV_DSN.replace("/macrodb", ":6432/macrodb"),
        DEV_DSN.replace("/macrodb", "/another_db"),
        DEV_DSN.replace(":placeholder", ""),
        "placeholder".to_owned(),
        format!("{DEV_DSN}?sslmode=disable"),
        format!("{DEV_DSN}?options=-c+search_path%3Dother"),
    ] {
        let Err(error) = target.parse_remote_options("macro-db-dev", &value) else {
            panic!("unexpectedly accepted database URL");
        };
        assert!(!format!("{error:?}").contains("placeholder"));
    }
}

#[test]
fn local_runs_only_reach_a_loopback_database() {
    let resolved = Target::parse_local_options("postgres://user:password@127.0.0.1:56474/macrodb")
        .expect("loopback database");
    assert_eq!(resolved.host, "127.0.0.1");
    assert_eq!(resolved.options.get_port(), 56474);
    assert_eq!(resolved.options.get_database(), Some("macrodb"));
    assert_eq!(resolved.tunnel(), None);
    Target::parse_local_options("postgres://user@localhost/macrodb").expect("localhost");

    for value in [
        DEV_DSN,
        "postgres://user:password@10.0.0.5/macrodb",
        "postgres://user:password@127.0.0.1/macrodb?host=elsewhere.example.org",
        "postgres://user:password@127.0.0.1/",
        "https://127.0.0.1/macrodb",
    ] {
        assert!(Target::parse_local_options(value).is_err(), "{value}");
    }
}

#[test]
fn refuses_ambient_overrides_and_allows_database_url_only_locally() {
    let local = target(Environment::Local);
    let dev = target(Environment::Develop);
    assert!(
        local
            .check_process_overrides(["DATABASE_URL".into(), "RUST_LOG".into()])
            .is_ok()
    );
    assert!(
        dev.check_process_overrides(["DATABASE_URL".into()])
            .is_err()
    );
    for key in [
        "PGHOST",
        "PGPASSWORD",
        "PGOPTIONS",
        "AWS_ENDPOINT_URL",
        "AWS_ENDPOINT_URL_SECRETS_MANAGER",
        "LOCAL_AWS_URL",
        "LOG_SENSITIVE_BODIES",
    ] {
        assert!(
            local.check_process_overrides([key.into()]).is_err(),
            "{key}"
        );
        assert!(dev.check_process_overrides([key.into()]).is_err(), "{key}");
    }
}

#[test]
fn embedded_rds_roots_match_the_database_collector_pin() {
    let collector = include_str!(
        "../../../../../../infra/stacks/observability/nixos/database-collector/host.nix"
    );
    let hash = STANDARD.encode(Sha256::digest(RDS_CA));
    assert!(collector.contains(&format!("hash = \"sha256-{hash}\";")));
}

#[test]
fn operator_log_directives_cannot_enable_credential_tracing() {
    let filter = EnvFilter::new(
        "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_secretsmanager=trace,sqlx=trace",
    );
    tracing::subscriber::with_default(subscriber(filter, std::io::sink), || {
        assert!(!tracing::enabled!(
            target: "aws_smithy_runtime::client::orchestrator::http", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "aws_sdk_secretsmanager::operation::get_secret_value", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(target: "sqlx::query", tracing::Level::TRACE));
        assert!(!tracing::enabled!(
            target: "email_core::mailbox::reimport", tracing::Level::INFO
        ));
        assert!(tracing::enabled!(
            target: "email_core::mailbox::unlisted_recheck", tracing::Level::INFO
        ));
        assert!(tracing::enabled!(tracing::Level::INFO));
    });
}

#[derive(Clone, Default)]
struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("captured log lock")
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct LogRecord;

impl tracing::callsite::Callsite for LogRecord {
    fn set_interest(&self, _: tracing::subscriber::Interest) {}

    fn metadata(&self) -> &tracing::Metadata<'_> {
        &SQLX_LOG_RECORD
    }
}

static LOG_RECORD: LogRecord = LogRecord;
static SQLX_LOG_RECORD: tracing::Metadata<'static> = tracing::Metadata::new(
    "log record",
    "sqlx::query",
    tracing::Level::INFO,
    None,
    None,
    None,
    tracing::field::FieldSet::new(&[], tracing::callsite::Identifier(&LOG_RECORD)),
    tracing::metadata::Kind::EVENT,
);

#[test]
fn a_recheck_event_after_a_filtered_out_log_check_is_still_written() {
    let captured = Captured::default();
    let writer = captured.clone();
    let filter = EnvFilter::new("info");
    tracing::subscriber::with_default(subscriber(filter, move || writer.clone()), || {
        // sqlx asks `log` whether its query log is on after every query, and
        // the log bridge `init` installs puts that question to the subscriber.
        let asked =
            || tracing::dispatcher::get_default(|dispatch| dispatch.enabled(&SQLX_LOG_RECORD));
        assert!(!asked());
        tracing::info!(target: "email_core::mailbox::unlisted_recheck", "link done");
        assert!(!asked());
        tracing::info!(target: "recheck_outlook_unlisted_mail", "links selected");
    });
    let written = String::from_utf8(captured.0.lock().expect("captured log lock").clone())
        .expect("utf-8 log");
    assert!(written.contains("link done"), "{written}");
    assert!(written.contains("links selected"), "{written}");
}

#[test]
fn a_dry_run_session_is_read_only_and_both_modes_are_bounded() {
    for (mode, read_only) in [(RecheckMode::Verify, true), (RecheckMode::Apply, false)] {
        let options = Target::parse_local_options("postgres://user@127.0.0.1/macrodb")
            .expect("loopback database")
            .options;
        let options = session(options, mode);
        let startup = options.get_options().unwrap_or_default();
        assert!(startup.contains("lock_timeout=2s"), "{startup}");
        assert!(startup.contains("statement_timeout=60s"), "{startup}");
        assert_eq!(
            startup.contains("default_transaction_read_only=on"),
            read_only,
            "{startup}"
        );
    }
}
