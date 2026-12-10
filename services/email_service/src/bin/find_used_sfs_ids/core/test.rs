use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

#[test]
fn default_sfs_domain_derives_from_service_urls_for_each_environment() {
    let local = default_sfs_domain_for_environment(Environment::Local).expect("local default");
    assert_eq!(local.as_str(), "localhost:8100");
    assert!(local.has_explicit_port());

    let dev = default_sfs_domain_for_environment(Environment::Develop).expect("dev default");
    assert_eq!(dev.as_str(), "static-file-service-dev.macro.com");
    assert!(!dev.has_explicit_port());

    let prod = default_sfs_domain_for_environment(Environment::Production).expect("prod default");
    assert_eq!(prod.as_str(), "static-file-service.macro.com");
    assert!(!prod.has_explicit_port());
}

#[test]
fn validates_sfs_domain_strictly_against_environment() {
    assert_eq!(
        validate_sfs_domain(Environment::Local, "localhost")
            .expect("local localhost")
            .as_str(),
        "localhost"
    );
    assert_eq!(
        validate_sfs_domain(Environment::Local, "127.0.0.1:8100")
            .expect("local ipv4")
            .as_str(),
        "127.0.0.1:8100"
    );
    assert_eq!(
        validate_sfs_domain(Environment::Local, "[::1]:8100")
            .expect("local ipv6")
            .as_str(),
        "[::1]:8100"
    );
    assert_eq!(
        validate_sfs_domain(Environment::Develop, "static-file-service-dev.macro.com")
            .expect("dev host")
            .as_str(),
        "static-file-service-dev.macro.com"
    );
    assert_eq!(
        validate_sfs_domain(Environment::Develop, "custom-sfs-dev.example.com:8443")
            .expect("dev host with port")
            .as_str(),
        "custom-sfs-dev.example.com:8443"
    );
    assert_eq!(
        validate_sfs_domain(Environment::Production, "static-file-service.macro.com")
            .expect("prod host")
            .as_str(),
        "static-file-service.macro.com"
    );

    // Local refuses remote hosts and malformed domains.
    for bad_local in [
        "",
        "   ",
        "localhost:8100 ",
        "localhost\n",
        "http://localhost:8100",
        "https://localhost:8100",
        "localhost:8100/file",
        "localhost:0",
        "localhost:08100",
        "0.0.0.0:8100",
        "static-file-service.macro.com",
        "static-file-service-dev.macro.com",
        "10.0.0.1:8100",
    ] {
        assert!(
            validate_sfs_domain(Environment::Local, bad_local).is_err(),
            "local should reject {bad_local:?}"
        );
    }

    // Dev refuses loopback, shorthand IPv4, prod default, and prod/local tokens.
    for bad_dev in [
        "localhost",
        "localhost:8100",
        "127.0.0.1",
        "127.1",
        "2130706433",
        "0x7f000001",
        "[::1]",
        "[::ffff:127.0.0.1]",
        "foo.localhost",
        "localstack",
        "static-file-service.macro.com",
        "static-file-service-prod.macro.com",
        "sfs-prd.example.com",
        "sfs-local.example.com",
        "https://static-file-service-dev.macro.com",
        "static-file-service-dev.macro.com/file",
        "user@sfs-dev.example.com",
        "static-file-service-dev.macro.com?a=b",
    ] {
        assert!(
            validate_sfs_domain(Environment::Develop, bad_dev).is_err(),
            "dev should reject {bad_dev:?}"
        );
    }

    // Prod refuses loopback, dev default, and dev/local tokens.
    for bad_prod in [
        "localhost:8100",
        "127.0.0.1",
        "foo.localhost",
        "127.1",
        "static-file-service-dev.macro.com",
        "sfs-dev.example.com",
        "sfs-local.example.com",
    ] {
        assert!(
            validate_sfs_domain(Environment::Production, bad_prod).is_err(),
            "prod should reject {bad_prod:?}"
        );
    }
}

