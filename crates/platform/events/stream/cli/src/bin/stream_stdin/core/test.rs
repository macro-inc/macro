use std::{ffi::OsString, io::Cursor, sync::Mutex};

use entity_kind::EntityType;
use rootcause::{Report, report};
use stream_core::{ItemId, StreamId};

use crate::core::{
    DEFAULT_DATABASE_URL, DEFAULT_ENTITY_ID, DEFAULT_REDIS_URL, DEFAULT_STREAM_ID, EnvUrls,
    LocalSslMode, StreamSink, TargetRefusal, parse_local_postgres_url, parse_local_redis_url,
    resolve_raw_target_urls, stream_lines, validate_process_overrides,
};

struct FakeSink {
    events: Mutex<Vec<String>>,
    fail_on_cleanup: bool,
    fail_on_append_call: Option<usize>,
    append_calls: Mutex<usize>,
}

impl FakeSink {
    fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            fail_on_cleanup: false,
            fail_on_append_call: None,
            append_calls: Mutex::new(0),
        }
    }

    fn events(&self) -> Vec<String> {
        self.events.lock().expect("lock events").clone()
    }
}

impl StreamSink for FakeSink {
    async fn cleanup(&self, id: &StreamId) -> Result<(), Report> {
        self.events
            .lock()
            .expect("lock events")
            .push(format!("cleanup:{id}"));
        if self.fail_on_cleanup {
            return Err(report!("cleanup failure"));
        }
        Ok(())
    }

    async fn append(&self, id: &StreamId, payload: serde_json::Value) -> Result<ItemId, Report> {
        let mut calls = self.append_calls.lock().expect("lock calls");
        *calls += 1;
        let call_index = *calls;
        drop(calls);

        if self.fail_on_append_call == Some(call_index) {
            return Err(report!("append failure"));
        }

        let text = payload
            .as_str()
            .expect("stream_stdin appends string payloads");
        self.events
            .lock()
            .expect("lock events")
            .push(format!("append:{id}:{text}"));
        Ok(format!("{call_index}-0"))
    }
}

#[test]
fn resolves_url_precedence_cli_then_env_then_default() {
    let default_resolved = resolve_raw_target_urls(None, None, &EnvUrls::default());
    assert_eq!(default_resolved.redis_url, DEFAULT_REDIS_URL);
    assert_eq!(default_resolved.database_url, DEFAULT_DATABASE_URL);

    let dburl_only = resolve_raw_target_urls(
        None,
        None,
        &EnvUrls {
            redis_url: None,
            dburl: Some("redis://127.0.0.1:6381".to_owned()),
            database_url: Some("postgres://127.0.0.1:5433/localdb".to_owned()),
        },
    );
    assert_eq!(dburl_only.redis_url, "redis://127.0.0.1:6381");
    assert_eq!(dburl_only.database_url, "postgres://127.0.0.1:5433/localdb");

    let redis_over_dburl = resolve_raw_target_urls(
        None,
        None,
        &EnvUrls {
            redis_url: Some("redis://127.0.0.1:6380".to_owned()),
            dburl: Some("redis://127.0.0.1:6381".to_owned()),
            database_url: None,
        },
    );
    assert_eq!(redis_over_dburl.redis_url, "redis://127.0.0.1:6380");

    let cli_wins = resolve_raw_target_urls(
        Some("redis://localhost:6382"),
        Some("postgres://localhost:5434/macrodb"),
        &EnvUrls {
            redis_url: Some("redis://remote.example:6379".to_owned()),
            dburl: Some("redis://remote2.example:6379".to_owned()),
            database_url: Some("postgres://remote.example/macrodb".to_owned()),
        },
    );
    assert_eq!(cli_wins.redis_url, "redis://localhost:6382");
    assert_eq!(cli_wins.database_url, "postgres://localhost:5434/macrodb");
}

