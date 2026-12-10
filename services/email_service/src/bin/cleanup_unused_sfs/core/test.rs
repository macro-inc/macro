use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Mutex;

use futures::stream;
use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

#[derive(Default)]
struct FakeSfsDeleter {
    fail_bulk: bool,
    bulk_outcomes: HashMap<Uuid, SfsItemOutcome>,
    omit_from_bulk: HashSet<Uuid>,
    single_outcomes: HashMap<Uuid, SfsItemOutcome>,
    bulk_batches_seen: Mutex<Vec<Vec<Uuid>>>,
    single_calls_seen: Mutex<Vec<Uuid>>,
}

impl SfsDeleter for FakeSfsDeleter {
    async fn bulk_delete(&self, uuids: &[Uuid]) -> Result<Vec<BulkDeleteItem>, Report> {
        self.bulk_batches_seen
            .lock()
            .expect("lock bulk batches")
            .push(uuids.to_vec());

        if self.fail_bulk {
            return Err(report!("SFS bulk delete failed with HTTP 503"));
        }

        let mut results = Vec::new();
        for &uuid in uuids {
            if self.omit_from_bulk.contains(&uuid) {
                continue;
            }
            let outcome = self
                .bulk_outcomes
                .get(&uuid)
                .cloned()
                .unwrap_or(SfsItemOutcome::Deleted);
            results.push(BulkDeleteItem {
                file_id: uuid,
                outcome,
            });
        }
        Ok(results)
    }

    async fn delete_one(&self, uuid: Uuid) -> SfsItemOutcome {
        self.single_calls_seen
            .lock()
            .expect("lock single calls")
            .push(uuid);
        self.single_outcomes
            .get(&uuid)
            .cloned()
            .unwrap_or(SfsItemOutcome::Deleted)
    }
}

#[derive(Default)]
struct FakeMappingStore {
    fail_bulk: bool,
    fail_single_for: HashSet<String>,
    missing_urls: HashSet<String>,
    bulk_deleted_urls: Mutex<Vec<Vec<String>>>,
    single_deleted_urls: Mutex<Vec<String>>,
}

impl MappingStore for FakeMappingStore {
    async fn bulk_delete_mappings(&self, destination_urls: &[String]) -> Result<u64, Report> {
        self.bulk_deleted_urls
            .lock()
            .expect("lock bulk db")
            .push(destination_urls.to_vec());

        if self.fail_bulk {
            return Err(report!("db bulk delete failed"));
        }

        let deleted = destination_urls
            .iter()
            .filter(|url| !self.missing_urls.contains(*url))
            .count();
        Ok(u64::try_from(deleted).expect("usize fits u64"))
    }

    async fn delete_mapping(&self, destination_url: &str) -> Result<u64, Report> {
        self.single_deleted_urls
            .lock()
            .expect("lock single db")
            .push(destination_url.to_owned());

        if self.fail_single_for.contains(destination_url) {
            return Err(report!("db single delete failed"));
        }

        if self.missing_urls.contains(destination_url) {
            return Ok(0);
        }

        Ok(1)
    }
}

fn sample_request(total_uuids: usize, batch_size: usize, concurrency: usize) -> CleanupRequest {
    CleanupRequest {
        environment: Environment::Local,
        database: Some("127.0.0.1:5432/macrodb".to_owned()),
        sfs_url: "http://localhost:8100".to_owned(),
        destination_url_prefix: "http://localhost:8100/file/".to_owned(),
        uuids_file: "unused_sfs_uuids.txt".to_owned(),
        batch_size: BatchSize::try_new(batch_size).expect("valid batch size"),
        concurrency: NonZeroUsize::new(concurrency).expect("valid concurrency"),
        total_uuids,
    }
}

#[test]
fn batch_size_and_concurrency_defaults_and_bounds() {
    assert_eq!(BatchSize::DEFAULT.get(), 50);
    assert_eq!(
        resolve_batch_size(None, None).expect("default batch").get(),
        50
    );
    assert_eq!(
        resolve_batch_size(None, Some("100"))
            .expect("max batch")
            .get(),
        100
    );
    assert_eq!(
        resolve_batch_size(None, Some("1"))
            .expect("min batch")
            .get(),
        1
    );
    assert!(resolve_batch_size(None, Some("0")).is_err());
    assert!(resolve_batch_size(None, Some("101")).is_err());
    assert!(resolve_batch_size(None, Some("not-a-number")).is_err());

    assert_eq!(
        resolve_concurrency(None, None)
            .expect("default concurrency")
            .get(),
        5
    );
    assert_eq!(
        resolve_concurrency(None, Some("12"))
            .expect("env concurrency")
            .get(),
        12
    );
    assert!(resolve_concurrency(None, Some("0")).is_err());
    assert!(resolve_concurrency(None, Some("-1")).is_err());
}