#[test]
fn validates_postgres_url_per_environment_and_redacts_secrets() {
    let secret = "super-secret-pg-password";

    let local = parse_postgres_url(
        Environment::Local,
        &format!("postgres://localuser:{secret}@127.0.0.1:5432/macrodb?sslmode=disable"),
    )
    .expect("valid local url");
    assert_eq!(local.sanitized_display(), "127.0.0.1:5432/macrodb");
    assert!(!format!("{local:?}").contains(secret));

    let dev = parse_postgres_url(
        Environment::Develop,
        &format!("postgresql://devuser:{secret}@macro-db-dev.example.com:5432/macrodb"),
    )
    .expect("valid dev url defaults to sslmode=require");
    assert_eq!(dev.ssl_mode(), SslMode::Require);

    let prod = parse_postgres_url(
        Environment::Production,
        &format!(
            "postgres://produser:{secret}@macro-db-prod.example.com:5432/macrodb?sslmode=verify-full"
        ),
    )
    .expect("valid prod url");
    assert_eq!(prod.ssl_mode(), SslMode::VerifyFull);

    for (env, raw) in [
        (
            Environment::Local,
            format!("postgres://u:{secret}@macro-db-dev.example.com:5432/macrodb"),
        ),
        (
            Environment::Develop,
            format!("postgres://u:{secret}@127.0.0.1:5432/macrodb?sslmode=require"),
        ),
        (
            Environment::Develop,
            format!("postgres://u:{secret}@foo.localhost:5432/macrodb?sslmode=require"),
        ),
        (
            Environment::Develop,
            format!("postgres://u:{secret}@127.1:5432/macrodb?sslmode=require"),
        ),
        (
            Environment::Develop,
            format!("postgres://u:{secret}@2130706433:5432/macrodb?sslmode=require"),
        ),
        (
            Environment::Develop,
            format!("postgres://u:{secret}@macro-db-prod.example.com:5432/macrodb?sslmode=require"),
        ),
        (
            Environment::Production,
            format!("postgres://u:{secret}@macro-db-dev.example.com:5432/macrodb?sslmode=require"),
        ),
        (
            Environment::Production,
            format!("postgres://u:{secret}@macro-db-prod.example.com:5432/macrodb?sslmode=disable"),
        ),
        (
            Environment::Local,
            format!("postgres://u:{secret}@127.0.0.1:5432/macrodb?host=evil.internal"),
        ),
    ] {
        let err = parse_postgres_url(env, &raw).expect_err("should refuse invalid pg url");
        assert!(!err.to_string().contains(secret), "{err}");
    }
}

#[test]
fn ambient_environment_and_process_overrides_fail_closed() {
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("prod")).is_err());
    assert!(validate_ambient_environment(Environment::Local, Some("staging")).is_err());

    assert!(validate_process_overrides([OsString::from("HOME"), OsString::from("PATH")]).is_ok());
    assert!(validate_process_overrides([OsString::from("PGHOST")]).is_err());
    assert!(validate_process_overrides([OsString::from("PGPASSFILE")]).is_err());
    assert!(validate_process_overrides([OsString::from("LOG_SENSITIVE_BODIES")]).is_err());
}

#[test]
fn validates_file_paths_and_distinctness() {
    assert!(validate_file_path("").is_err());
    assert!(validate_file_path("   ").is_err());
    assert!(validate_file_path("bad\0path.txt").is_err());
    assert!(validate_file_path("/").is_err());
    assert!(validate_file_path(".").is_err());
    assert!(validate_file_path("used_sfs_uuids.txt").is_ok());

    assert_eq!(
        derive_processed_file_path(Path::new("message_ids.txt")),
        PathBuf::from("message_ids.processed")
    );
    assert_eq!(
        derive_processed_file_path(Path::new("already.processed")),
        PathBuf::from("already.processed.processed")
    );

    assert!(
        validate_distinct_paths(
            Path::new("message_ids.txt"),
            Path::new("./message_ids.txt"),
            Path::new("message_ids.processed"),
        )
        .is_err()
    );
    assert!(
        validate_distinct_paths(
            Path::new("message_ids.txt"),
            Path::new("./message_ids.processed"),
            Path::new("message_ids.processed"),
        )
        .is_err()
    );
    assert!(
        validate_distinct_paths(
            Path::new("message_ids.txt"),
            Path::new("used_sfs_uuids.txt"),
            Path::new("message_ids.processed"),
        )
        .is_ok()
    );
}

