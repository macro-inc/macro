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
fn build_postgres_options_uses_validated_fields_and_mode_options() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let verify_opts = build_postgres_options(&target, BackfillMode::Verify);
    assert_eq!(verify_opts.get_host(), "127.0.0.1");
    assert_eq!(verify_opts.get_port(), 5439);
    assert_eq!(verify_opts.get_database(), Some("macrodb"));
    assert_eq!(verify_opts.get_username(), "localuser");
    let verify_debug = format!("{verify_opts:?}");
    assert!(
        verify_debug.contains("default_transaction_read_only"),
        "{verify_debug}"
    );

    let set_true_opts = build_postgres_options(&target, BackfillMode::SetTrueOnly);
    let set_true_debug = format!("{set_true_opts:?}");
    assert!(
        !set_true_debug.contains("default_transaction_read_only"),
        "{set_true_debug}"
    );

    let recompute_opts = build_postgres_options(&target, BackfillMode::FullRecompute);
    let recompute_debug = format!("{recompute_opts:?}");
    assert!(
        !recompute_debug.contains("default_transaction_read_only"),
        "{recompute_debug}"
    );
}

#[test]
fn sanitize_sqlx_error_never_echoes_raw_detail() {
    let secret = "macro|alice@example.com-and-pg-password";
    let err = sanitize_sqlx_error(
        "setting signal flags",
        &sqlx::Error::Protocol(secret.to_owned()),
    );
    let rendered = err.format_current_context().to_string();
    assert!(rendered.contains("setting signal flags"), "{rendered}");
    assert!(!rendered.contains(secret), "{rendered}");
}

#[test]
fn subscriber_filters_targets_strictly_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(
            target: "backfill_signal_flags::core",
            "signal flag backfill starting"
        );
        tracing::trace!(
            target: "sqlx::query",
            "postgres://user:secret@db.example.com/macrodb macro|alice@example.com"
        );
        tracing::trace!(
            target: "email_utils::notification",
            "confidential-email-address@example.com"
        );
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("signal flag backfill starting"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
    assert!(!output.contains("alice@example.com"), "{output}");
    assert!(
        !output.contains("confidential-email-address@example.com"),
        "{output}"
    );
}