#[test]
fn resolve_uuids_file_rejects_empty_and_nul_bytes() {
    assert_eq!(
        resolve_uuids_file(None, None).expect("default path"),
        Path::new("unused_sfs_uuids.txt")
    );
    assert_eq!(
        resolve_uuids_file(Some(Path::new("/tmp/ids.txt")), Some("ignored.txt"))
            .expect("cli overrides env"),
        Path::new("/tmp/ids.txt")
    );
    assert_eq!(
        resolve_uuids_file(None, Some("/tmp/env_ids.txt")).expect("env path"),
        Path::new("/tmp/env_ids.txt")
    );
    assert!(resolve_uuids_file(None, Some("")).is_err());
    assert!(resolve_uuids_file(None, Some("   ")).is_err());
    assert!(resolve_uuids_file(None, Some("ids\0.txt")).is_err());
    assert!(resolve_uuids_file(None, Some("ids\n.txt")).is_err());
}

#[test]
fn validate_internal_auth_key_redacts_debug_and_rejects_invalid_values() {
    let secret = "super-secret-internal-auth-key-42";
    let key = validate_internal_auth_key(secret).expect("valid auth key");
    assert_eq!(key.expose(), secret);
    let debug = format!("{key:?}");
    assert!(!debug.contains(secret), "{debug}");

    for bad in [
        "",
        " secret-leading",
        "secret-trailing ",
        "secret\nnewline",
        "secret\0nul",
        "secret-\u{00e9}",
    ] {
        let err = validate_internal_auth_key(bad).expect_err(bad);
        if !bad.is_empty() {
            assert!(!err.to_string().contains(bad));
        }
    }
}

#[test]
fn ambient_environment_and_process_override_guards() {
    assert!(validate_ambient_environment(Environment::Local, None).is_ok());
    assert!(validate_ambient_environment(Environment::Local, Some("local")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Production, Some("prod")).is_ok());

    assert!(matches!(
        validate_ambient_environment(Environment::Develop, Some("prod")),
        Err(TargetRefusal::EnvironmentDisagrees { .. })
    ));
    assert!(matches!(
        validate_ambient_environment(Environment::Production, Some("staging")),
        Err(TargetRefusal::InvalidAmbientEnvironment { .. })
    ));

    assert!(validate_process_overrides([OsString::from("RUST_LOG")]).is_ok());
    for key in [
        "PGHOST",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGOPTIONS",
        "PGSSLMODE",
        "LOG_SENSITIVE_BODIES",
    ] {
        assert!(matches!(
            validate_process_overrides([OsString::from(key)]),
            Err(TargetRefusal::AmbientOverride { ref name }) if name == key
        ));
    }
}