#[test]
fn extracts_and_deduplicates_sfs_uuids_with_strict_host_and_uuid_boundaries() {
    let prod_domain = validate_sfs_domain(Environment::Production, "static-file-service.macro.com")
        .expect("prod");
    let extractor = SfsUuidExtractor::new(&prod_domain).expect("compile extractor");

    let u1 = Uuid::parse_str("4e369509-666f-4d00-a321-4a7f0faa1304").expect("u1");
    let u2 = Uuid::parse_str("12345678-1234-1234-1234-123456789abc").expect("u2");

    let html = format!(
        r#"
        <img src="https://static-file-service.macro.com/file/{u1}">
        <img src="https://static-file-service.macro.com/file/{u1}?size=thumb">
        <a href="HTTPS://STATIC-FILE-SERVICE.MACRO.COM:443/file/{u2}#section">link</a>
        <img src="https://static-file-service.macro.com.evil.example/file/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa">
        <img src="https://static-file-service-dev.macro.com/file/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb">
        <img src="https://static-file-service.macro.com/file/cccccccc-cccc-cccc-cccc-ccccccccccccdeadbeef">
        <img src="https://other-domain.example/file/dddddddd-dddd-dddd-dddd-dddddddddddd">
        "#
    );

    let extracted = extractor.extract(&html);
    assert_eq!(extracted.len(), 2);
    assert!(extracted.contains(&u1));
    assert!(extracted.contains(&u2));

    let local_domain = default_sfs_domain_for_environment(Environment::Local).expect("local");
    let local_extractor = SfsUuidExtractor::new(&local_domain).expect("compile local extractor");
    let local_html = format!(
        r#"<img src="http://localhost:8100/file/{u1}"><img src="http://localhost:9999/file/{u2}">"#
    );
    let local_extracted = local_extractor.extract(&local_html);
    assert_eq!(local_extracted.len(), 1);
    assert!(local_extracted.contains(&u1));
}

struct FakeDbStore {
    all_ids: Vec<Uuid>,
    bodies: HashMap<Uuid, Option<String>>,
    fail_on_batch_containing: Option<Uuid>,
    fetch_all_calls: Mutex<usize>,
}

impl MessageScanStore for FakeDbStore {
    async fn fetch_all_message_ids(&self) -> Result<Vec<Uuid>, Report> {
        *self.fetch_all_calls.lock().expect("lock fetch_all") += 1;
        Ok(self.all_ids.clone())
    }

    async fn fetch_message_bodies_batch(
        &self,
        message_ids: &[Uuid],
    ) -> Result<Vec<MessageBody>, Report> {
        if let Some(fail_id) = self.fail_on_batch_containing
            && message_ids.contains(&fail_id)
        {
            return Err(report!("simulated batch fetch failure"));
        }

        Ok(message_ids
            .iter()
            .filter_map(|id| {
                self.bodies.get(id).map(|body| MessageBody {
                    id: *id,
                    body_html_sanitized: body.clone(),
                })
            })
            .collect())
    }
}

#[derive(Default)]
struct FakeArtifactState {
    cached_message_ids: Option<Vec<Uuid>>,
    used_uuids: Vec<Uuid>,
    processed_ids: Vec<Uuid>,
    reset_calls: usize,
}

struct FakeArtifactStore {
    state: Mutex<FakeArtifactState>,
}

impl FakeArtifactStore {
    fn new(state: FakeArtifactState) -> Self {
        Self {
            state: Mutex::new(state),
        }
    }
}

impl ScanArtifactStore for FakeArtifactStore {
    async fn load_cached_message_ids(&self) -> Result<Option<Vec<Uuid>>, Report> {
        Ok(self.state.lock().expect("lock").cached_message_ids.clone())
    }

