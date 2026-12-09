use std::io;
use std::sync::{Arc, Mutex};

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
fn build_postgres_options_uses_validated_fields() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let options = build_postgres_options(&target);
    assert_eq!(options.get_host(), "127.0.0.1");
    assert_eq!(options.get_port(), 5439);
    assert_eq!(options.get_database(), Some("macrodb"));
    assert_eq!(options.get_username(), "localuser");
}

#[test]
fn subscriber_filters_out_non_cli_targets_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(target: "backfill_contacts::test", "cli diagnostic event");
        tracing::trace!(target: "sqlx::query", "postgres://user:secret@db.example.com/macrodb");
        tracing::trace!(target: "aws_sdk_sqs::http", "secret-aws-header");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("cli diagnostic event"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
    assert!(!output.contains("aws_sdk_sqs"), "{output}");
}