#[test]
fn parse_postgres_url_enforces_loopback_remote_shorthand_ipv4_and_dot_localhost() {
    let secret = "pg-secret-9876";
    let local = parse_postgres_url(
        Environment::Local,
        &format!("postgres://localuser:{secret}@127.0.0.1:5432/macrodb?sslmode=disable"),
    )
    .expect("valid local pg");
    assert_eq!(local.sanitized_display(), "127.0.0.1:5432/macrodb");
    assert!(!format!("{local:?}").contains(secret));

    let dev = parse_postgres_url(
        Environment::Develop,
        &format!("postgres://admin:{secret}@macro-db-dev.abc.example.com:5432/macrodb"),
    )
    .expect("valid dev pg");
    assert_eq!(dev.ssl_mode(), SslMode::Require);

    let prod = parse_postgres_url(
        Environment::Production,
        &format!(
            "postgresql://admin:{secret}@macro-db-prod.xyz.example.com:5432/macrodb?sslmode=verify-full"
        ),
    )
    .expect("valid prod pg");
    assert_eq!(prod.ssl_mode(), SslMode::VerifyFull);

    // Local refuses remote hosts and unsafe query params.
    for bad in [
        "postgres://u:pw@macro-db-dev.abc.example.com:5432/macrodb",
        "postgres://u:pw@127.0.0.1:5432/macrodb?host=evil.example.com",
        "postgres://u:pw@127.0.0.1:5432/macrodb?sslmode=disable&sslmode=require",
        "postgres://u:pw@127.0.0.1:0/macrodb",
        "http://127.0.0.1:5432/macrodb",
    ] {
        let err = parse_postgres_url(Environment::Local, bad).expect_err(bad);
        assert!(!err.to_string().contains("pw"));
    }

    // Remote envs refuse loopback, *.localhost, shorthand IPv4, cross-env hosts, and weak TLS.
    for (env, bad) in [
        (
            Environment::Develop,
            "postgres://u:pw@127.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:pw@foo.localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@a.b.localhost.:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://db.localhost.localdomain:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:pw@127.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@2130706433:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:pw@0x7f000001:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@0177.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@0:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@0.0.0.0:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@[::1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@[::ffff:127.0.0.1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:pw@[::127.0.0.1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:pw@macro-db-prod.abc.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://u:pw@db.prod.example.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://u:pw@macro-db-dev.abc.example.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://u:pw@db.dev.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://u:pw@db.dev.example.com:5432/macrodb?sslmode=disable",
        ),
        (
            Environment::Production,
            "postgres://u:pw@db.prod.example.com:5432/macrodb?options=-c%20x=1",
        ),
    ] {
        let err = parse_postgres_url(env, bad).expect_err(bad);
        assert!(!err.to_string().contains("pw"), "{env} {bad}: {err}");
    }
}

#[test]
fn resolve_sfs_url_and_destination_prefix_enforce_env_and_origin_agreement() {
    let local = resolve_sfs_url(Environment::Local, None, None, None).expect("local sfs default");
    assert_eq!(local.as_str(), "http://localhost:8100");
    let local_prefix =
        resolve_destination_url_prefix(Environment::Local, &local, None, None).expect("default");
    assert_eq!(local_prefix.as_str(), "http://localhost:8100/file/");

    let dev = resolve_sfs_url(Environment::Develop, None, None, None).expect("dev sfs default");
    assert_eq!(dev.as_str(), "https://static-file-service-dev.macro.com");
    let dev_prefix =
        resolve_destination_url_prefix(Environment::Develop, &dev, None, None).expect("default");
    assert_eq!(
        dev_prefix.as_str(),
        "https://static-file-service-dev.macro.com/file/"
    );

    let prod =
        resolve_sfs_url(Environment::Production, None, None, None).expect("prod sfs default");
    assert_eq!(prod.as_str(), "https://static-file-service.macro.com");

    // Cross-env OVERRIDE_STATIC_FILE_SERVICE_URL is always refused, even if --sfs-url is given.
    assert!(
        resolve_sfs_url(
            Environment::Develop,
            Some("https://static-file-service-dev.macro.com"),
            None,
            Some("https://static-file-service.macro.com"),
        )
        .is_err()
    );
    assert!(
        resolve_sfs_url(
            Environment::Production,
            None,
            None,
            Some("https://static-file-service-dev.macro.com"),
        )
        .is_err()
    );

    // Conflicting SFS_URL and OVERRIDE_STATIC_FILE_SERVICE_URL are refused.
    assert!(
        resolve_sfs_url(
            Environment::Local,
            None,
            Some("http://localhost:8100"),
            Some("http://127.0.0.1:8100"),
        )
        .is_err()
    );

    // Invalid / cross-env / loopback / *.localhost / shorthand IPv4 SFS URLs refused.
    for (env, bad) in [
        (
            Environment::Local,
            "https://static-file-service-dev.macro.com",
        ),
        (
            Environment::Develop,
            "http://static-file-service-dev.macro.com",
        ),
        (
            Environment::Develop,
            "https://static-file-service.macro.com",
        ),
        (Environment::Develop, "https://sfs-prod.example.com"),
        (Environment::Develop, "https://localhost:8100"),
        (Environment::Develop, "https://foo.localhost:8100"),
        (Environment::Develop, "https://127.1:8100"),
        (Environment::Develop, "https://2130706433"),
        (Environment::Develop, "https://0x7f000001"),
        (Environment::Develop, "https://10.1"),
        (
            Environment::Production,
            "https://static-file-service-dev.macro.com",
        ),
        (Environment::Production, "https://sfs.dev.example.com"),
        (
            Environment::Production,
            "http://static-file-service.macro.com",
        ),
        (Environment::Production, "https://sub.localhost"),
        (
            Environment::Production,
            "https://user:pass@sfs.prod.example.com",
        ),
        (
            Environment::Production,
            "https://static-file-service.macro.com?x=1",
        ),
    ] {
        assert!(
            validate_sfs_url(env, bad).is_err(),
            "expected SFS URL refusal for {env}: {bad}"
        );
    }

    // Destination URL prefix must match SFS origin and end with /file/.
    assert!(
        validate_destination_url_prefix(
            Environment::Develop,
            &dev,
            "https://static-file-service-dev.macro.com/file"
        )
        .is_err()
    );
    assert!(
        validate_destination_url_prefix(
            Environment::Develop,
            &dev,
            "https://static-file-service-dev.macro.com/other/"
        )
        .is_err()
    );
    assert!(
        validate_destination_url_prefix(
            Environment::Develop,
            &dev,
            "https://other-dev.macro.com/file/"
        )
        .is_err()
    );
    assert!(
        validate_destination_url_prefix(
            Environment::Develop,
            &dev,
            "https://static-file-service-dev.macro.com:8443/file/"
        )
        .is_err()
    );
    assert!(
        validate_destination_url_prefix(
            Environment::Develop,
            &dev,
            "https://static-file-service-dev.macro.com/a/../file/"
        )
        .is_err()
    );
}