    async fn save_message_ids(&self, ids: &[Uuid]) -> Result<(), Report> {
        self.state.lock().expect("lock").cached_message_ids = Some(ids.to_vec());
        Ok(())
    }

    async fn load_existing_used_uuids(&self) -> Result<HashSet<Uuid>, Report> {
        Ok(self
            .state
            .lock()
            .expect("lock")
            .used_uuids
            .iter()
            .copied()
            .collect())
    }

    async fn load_processed_message_ids(&self) -> Result<HashSet<Uuid>, Report> {
        Ok(self
            .state
            .lock()
            .expect("lock")
            .processed_ids
            .iter()
            .copied()
            .collect())
    }

    async fn reset_outputs_for_overwrite(&self) -> Result<(), Report> {
        let mut guard = self.state.lock().expect("lock");
        guard.reset_calls += 1;
        guard.used_uuids.clear();
        guard.processed_ids.clear();
        Ok(())
    }

    async fn append_used_uuids(&self, uuids: &[Uuid]) -> Result<(), Report> {
        self.state
            .lock()
            .expect("lock")
            .used_uuids
            .extend_from_slice(uuids);
        Ok(())
    }

    async fn append_processed_message_ids(&self, ids: &[Uuid]) -> Result<(), Report> {
        self.state
            .lock()
            .expect("lock")
            .processed_ids
            .extend_from_slice(ids);
        Ok(())
    }
}

fn sample_request(overwrite: bool, replacing_existing_output: bool) -> FindUsedSfsRequest {
    FindUsedSfsRequest {
        environment: Environment::Local,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        sfs_domain: default_sfs_domain_for_environment(Environment::Local).expect("local domain"),
        message_ids_file: PathBuf::from("message_ids.txt"),
        used_uuids_file: PathBuf::from("used_sfs_uuids.txt"),
        processed_file: PathBuf::from("message_ids.processed"),
        fetch_batch_size: FetchBatchSize::try_new(2).expect("fetch batch size"),
        progress_batch_size: ProgressBatchSize::try_new(2).expect("progress batch size"),
        prefetch_batches: PrefetchBatches::try_new(2).expect("prefetch batches"),
        overwrite,
        replacing_existing_output,
    }
}

