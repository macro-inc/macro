use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use macro_env::Environment;
use rootcause::Report;
use uuid::Uuid;

use super::*;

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
            format!("postgres://u:{secret}@0x7f000001:5432/macrodb?sslmode=require"),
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
fn validates_file_paths_distinctness_and_extraction_concurrency() {
    assert!(validate_file_path("").is_err());
    assert!(validate_file_path("   ").is_err());
    assert!(validate_file_path("bad\0path.txt").is_err());
    assert!(validate_file_path("/").is_err());
    assert!(validate_file_path(".").is_err());
    assert!(validate_file_path("all_sfs_mappings.txt").is_ok());

    assert!(
        validate_distinct_paths(
            Path::new("used_sfs_uuids.txt"),
            Path::new("./used_sfs_uuids.txt"),
            Path::new("unused_sfs_uuids.txt"),
        )
        .is_err()
    );
    assert!(
        validate_distinct_paths(
            Path::new("used_sfs_uuids.txt"),
            Path::new("all_sfs_mappings.txt"),
            Path::new("./used_sfs_uuids.txt"),
        )
        .is_err()
    );
    assert!(
        validate_distinct_paths(
            Path::new("used_sfs_uuids.txt"),
            Path::new("all_sfs_mappings.txt"),
            Path::new("./all_sfs_mappings.txt"),
        )
        .is_err()
    );
    assert!(
        validate_distinct_paths(
            Path::new("used_sfs_uuids.txt"),
            Path::new("all_sfs_mappings.txt"),
            Path::new("unused_sfs_uuids.txt"),
        )
        .is_ok()
    );

    assert_eq!(
        resolve_extraction_concurrency(None, None)
            .expect("default concurrency")
            .get(),
        100
    );
    assert_eq!(
        resolve_extraction_concurrency(None, Some("250"))
            .expect("env concurrency")
            .get(),
        250
    );
    assert!(resolve_extraction_concurrency(None, Some("0")).is_err());
    assert!(resolve_extraction_concurrency(None, Some("1001")).is_err());
    assert!(resolve_extraction_concurrency(None, Some("not-a-num")).is_err());
}

#[test]
fn extracts_and_validates_mapping_uuids_strictly() {
    let extractor = MappingUuidExtractor::new().expect("compile extractor");
    let expected =
        Uuid::parse_str("bc698c53-5a61-45f9-ac88-212e22cf8a33").expect("valid test uuid");

    for url in [
        "https://static-file-service-dev.macro.com/file/bc698c53-5a61-45f9-ac88-212e22cf8a33",
        "https://other-domain.com/assets/bc698c53-5a61-45f9-ac88-212e22cf8a33",
        "http://localhost:8100/file/BC698C53-5A61-45F9-AC88-212E22CF8A33?download=1",
        "https://static-file-service.macro.com/file/bc698c53-5a61-45f9-ac88-212e22cf8a33#frag",
    ] {
        assert_eq!(
            extractor.extract(url).expect("extract valid url"),
            expected,
            "url={url}"
        );
    }

    for invalid in [
        "",
        "short",
        "bc698c53-5a61-45f9-ac88-212e22cf8a33",
        "https://static-file-service.macro.com/file/not-a-uuid",
        "https://static-file-service.macro.com/file/bc698c53-5a61-45f9-ac88-212e22cf8a33deadbeef",
        "ftp://static-file-service.macro.com/file/bc698c53-5a61-45f9-ac88-212e22cf8a33",
    ] {
        assert!(
            extractor.extract(invalid).is_err(),
            "should reject {invalid:?}"
        );
    }
}

#[test]
fn computes_unused_uuids_in_deterministic_sorted_order() {
    let u1 = Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("u1");
    let u2 = Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("u2");
    let u3 = Uuid::parse_str("33333333-3333-4333-8333-333333333333").expect("u3");
    let u4 = Uuid::parse_str("44444444-4444-4444-8444-444444444444").expect("u4");

    let all = BTreeSet::from([u4, u1, u3, u2]);
    let used = HashSet::from([u2]);

    assert_eq!(compute_unused_uuids(&all, &used), vec![u1, u3, u4]);
}

struct FakeCatalogStore {
    destinations: Vec<String>,
    fetch_calls: Mutex<usize>,
}

impl MappingCatalogStore for FakeCatalogStore {
    async fn fetch_all_mapping_destinations(&self) -> Result<Vec<String>, Report> {
        *self.fetch_calls.lock().expect("lock fetch_calls") += 1;
        Ok(self.destinations.clone())
    }
}

#[derive(Default)]
struct FakeArtifactState {
    used_uuids: HashSet<Uuid>,
    cached_mappings: Option<BTreeSet<Uuid>>,
    saved_mappings: Option<Vec<Uuid>>,
    written_unused: Option<(Vec<Uuid>, bool)>,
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

impl UnusedArtifactStore for FakeArtifactStore {
    async fn load_used_uuids(&self) -> Result<HashSet<Uuid>, Report> {
        Ok(self.state.lock().expect("lock").used_uuids.clone())
    }