#[test]
fn parse_uuid_line_validates_strictly_and_rejects_traversal() {
    let sample = Uuid::now_v7();
    assert_eq!(parse_uuid_line("", 1).expect("blank"), None);
    assert_eq!(parse_uuid_line("   \t  ", 2).expect("spaces"), None);
    assert_eq!(
        parse_uuid_line(&format!("  {}  ", sample.hyphenated()), 3).expect("valid"),
        Some(sample)
    );
    assert_eq!(
        parse_uuid_line(&sample.hyphenated().to_string().to_uppercase(), 4).expect("uppercase"),
        Some(sample)
    );

    for bad in [
        "../etc/passwd",
        "../../secret-file",
        &format!("{}/../other", sample.hyphenated()),
        &format!("{}?delete=all", sample.hyphenated()),
        &format!("{{{}}}", sample.hyphenated()),
        &format!("urn:uuid:{}", sample.hyphenated()),
        "not-a-uuid-at-all",
        "secret-password-value",
    ] {
        let err = parse_uuid_line(bad, 7).expect_err(bad);
        assert_eq!(err, UuidFileError::InvalidUuid { line: 7 });
        assert!(
            !err.to_string().contains(bad),
            "error echoed line content: {err}"
        );
    }
}

#[tokio::test]
async fn run_cleanup_execute_batches_and_deletes_db_only_for_sfs_deleted() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let u3 = Uuid::now_v7();
    let u4 = Uuid::now_v7();

    let mut sfs = FakeSfsDeleter::default();
    sfs.bulk_outcomes.insert(u1, SfsItemOutcome::Deleted);
    sfs.bulk_outcomes.insert(u2, SfsItemOutcome::AlreadyDeleted);
    sfs.bulk_outcomes
        .insert(u3, SfsItemOutcome::Failed("HTTP 500".to_owned()));
    sfs.bulk_outcomes.insert(u4, SfsItemOutcome::Deleted);

    let mappings = FakeMappingStore::default();
    let request = sample_request(4, 2, 2);
    let progress_events = Mutex::new(Vec::new());

    let report = run_cleanup_execute(
        &sfs,
        &mappings,
        request,
        stream::iter([Ok(u1), Ok(u2), Ok(u3), Ok(u4)]),
        |p| progress_events.lock().expect("lock progress").push(p),
    )
    .await;

    assert_eq!(report.mode, Mode::Execute);
    assert_eq!(report.total_uuids, 4);
    assert_eq!(report.processed, 4);
    assert_eq!(report.sfs_deleted, 2);
    assert_eq!(report.sfs_already_deleted, 1);
    assert_eq!(report.sfs_failed, 1);
    assert_eq!(report.db_deleted, 2);
    assert_eq!(report.db_failed, 0);
    assert_eq!(report.read_errors, 0);
    assert_eq!(report.outcome(), Outcome::PartialFailure);

    // Every bulk batch respected batch_size = 2.
    let batches = sfs.bulk_batches_seen.lock().expect("lock bulk batches");
    assert_eq!(batches.len(), 2);
    assert!(batches.iter().all(|b| b.len() == 2));

    // Only u1 and u4 (SFS Deleted) were sent to Postgres — never u2 (404) or u3 (Failed).
    let deleted_urls: HashSet<String> = mappings
        .bulk_deleted_urls
        .lock()
        .expect("lock bulk db")
        .iter()
        .flatten()
        .cloned()
        .collect();
    assert_eq!(deleted_urls.len(), 2);
    assert!(deleted_urls.contains(&format!("http://localhost:8100/file/{}", u1.hyphenated())));
    assert!(deleted_urls.contains(&format!("http://localhost:8100/file/{}", u4.hyphenated())));
    assert!(!deleted_urls.contains(&format!("http://localhost:8100/file/{}", u2.hyphenated())));
    assert!(!deleted_urls.contains(&format!("http://localhost:8100/file/{}", u3.hyphenated())));
}

