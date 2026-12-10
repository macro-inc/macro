use std::io;
use std::sync::{Arc, Mutex};

use macro_env::Environment;
use tracing_subscriber::EnvFilter;

use crate::core::{Mode, parse_postgres_url};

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
fn build_postgres_options_uses_validated_fields_and_sets_read_only_in_dry_run() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let dry_run_options = build_postgres_options(&target, Mode::DryRun);
    assert_eq!(dry_run_options.get_host(), "127.0.0.1");
    assert_eq!(dry_run_options.get_port(), 5439);
    assert_eq!(dry_run_options.get_database(), Some("macrodb"));
    assert_eq!(dry_run_options.get_username(), "localuser");
    let dry_debug = format!("{dry_run_options:?}");
    assert!(
        dry_debug.contains("default_transaction_read_only=on"),
        "{dry_debug}"
    );

    let execute_options = build_postgres_options(&target, Mode::Execute);
    let exec_debug = format!("{execute_options:?}");
    assert!(
        !exec_debug.contains("default_transaction_read_only"),
        "{exec_debug}"
    );
}

#[test]
fn raw_env_config_debug_redacts_secrets() {
    let raw = RawEnvConfig {
        database_url: Some("postgres://admin:secret-db-pass@127.0.0.1:5432/macrodb".to_owned()),
        link_ids: Some("00000000-0000-0000-0000-000000000001".to_owned()),
        ..Default::default()
    };

    let debug = format!("{raw:?}");
    assert!(!debug.contains("secret-db-pass"), "{debug}");
    assert!(
        !debug.contains("00000000-0000-0000-0000-000000000001"),
        "{debug}"
    );
}

#[test]
fn subscriber_filters_out_non_cli_targets_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(target: "reverse_sfs_mappings::test", "cli diagnostic event");
        tracing::trace!(target: "sqlx::query", "postgres://user:secret@db.example.com/macrodb");
        tracing::trace!(target: "sqlx::postgres", "<html>secret email body</html>");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("cli diagnostic event"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
}