#[test]
fn rejects_ambient_pg_and_sensitive_logging_overrides() {
    assert!(validate_process_overrides([OsString::from("PATH"), OsString::from("HOME")]).is_ok());

    for key in [
        "PGHOST",
        "PGHOSTADDR",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGDATABASE",
        "PGOPTIONS",
        "PGSSLMODE",
        "PGSSLCERT",
        "PGSSLKEY",
        "PGSSLROOTCERT",
        "PG_FUTURE_SETTING",
        "LOG_SENSITIVE_BODIES",
    ] {
        let err = validate_process_overrides([OsString::from("PATH"), OsString::from(key)])
            .expect_err("ambient override must be refused");
        assert_eq!(
            err,
            TargetRefusal::AmbientOverride {
                name: key.to_owned(),
            }
        );
        assert!(err.to_string().contains(key));
    }
}

#[test]
fn accepts_valid_local_redis_urls_and_redacts_debug() {
    let default_target = parse_local_redis_url(DEFAULT_REDIS_URL).expect("default redis url");
    assert_eq!(default_target.host(), "127.0.0.1");
    assert_eq!(default_target.port(), 6379);
    assert!(!default_target.tls());
    assert_eq!(default_target.db(), 0);
    assert_eq!(default_target.username(), None);
    assert_eq!(default_target.password(), None);

    let tls_ipv6 =
        parse_local_redis_url("rediss://devuser:s%40cret@LOCALHOST:6380/4").expect("tls localhost");
    assert_eq!(tls_ipv6.host(), "localhost");
    assert_eq!(tls_ipv6.port(), 6380);
    assert!(tls_ipv6.tls());
    assert_eq!(tls_ipv6.db(), 4);
    assert_eq!(tls_ipv6.username(), Some("devuser"));
    assert_eq!(tls_ipv6.password(), Some("s@cret"));

    let debug_output = format!("{tls_ipv6:?}");
    assert!(!debug_output.contains("devuser"));
    assert!(!debug_output.contains("s@cret"));

    let ipv6 = parse_local_redis_url("redis://[::1]:6379/").expect("ipv6 loopback");
    assert_eq!(ipv6.host(), "::1");
    assert_eq!(ipv6.db(), 0);

    let loopback_subnet =
        parse_local_redis_url("redis://:onlypass@127.0.0.2:6381/1").expect("127.0.0.2");
    assert_eq!(loopback_subnet.host(), "127.0.0.2");
    assert_eq!(loopback_subnet.username(), None);
    assert_eq!(loopback_subnet.password(), Some("onlypass"));
}

#[test]
fn rejects_non_loopback_or_unsafe_redis_urls_without_echoing_secrets() {
    let secret = "super-secret-redis-token-98765";
    let cases = [
        "".to_owned(),
        format!(" redis://:{secret}@127.0.0.1:6379"),
        format!("redis://:{secret}@127.0.0.1:6379\0"),
        format!("redis://:{secret}%00@127.0.0.1:6379"),
        format!("redis://:{secret}@127.0.0.1:6379\n"),
        format!("redis://:{secret}@redis.internal:6379"),
        format!("redis://:{secret}@10.0.0.1:6379"),
        format!("redis://:{secret}@0.0.0.0:6379"),
        format!("redis://:{secret}@[::]:6379"),
        format!("redis://:{secret}@[::ffff:127.0.0.1]:6379"),
        format!("redis://:{secret}@127.1:6379"),
        format!("redis://:{secret}@0177.0.0.1:6379"),
        format!("redis://:{secret}@2130706433:6379"),
        format!("redis://:{secret}@localhost.:6379"),
        format!("redis://:{secret}@evil.localhost:6379"),
        format!("redis://:{secret}@127.0.0.1%2e.evil.com:6379"),
        format!("redis://:{secret}@localhost,evil.com:6379"),
        format!("redis://:{secret}@/0"),
        format!("redis+unix:///tmp/redis.sock?secret={secret}"),
        format!("http://user:{secret}@127.0.0.1:6379"),
        format!("redis://:{secret}@127.0.0.1:0"),
        format!("redis://:{secret}@127.0.0.1:6379/not-a-db"),
        format!("redis://:{secret}@127.0.0.1:6379/-1"),
        format!("redis://:{secret}@127.0.0.1:6379/0/extra"),
        format!("redis://:{secret}@127.0.0.1:6379/?protocol=resp3"),
        format!("rediss://:{secret}@127.0.0.1:6379/#insecure"),
    ];

    for raw in cases {
        let Err(err) = parse_local_redis_url(&raw) else {
            panic!("expected refusal for {raw:?}");
        };
        let rendered = err.to_string();
        assert!(
            !rendered.contains(secret),
            "error leaked secret for {raw:?}: {rendered}"
        );
    }
}