#[tokio::test]
async fn run_cleanup_execute_falls_back_to_single_deletes_on_bulk_error() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();
    let u3 = Uuid::now_v7();

    let mut sfs = FakeSfsDeleter {
        fail_bulk: true,
        ..Default::default()
    };
    sfs.single_outcomes.insert(u1, SfsItemOutcome::Deleted);
    sfs.single_outcomes
        .insert(u2, SfsItemOutcome::AlreadyDeleted);
    sfs.single_outcomes
        .insert(u3, SfsItemOutcome::Failed("HTTP 502".to_owned()));

    let mappings = FakeMappingStore::default();
    let request = sample_request(3, 10, 2);

    let report = run_cleanup_execute(
        &sfs,
        &mappings,
        request,
        stream::iter([Ok(u1), Ok(u2), Ok(u3)]),
        |_| {},
    )
    .await;

    assert_eq!(report.processed, 3);
    assert_eq!(report.sfs_deleted, 1);
    assert_eq!(report.sfs_already_deleted, 1);
    assert_eq!(report.sfs_failed, 1);
    assert_eq!(report.db_deleted, 1);
    assert_eq!(report.db_failed, 0);
    assert_eq!(report.outcome(), Outcome::PartialFailure);

    let single_db = mappings.single_deleted_urls.lock().expect("lock single db");
    assert_eq!(
        *single_db,
        vec![format!("http://localhost:8100/file/{}", u1.hyphenated())]
    );
}

#[tokio::test]
async fn run_cleanup_execute_succeeds_when_all_deleted_or_already_deleted() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();

    let mut sfs = FakeSfsDeleter::default();
    sfs.bulk_outcomes.insert(u1, SfsItemOutcome::Deleted);
    sfs.bulk_outcomes.insert(u2, SfsItemOutcome::AlreadyDeleted);

    let mappings = FakeMappingStore::default();
    let report = run_cleanup_execute(
        &sfs,
        &mappings,
        sample_request(2, 50, 5),
        stream::iter([Ok(u1), Ok(u2)]),
        |_| {},
    )
    .await;

    assert_eq!(report.outcome(), Outcome::Success);
    assert_eq!(report.sfs_deleted, 1);
    assert_eq!(report.sfs_already_deleted, 1);
    assert_eq!(report.db_deleted, 1);
    assert_eq!(report.db_failed, 0);
}

#[tokio::test]
async fn run_cleanup_execute_marks_partial_failure_on_stream_error_and_omitted_ids() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();

    let mut sfs = FakeSfsDeleter::default();
    sfs.omit_from_bulk.insert(u2);

    let mappings = FakeMappingStore::default();
    let report = run_cleanup_execute(
        &sfs,
        &mappings,
        sample_request(3, 50, 2),
        stream::iter([Ok(u1), Ok(u2), Err(report!("mid-stream read error"))]),
        |_| {},
    )
    .await;

    assert_eq!(report.sfs_deleted, 1);
    assert_eq!(report.sfs_failed, 1);
    assert_eq!(report.db_deleted, 1);
    assert_eq!(report.read_errors, 1);
    assert_eq!(report.outcome(), Outcome::PartialFailure);
}