    async fn load_cached_mapping_uuids(&self) -> Result<Option<BTreeSet<Uuid>>, Report> {
        Ok(self.state.lock().expect("lock").cached_mappings.clone())
    }

    async fn save_mapping_uuids(&self, uuids: &[Uuid]) -> Result<(), Report> {
        self.state.lock().expect("lock").saved_mappings = Some(uuids.to_vec());
        Ok(())
    }

    async fn write_unused_uuids(&self, uuids: &[Uuid], overwrite: bool) -> Result<(), Report> {
        self.state.lock().expect("lock").written_unused = Some((uuids.to_vec(), overwrite));
        Ok(())
    }
}

fn sample_request(overwrite: bool) -> FindUnusedSfsRequest {
    FindUnusedSfsRequest {
        environment: Environment::Local,
        database: Some("127.0.0.1:5432/macrodb".to_owned()),
        used_uuids_file: PathBuf::from("used_sfs_uuids.txt"),
        all_mappings_file: PathBuf::from("all_sfs_mappings.txt"),
        unused_uuids_file: PathBuf::from("unused_sfs_uuids.txt"),
        extraction_concurrency: ExtractionConcurrency::DEFAULT,
        overwrite,
        replacing_existing_output: false,
    }
}

#[tokio::test]
async fn fetches_mappings_caches_deduplicated_sorted_uuids_and_writes_unused() {
    let u1 = Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("u1");
    let u2 = Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("u2");
    let u3 = Uuid::parse_str("33333333-3333-4333-8333-333333333333").expect("u3");

    let catalog = FakeCatalogStore {
        destinations: vec![
            format!("http://localhost:8100/file/{u3}"),
            format!("http://localhost:8100/file/{u1}"),
            format!("http://localhost:8100/file/{u2}"),
            format!("http://localhost:8100/file/{u1}"),
        ],
        fetch_calls: Mutex::new(0),
    };
    let artifacts = FakeArtifactStore::new(FakeArtifactState {
        used_uuids: HashSet::from([u2]),
        ..Default::default()
    });

    let report = run_find_unused_sfs(&catalog, &artifacts, sample_request(false))
        .await
        .expect("workflow succeeds");

    assert!(!report.cache_reused);
    assert_eq!(*catalog.fetch_calls.lock().expect("lock"), 1);
    assert_eq!(report.total_used_uuids, 1);
    assert_eq!(report.total_mapping_uuids, 3);
    assert_eq!(report.unused_uuids, 2);

    let state = artifacts.state.lock().expect("lock");
    assert_eq!(state.saved_mappings.as_deref(), Some(&[u1, u2, u3][..]));
    assert_eq!(state.written_unused, Some((vec![u1, u3], false)));
}

#[tokio::test]
async fn reuses_cached_mappings_without_querying_database() {
    let u1 = Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("u1");
    let u2 = Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("u2");

    let catalog = FakeCatalogStore {
        destinations: vec!["invalid-never-fetched".to_owned()],
        fetch_calls: Mutex::new(0),
    };
    let artifacts = FakeArtifactStore::new(FakeArtifactState {
        used_uuids: HashSet::from([u1]),
        cached_mappings: Some(BTreeSet::from([u2, u1])),
        ..Default::default()
    });

    let report = run_find_unused_sfs(&catalog, &artifacts, sample_request(true))
        .await
        .expect("cached workflow succeeds");

    assert!(report.cache_reused);
    assert_eq!(*catalog.fetch_calls.lock().expect("lock"), 0);
    assert_eq!(report.total_used_uuids, 1);
    assert_eq!(report.total_mapping_uuids, 2);
    assert_eq!(report.unused_uuids, 1);
    assert_eq!(report.unused_percentage, Some(50.0));

    let state = artifacts.state.lock().expect("lock");
    assert!(state.saved_mappings.is_none());
    assert_eq!(state.written_unused, Some((vec![u2], true)));
}

#[tokio::test]
async fn fails_cleanly_on_malformed_mapping_destination_without_writing_outputs() {
    let catalog = FakeCatalogStore {
        destinations: vec!["https://static-file-service.macro.com/file/not-a-uuid".to_owned()],
        fetch_calls: Mutex::new(0),
    };
    let artifacts = FakeArtifactStore::new(FakeArtifactState::default());

    let err = run_find_unused_sfs(&catalog, &artifacts, sample_request(false))
        .await
        .expect_err("malformed destination must fail");
    assert!(err.to_string().contains("row 1"), "{err}");
    assert!(!err.to_string().contains("not-a-uuid"), "{err}");

    let state = artifacts.state.lock().expect("lock");
    assert!(state.saved_mappings.is_none());
    assert!(state.written_unused.is_none());
}