#[tokio::test]
async fn scans_fetches_deduplicates_and_checkpoints_in_batches() {
    let m1 = Uuid::now_v7();
    let m2 = Uuid::now_v7();
    let m3 = Uuid::now_v7();
    let sfs1 = Uuid::parse_str("4e369509-666f-4d00-a321-4a7f0faa1304").expect("sfs1");
    let sfs2 = Uuid::parse_str("12345678-1234-1234-1234-123456789abc").expect("sfs2");

    let db = FakeDbStore {
        all_ids: vec![m1, m2, m3],
        bodies: HashMap::from([
            (
                m1,
                Some(format!(r#"<img src="http://localhost:8100/file/{sfs1}">"#)),
            ),
            (m2, None),
            (
                m3,
                Some(format!(
                    r#"<img src="http://localhost:8100/file/{sfs1}"><img src="http://localhost:8100/file/{sfs2}">"#
                )),
            ),
        ]),
        fail_on_batch_containing: None,
        fetch_all_calls: Mutex::new(0),
    };
    let artifacts = FakeArtifactStore::new(FakeArtifactState::default());

    let mut progress_events = Vec::new();
    let report = run_find_used_sfs(&db, &artifacts, sample_request(false, false), |progress| {
        progress_events.push(progress);
    })
    .await
    .expect("scan succeeds");

    assert!(!report.message_ids_from_cache);
    assert_eq!(report.total_message_ids, 3);
    assert_eq!(report.previously_processed, 0);
    assert_eq!(report.messages_processed, 3);
    assert_eq!(report.new_uuids_found, 2);
    assert_eq!(report.total_unique_uuids, 2);
    assert_eq!(progress_events.len(), 2);

    let state = artifacts.state.lock().expect("lock");
    assert_eq!(state.cached_message_ids.as_deref(), Some(&[m1, m2, m3][..]));
    assert_eq!(state.processed_ids, vec![m1, m2, m3]);
    let found: HashSet<Uuid> = state.used_uuids.iter().copied().collect();
    assert_eq!(found, HashSet::from([sfs1, sfs2]));
    assert_eq!(state.used_uuids.len(), 2);
}

#[tokio::test]
async fn resumes_from_cache_and_checkpoint_and_overwrite_resets_cleanly() {
    let m1 = Uuid::now_v7();
    let m2 = Uuid::now_v7();
    let sfs1 = Uuid::parse_str("4e369509-666f-4d00-a321-4a7f0faa1304").expect("sfs1");
    let sfs2 = Uuid::parse_str("12345678-1234-1234-1234-123456789abc").expect("sfs2");

    let db = FakeDbStore {
        all_ids: vec![m1, m2],
        bodies: HashMap::from([
            (
                m1,
                Some(format!(r#"<img src="http://localhost:8100/file/{sfs1}">"#)),
            ),
            (
                m2,
                Some(format!(r#"<img src="http://localhost:8100/file/{sfs2}">"#)),
            ),
        ]),
        fail_on_batch_containing: None,
        fetch_all_calls: Mutex::new(0),
    };

    // Resume skips m1 and keeps existing sfs1.
    let resume_artifacts = FakeArtifactStore::new(FakeArtifactState {
        cached_message_ids: Some(vec![m1, m2]),
        used_uuids: vec![sfs1],
        processed_ids: vec![m1],
        reset_calls: 0,
    });
    let resume_report =
        run_find_used_sfs(&db, &resume_artifacts, sample_request(false, false), |_| {})
            .await
            .expect("resume succeeds");
    assert!(resume_report.message_ids_from_cache);
    assert_eq!(*db.fetch_all_calls.lock().expect("lock"), 0);
    assert_eq!(resume_report.previously_processed, 1);
    assert_eq!(resume_report.messages_processed, 1);
    assert_eq!(resume_report.existing_uuids_loaded, 1);
    assert_eq!(resume_report.new_uuids_found, 1);
    assert_eq!(resume_report.total_unique_uuids, 2);

    // Overwrite resets existing outputs and rescans both m1 and m2.
    let overwrite_artifacts = FakeArtifactStore::new(FakeArtifactState {
        cached_message_ids: Some(vec![m1, m2]),
        used_uuids: vec![sfs1],
        processed_ids: vec![m1],
        reset_calls: 0,
    });
    let overwrite_report = run_find_used_sfs(
        &db,
        &overwrite_artifacts,
        sample_request(true, true),
        |_| {},
    )
    .await
    .expect("overwrite succeeds");
    assert_eq!(
        overwrite_artifacts.state.lock().expect("lock").reset_calls,
        1
    );
    assert_eq!(overwrite_report.previously_processed, 0);
    assert_eq!(overwrite_report.messages_processed, 2);
    assert_eq!(overwrite_report.new_uuids_found, 2);
    assert_eq!(overwrite_report.total_unique_uuids, 2);
}

#[tokio::test]
async fn batch_fetch_failure_returns_error_instead_of_silently_continuing() {
    let m1 = Uuid::now_v7();
    let m2 = Uuid::now_v7();
    let m3 = Uuid::now_v7();

    let db = FakeDbStore {
        all_ids: vec![m1, m2, m3],
        bodies: HashMap::from([(m1, None), (m2, None), (m3, None)]),
        fail_on_batch_containing: Some(m3),
        fetch_all_calls: Mutex::new(0),
    };
    let artifacts = FakeArtifactStore::new(FakeArtifactState::default());

    let result = run_find_used_sfs(&db, &artifacts, sample_request(false, false), |_| {}).await;
    assert!(result.is_err());

    // First batch completed before the failing batch and was checkpointed.
    assert_eq!(
        artifacts.state.lock().expect("lock").processed_ids,
        vec![m1, m2]
    );
}