#[test]
fn accepts_valid_local_postgres_urls_and_redacts_debug() {
    let default_target =
        parse_local_postgres_url(DEFAULT_DATABASE_URL).expect("default postgres url");
    assert_eq!(default_target.host(), "localhost");
    assert_eq!(default_target.port(), 5432);
    assert_eq!(default_target.database(), "macrodb");
    assert_eq!(default_target.username(), None);
    assert_eq!(default_target.password(), None);
    assert_eq!(default_target.ssl_mode(), None);

    let full = parse_local_postgres_url(
        "postgresql://localuser:p%40ssword@127.0.0.1:5433/macrodb?sslmode=disable",
    )
    .expect("full local postgres url");
    assert_eq!(full.host(), "127.0.0.1");
    assert_eq!(full.port(), 5433);
    assert_eq!(full.database(), "macrodb");
    assert_eq!(full.username(), Some("localuser"));
    assert_eq!(full.password(), Some("p@ssword"));
    assert_eq!(full.ssl_mode(), Some(LocalSslMode::Disable));

    let debug_output = format!("{full:?}");
    assert!(!debug_output.contains("localuser"));
    assert!(!debug_output.contains("p@ssword"));

    let ipv6 =
        parse_local_postgres_url("postgres://[::1]:5432/macrodb?sslmode=prefer").expect("ipv6 pg");
    assert_eq!(ipv6.host(), "::1");
    assert_eq!(ipv6.ssl_mode(), Some(LocalSslMode::Prefer));
}

#[test]
fn rejects_non_loopback_or_unsafe_postgres_urls_without_echoing_secrets() {
    let secret = "super-secret-pg-password-54321";
    let cases = [
        "".to_owned(),
        format!(" postgres://user:{secret}@localhost/macrodb"),
        format!("postgres://user:{secret}@localhost/macrodb\0"),
        format!("postgres://user:{secret}%00@localhost/macrodb"),
        format!("postgres://user:{secret}@localhost/macrodb%00"),
        format!(
            "postgres://user:{secret}@macro-db-dev.abc.us-east-1.rds.amazonaws.com:5432/macrodb"
        ),
        format!("postgres://user:{secret}@10.0.0.5:5432/macrodb"),
        format!("postgres://user:{secret}@0.0.0.0:5432/macrodb"),
        format!("postgres://user:{secret}@[::]:5432/macrodb"),
        format!("postgres://user:{secret}@[::ffff:127.0.0.1]:5432/macrodb"),
        format!("postgres://user:{secret}@127.1/macrodb"),
        format!("postgres://user:{secret}@0177.0.0.1/macrodb"),
        format!("postgres://user:{secret}@2130706433/macrodb"),
        format!("postgres://user:{secret}@localhost./macrodb"),
        format!("postgres://user:{secret}@evil.localhost/macrodb"),
        format!("postgres://user:{secret}@localhost%2e/macrodb"),
        format!("postgres://user:{secret}@localhost,evil.com/macrodb"),
        format!("postgres:///macrodb?password={secret}"),
        format!("http://user:{secret}@127.0.0.1:5432/macrodb"),
        format!("postgres://user:{secret}@127.0.0.1:0/macrodb"),
        format!("postgres://user:{secret}@127.0.0.1/"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb/extra"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?host=evil.com"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?hostaddr=10.0.0.1"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?passfile=/etc/passwd"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?options=-c%20search_path=evil"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?sslrootcert=/tmp/ca.pem"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?sslmode=verify-full"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb?sslmode=disable&sslmode=prefer"),
        format!("postgres://user:{secret}@127.0.0.1/macrodb#frag"),
    ];

    for raw in cases {
        let Err(err) = parse_local_postgres_url(&raw) else {
            panic!("expected refusal for {raw:?}");
        };
        let rendered = err.to_string();
        assert!(
            !rendered.contains(secret),
            "error leaked secret for {raw:?}: {rendered}"
        );
    }
}

