use std::io;
use std::sync::{Arc, Mutex};

use futures::stream::StreamExt as _;
use macro_env::Environment;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use crate::core::{parse_postgres_url, validate_internal_auth_key, validate_sfs_url};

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
fn raw_env_config_debug_redacts_secrets() {
    let raw = RawEnvConfig {
        database_url: Some("postgres://admin:secret-db-pass@127.0.0.1:5432/macrodb".to_owned()),
        internal_auth_key: Some("secret-auth-key-value".to_owned()),
        ..Default::default()
    };

    let debug = format!("{raw:?}");
    assert!(!debug.contains("secret-db-pass"), "{debug}");
    assert!(!debug.contains("secret-auth-key-value"), "{debug}");
}

#[test]
fn subscriber_filters_out_non_cli_targets_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(target: "cleanup_unused_sfs::test", "cli diagnostic event");
        tracing::trace!(target: "sqlx::query", "postgres://user:secret@db.example.com/macrodb");
        tracing::trace!(target: "reqwest::connect", "x-internal-auth-key: secret-token");
        tracing::trace!(target: "hyper_util::client", "secret-body");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("cli diagnostic event"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
    assert!(!output.contains("reqwest"), "{output}");
}

#[tokio::test]
async fn validate_and_stream_uuids_file_handles_valid_and_rejects_malformed() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();

    let dir = std::env::temp_dir().join(format!("cleanup_unused_sfs_outbound_{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let valid_path = dir.join("valid.txt");
    std::fs::write(
        &valid_path,
        format!("\n{}\n  {}  \n\n", u1.hyphenated(), u2.hyphenated()),
    )
    .expect("write valid file");

    assert_eq!(
        validate_and_count_uuids_file(&valid_path).expect("count valid"),
        2
    );

    let streamed: Vec<Uuid> = stream_uuids_from_file(&valid_path)
        .expect("open stream")
        .map(|res| res.expect("valid uuid"))
        .collect()
        .await;
    assert_eq!(streamed, vec![u1, u2]);

    let bad_path = dir.join("bad.txt");
    std::fs::write(&bad_path, format!("{}\n../etc/passwd\n", u1.hyphenated()))
        .expect("write bad file");
    let err = validate_and_count_uuids_file(&bad_path).expect_err("reject malformed line");
    assert!(err.to_string().contains("line 2"), "{err}");
    assert!(!err.to_string().contains("etc/passwd"), "{err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn http_sfs_deleter_handles_bulk_and_single_404_against_wiremock() {
    let server = wiremock::MockServer::start().await;
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let u3 = Uuid::now_v7();

    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/file/bulk-delete"))
        .and(wiremock::matchers::header(
            "x-internal-auth-key",
            "test-internal-key",
        ))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "total": 2,
            "succeeded": 1,
            "failed": 1,
            "results": [
                { "file_id": u1.hyphenated().to_string(), "success": true, "error": null },
                { "file_id": u2.hyphenated().to_string(), "success": false, "error": "File not found (404)" }
            ]
        })))
        .mount(&server)
        .await;

    wiremock::Mock::given(wiremock::matchers::method("DELETE"))
        .and(wiremock::matchers::path(format!(
            "/internal/file/{}",
            u3.hyphenated()
        )))
        .respond_with(wiremock::ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let sfs_url = validate_sfs_url(Environment::Local, &server.uri()).expect("loopback mock uri");
    let auth_key = validate_internal_auth_key("test-internal-key").expect("valid auth key");
    let deleter = HttpSfsDeleter::new(&sfs_url, &auth_key).expect("build deleter");

    let bulk = deleter.bulk_delete(&[u1, u2]).await.expect("bulk delete");
    assert_eq!(
        bulk,
        vec![
            BulkDeleteItem {
                file_id: u1,
                outcome: SfsItemOutcome::Deleted,
            },
            BulkDeleteItem {
                file_id: u2,
                outcome: SfsItemOutcome::AlreadyDeleted,
            },
        ]
    );

    assert_eq!(deleter.delete_one(u3).await, SfsItemOutcome::AlreadyDeleted);
}
