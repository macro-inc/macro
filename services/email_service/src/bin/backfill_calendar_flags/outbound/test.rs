use std::io;
use std::sync::{Arc, Mutex};

use macro_env::Environment;
use tracing_subscriber::EnvFilter;

use crate::core::{BackfillMode, parse_postgres_url};

use super::*;

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

struct BufferWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufferWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("lock buffer").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuffer {
    type Writer = BufferWriter;

    fn make_writer(&'a self) -> Self::Writer {
        BufferWriter(Arc::clone(&self.0))
    }
}

#[test]
fn build_postgres_options_uses_validated_fields_and_read_only_for_dry_run() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let dry_run_opts = build_postgres_options(&target, BackfillMode::DryRun);
    assert_eq!(dry_run_opts.get_host(), "127.0.0.1");
    assert_eq!(dry_run_opts.get_port(), 5439);
    assert_eq!(dry_run_opts.get_database(), Some("macrodb"));
    assert_eq!(dry_run_opts.get_username(), "localuser");
    let dry_run_debug = format!("{dry_run_opts:?}");
    assert!(
        dry_run_debug.contains("default_transaction_read_only"),
        "{dry_run_debug}"
    );

    let execute_opts = build_postgres_options(&target, BackfillMode::Execute);
    let execute_debug = format!("{execute_opts:?}");
    assert!(
        !execute_debug.contains("default_transaction_read_only"),
        "{execute_debug}"
    );
}

#[test]
fn raw_env_config_debug_redacts_database_url_and_macro_ids() {
    let config = RawEnvConfig {
        environment: Some("local".to_owned()),
        database_url: Some("postgres://u:secret-pass@127.0.0.1:5432/macrodb".to_owned()),
        macro_ids: Some("macro|alice@example.com".to_owned()),
        concurrency: Some("10".to_owned()),
    };

    let debug = format!("{config:?}");
    assert!(debug.contains("has_database_url: true"), "{debug}");
    assert!(debug.contains("has_macro_ids: true"), "{debug}");
    assert!(!debug.contains("secret-pass"), "{debug}");
    assert!(!debug.contains("alice@example.com"), "{debug}");
}

#[test]
fn sanitize_sqlx_error_never_echoes_raw_detail() {
    let secret = "confidential-email-and-pg-password";
    let err = sanitize_sqlx_error(
        "flagging calendar attachment threads",
        &sqlx::Error::Protocol(secret.to_owned()),
    );
    let rendered = err.format_current_context().to_string();
    assert!(
        rendered.contains("flagging calendar attachment threads"),
        "{rendered}"
    );
    assert!(!rendered.contains(secret), "{rendered}");
}

#[test]
fn subscriber_filters_targets_strictly_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(
            target: "backfill_calendar_flags::core",
            "calendar flag backfill starting"
        );
        tracing::trace!(
            target: "sqlx::query",
            "postgres://user:secret@db.example.com/macrodb"
        );
        tracing::trace!(
            target: "email_links_outbound::reads",
            "macro|alice@example.com"
        );
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(
        output.contains("calendar flag backfill starting"),
        "{output}"
    );
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
    assert!(!output.contains("alice@example.com"), "{output}");
}