#[tokio::test]
async fn streams_trimmed_non_empty_lines_in_order_without_cleanup() {
    let sink = FakeSink::new();
    let stream_id = StreamId {
        entity_type: EntityType::Channel,
        entity_id: DEFAULT_ENTITY_ID.to_owned(),
        stream_id: DEFAULT_STREAM_ID.to_owned(),
    };
    let input = Cursor::new(b"first  \n\n   \t\r\n  second\r\nthird".as_slice());

    let summary = stream_lines(input, &sink, &stream_id, false)
        .await
        .expect("stream lines");

    assert!(!summary.cleaned_up);
    assert_eq!(summary.appended_lines, 3);
    assert_eq!(summary.skipped_empty_lines, 2);
    assert_eq!(
        sink.events(),
        vec![
            format!("append:{stream_id}:first"),
            format!("append:{stream_id}:  second"),
            format!("append:{stream_id}:third"),
        ]
    );
}

#[tokio::test]
async fn runs_cleanup_before_appending_when_enabled() {
    let sink = FakeSink::new();
    let stream_id = StreamId {
        entity_type: EntityType::Document,
        entity_id: "doc-1".to_owned(),
        stream_id: "stdin".to_owned(),
    };
    let input = Cursor::new(b"hello\nworld\n".as_slice());

    let summary = stream_lines(input, &sink, &stream_id, true)
        .await
        .expect("cleanup and stream lines");

    assert!(summary.cleaned_up);
    assert_eq!(summary.appended_lines, 2);
    assert_eq!(summary.skipped_empty_lines, 0);
    assert_eq!(
        sink.events(),
        vec![
            "cleanup:document:doc-1:stdin".to_owned(),
            "append:document:doc-1:stdin:hello".to_owned(),
            "append:document:doc-1:stdin:world".to_owned(),
        ]
    );
}

#[tokio::test]
async fn aborts_before_appending_if_cleanup_fails_and_propagates_append_errors() {
    let mut failing_cleanup = FakeSink::new();
    failing_cleanup.fail_on_cleanup = true;
    let stream_id = StreamId {
        entity_type: EntityType::Channel,
        entity_id: "chan-1".to_owned(),
        stream_id: "stdin".to_owned(),
    };

    let err = stream_lines(
        Cursor::new(b"line-1\n".as_slice()),
        &failing_cleanup,
        &stream_id,
        true,
    )
    .await
    .expect_err("cleanup error must abort");
    assert!(err.to_string().contains("cleanup failure"));
    assert_eq!(
        failing_cleanup.events(),
        vec!["cleanup:channel:chan-1:stdin".to_owned()]
    );

    let mut failing_append = FakeSink::new();
    failing_append.fail_on_append_call = Some(2);
    let err = stream_lines(
        Cursor::new(b"line-1\nline-2\nline-3\n".as_slice()),
        &failing_append,
        &stream_id,
        false,
    )
    .await
    .expect_err("append error must stop streaming");
    assert!(err.to_string().contains("append failure"));
    assert_eq!(
        failing_append.events(),
        vec!["append:channel:chan-1:stdin:line-1".to_owned()]
    );
}
