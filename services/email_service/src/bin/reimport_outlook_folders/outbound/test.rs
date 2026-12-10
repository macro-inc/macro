use std::io;
use std::sync::{Arc, Mutex};

use email_core::mailbox::reimport::ReimportMode;
use macro_env::Environment;
use tracing_subscriber::EnvFilter;

use crate::core::parse_postgres_url;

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
fn build_postgres_options_uses_validated_fields_and_mode_options() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let verify_opts = build_postgres_options(&target, ReimportMode::Verify);
    assert_eq!(verify_opts.get_host(), "127.0.0.1");
    assert_eq!(verify_opts.get_port(), 5439);
    assert_eq!(verify_opts.get_database(), Some("macrodb"));
    assert_eq!(verify_opts.get_username(), "localuser");
    let verify_debug = format!("{verify_opts:?}");
    assert!(verify_debug.contains("lock_timeout"), "{verify_debug}");
    assert!(verify_debug.contains("statement_timeout"), "{verify_debug}");
    assert!(
        verify_debug.contains("default_transaction_read_only"),
        "{verify_debug}"
    );

    let apply_opts = build_postgres_options(&target, ReimportMode::Apply);
    let apply_debug = format!("{apply_opts:?}");
    assert!(apply_debug.contains("lock_timeout"), "{apply_debug}");
    assert!(apply_debug.contains("statement_timeout"), "{apply_debug}");
    assert!(
        !apply_debug.contains("default_transaction_read_only"),
        "{apply_debug}"
    );
}

#[test]
fn subscriber_filters_targets_strictly_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(
            target: "reimport_outlook_folders::test",
            "outlook folder reimport starting"
        );
        tracing::info!(
            target: "email_core::mailbox::reimport",
            "outlook folder reimport link done"
        );
        tracing::info!(
            target: "email_core::mailbox::progress",
            "outlook import started"
        );
        tracing::trace!(
            target: "sqlx::query",
            "postgres://user:secret@db.example.com/macrodb"
        );
        tracing::trace!(
            target: "email_outbound::mailbox_pg",
            "secret-db-query-detail"
        );
        tracing::trace!(target: "email_core::mailbox::sync", "unrelated-sync-log");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(
        output.contains("outlook folder reimport starting"),
        "{output}"
    );
    assert!(
        output.contains("outlook folder reimport link done"),
        "{output}"
    );
    assert!(output.contains("outlook import started"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
    assert!(!output.contains("email_outbound"), "{output}");
    assert!(!output.contains("unrelated-sync-log"), "{output}");
}
