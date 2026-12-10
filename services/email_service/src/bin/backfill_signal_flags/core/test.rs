use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::sync::{Arc, Mutex};

use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use tracing_subscriber::{EnvFilter, fmt::MakeWriter};
use uuid::Uuid;

use super::*;

fn sample_user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid macro user id")
}

#[derive(Default)]
struct FakeSignalStore {
    all_users: Vec<MacroUserIdStr<'static>>,
    links_by_user: HashMap<MacroUserIdStr<'static>, Vec<Uuid>>,
    mismatched_by_link: HashMap<Uuid, u64>,
    set_true_by_link: HashMap<Uuid, u64>,
    recompute_by_link: HashMap<Uuid, FullRecomputeResult>,
    fail_list_all: Option<&'static str>,
    fail_user_links: HashMap<MacroUserIdStr<'static>, &'static str>,
    fail_link: HashMap<Uuid, &'static str>,
    verify_calls: Mutex<Vec<Uuid>>,
    set_true_calls: Mutex<Vec<Uuid>>,
    recompute_calls: Mutex<Vec<Uuid>>,
}

impl FakeSignalStore {
    fn verify_call_count(&self) -> usize {
        self.verify_calls.lock().expect("lock verify_calls").len()
    }

    fn set_true_call_count(&self) -> usize {
        self.set_true_calls
            .lock()
            .expect("lock set_true_calls")
            .len()
    }

    fn recompute_call_count(&self) -> usize {
        self.recompute_calls
            .lock()
            .expect("lock recompute_calls")
            .len()
    }
}

impl SignalBackfillStore for FakeSignalStore {
    async fn list_all_macro_ids(&self) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        if let Some(msg) = self.fail_list_all {
            return Err(report!("{msg}"));
        }
        Ok(self.all_users.clone())
    }

    async fn list_links_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("valid id");
        if let Some(msg) = self.fail_user_links.get(&owned) {
            return Err(report!("{msg}"));
        }
        Ok(self.links_by_user.get(&owned).cloned().unwrap_or_default())
    }

    async fn verify_link(&self, link_id: Uuid) -> Result<u64, Report> {
        self.verify_calls
            .lock()
            .expect("lock verify_calls")
            .push(link_id);
        if let Some(msg) = self.fail_link.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.mismatched_by_link.get(&link_id).copied().unwrap_or(0))
    }

    async fn set_true_only_link(&self, link_id: Uuid) -> Result<u64, Report> {
        self.set_true_calls
            .lock()
            .expect("lock set_true_calls")
            .push(link_id);
        if let Some(msg) = self.fail_link.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.set_true_by_link.get(&link_id).copied().unwrap_or(0))
    }

    async fn full_recompute_link(&self, link_id: Uuid) -> Result<FullRecomputeResult, Report> {
        self.recompute_calls
            .lock()
            .expect("lock recompute_calls")
            .push(link_id);
        if let Some(msg) = self.fail_link.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self
            .recompute_by_link
            .get(&link_id)
            .copied()
            .unwrap_or_default())
    }
}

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
fn ambient_environment_validation_enforces_exact_agreement() {
    assert!(validate_ambient_environment(Environment::Local, None).is_ok());
    assert!(validate_ambient_environment(Environment::Local, Some("local")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Production, Some("prod")).is_ok());

    assert!(matches!(
        validate_ambient_environment(Environment::Develop, Some("prod")),
        Err(TargetRefusal::EnvironmentDisagrees { .. })
    ));
    assert!(matches!(
        validate_ambient_environment(Environment::Local, Some("dev")),
        Err(TargetRefusal::EnvironmentDisagrees { .. })
    ));
    assert!(matches!(
        validate_ambient_environment(Environment::Production, Some("staging")),
        Err(TargetRefusal::InvalidAmbientEnvironment { .. })
    ));
}

#[test]
fn process_override_guard_refuses_pg_and_sensitive_logging() {
    assert!(
        validate_process_overrides([OsString::from("RUST_LOG"), OsString::from("HOME")]).is_ok()
    );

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
        "PG_FUTURE_VAR",
        "LOG_SENSITIVE_BODIES",
    ] {
        assert!(matches!(
            validate_process_overrides([OsString::from(key)]),
            Err(TargetRefusal::AmbientOverride { ref name }) if name == key
        ));
    }
}

#[test]
fn concurrency_validation_enforces_bounds_and_cli_precedence() {
    assert_eq!(parse_concurrency("1").expect("min").get(), 1);
    assert_eq!(parse_concurrency("50").expect("max").get(), MAX_CONCURRENCY);
    assert!(parse_concurrency("0").is_err());
    assert!(parse_concurrency("51").is_err());
    assert!(parse_concurrency("-1").is_err());
    assert!(parse_concurrency("abc").is_err());

    let cli_four = parse_concurrency("4").expect("four");
    assert_eq!(
        resolve_concurrency(Some(cli_four), Some("invalid")).expect("cli wins"),
        cli_four
    );
    assert_eq!(
        resolve_concurrency(None, None).expect("default"),
        Concurrency::ONE
    );
    assert_eq!(
        resolve_concurrency(None, Some(" 25 "))
            .expect("env fallback")
            .get(),
        25
    );
    assert_eq!(
        resolve_concurrency(None, Some("0")),
        Err(ConfigError::InvalidConcurrencyEnv)
    );
    assert_eq!(
        resolve_concurrency(None, Some("51")),
        Err(ConfigError::InvalidConcurrencyEnv)
    );
}

#[test]
fn user_selection_preserves_order_and_enforces_execute_guard() {
    let first = sample_user("alice@example.com");
    let second = sample_user("bob@example.com");

    // Bare execute (SetTrueOnly or FullRecompute) refuses so an operator cannot mutate every user by accident.
    for write_mode in [BackfillMode::SetTrueOnly, BackfillMode::FullRecompute] {
        assert!(matches!(
            resolve_user_selection(&[], false, None, write_mode),
            Err(UserSelectionError::Refusal(
                TargetRefusal::ExecuteRequiresUserSelection
            ))
        ));
    }

    // Dry run (Verify) without macro IDs defaults to scanning all users.
    assert_eq!(
        resolve_user_selection(&[], false, None, BackfillMode::Verify).expect("dry-run all"),
        UserSelection::All
    );

    // Explicit --all-users is allowed for execute.
    assert_eq!(
        resolve_user_selection(&[], true, None, BackfillMode::SetTrueOnly).expect("cli all-users"),
        UserSelection::All
    );
    assert_eq!(
        resolve_user_selection(&[], true, None, BackfillMode::FullRecompute)
            .expect("cli all-users full-recompute"),
        UserSelection::All
    );

    // Named macro IDs preserve exact order and deduplicate repeats.
    assert_eq!(
        resolve_user_selection(
            &[second.clone(), first.clone(), second.clone()],
            false,
            None,
            BackfillMode::SetTrueOnly
        )
        .expect("cli ids"),
        UserSelection::Ids(vec![second.clone(), first.clone()])
    );

    // Env MACRO_IDS fallback preserves order and deduplicates.
    let env_list = format!(
        " {} , {} , {} ",
        second.as_ref(),
        first.as_ref(),
        second.as_ref()
    );
    assert_eq!(
        resolve_user_selection(&[], false, Some(&env_list), BackfillMode::SetTrueOnly)
            .expect("env ids"),
        UserSelection::Ids(vec![second.clone(), first.clone()])
    );

    // Malformed env MACRO_IDS fails with typed ConfigError without echoing raw input.
    let bad_env = resolve_user_selection(
        &[],
        false,
        Some("macro|alice@example.com,secret-bad@example.com"),
        BackfillMode::Verify,
    )
    .expect_err("invalid second macro id");
    match bad_env {
        UserSelectionError::Config(err) => {
            assert_eq!(err, ConfigError::InvalidMacroIdInEnv { position: 2 });
            assert!(!err.to_string().contains("secret-bad@example.com"));
        }
        UserSelectionError::Refusal(other) => panic!("expected config error, got refusal: {other}"),
    }

    let empty_env = resolve_user_selection(&[], false, Some(""), BackfillMode::Verify)
        .expect_err("empty MACRO_IDS");
    assert!(matches!(
        empty_env,
        UserSelectionError::Config(ConfigError::InvalidMacroIdInEnv { position: 1 })
    ));

    // CLI flags override env fallbacks.
    assert_eq!(
        resolve_user_selection(
            std::slice::from_ref(&first),
            false,
            Some("bad"),
            BackfillMode::SetTrueOnly
        )
        .expect("cli macro-id wins"),
        UserSelection::Ids(vec![first])
    );
    assert_eq!(
        resolve_user_selection(&[], true, Some("bad"), BackfillMode::SetTrueOnly)
            .expect("cli all-users wins"),
        UserSelection::All
    );
}

#[test]
fn parse_postgres_url_validates_local_loopback_and_redacts_secrets() {
    let secret = "super-secret-pg-password";
    let target = parse_postgres_url(
        Environment::Local,
        &format!("postgres://localuser:{secret}@127.0.0.1:5433/macrodb?sslmode=disable"),
    )
    .expect("valid local postgres url");

    assert_eq!(target.host(), "127.0.0.1");
    assert_eq!(target.port(), 5433);
    assert_eq!(target.database(), "macrodb");
    assert_eq!(target.username(), Some("localuser"));
    assert_eq!(target.password(), Some(secret));
    assert_eq!(target.ssl_mode(), SslMode::Disable);
    assert_eq!(target.sanitized_display(), "127.0.0.1:5433/macrodb");

    let debug = format!("{target:?}");
    assert!(!debug.contains(secret));
    assert!(!debug.contains("localuser"));

    let ipv6 = parse_postgres_url(Environment::Local, "postgresql://[::1]/macrodb")
        .expect("ipv6 loopback");
    assert_eq!(ipv6.sanitized_display(), "[::1]:5432/macrodb");
    assert_eq!(ipv6.ssl_mode(), SslMode::Prefer);

    for bad in [
        "postgres://user:pw@db.dev.example.com:5432/macrodb",
        "postgres://user:pw@127.0.0.1:5432/macrodb?host=evil.example.com",
        "postgres://user:pw@127.0.0.1:5432/macrodb?sslmode=disable&sslmode=require",
        "postgres://user:pw@127.0.0.1:5432/macrodb?",
        "postgres://user:pw@127.0.0.1:5432/macrodb#frag",
        "postgres://user:pw@127.0.0.1:0/macrodb",
        "postgres://user:pw@127.0.0.1:5432/",
        "postgres://user:pw@127.0.0.1:5432/macrodb\n",
        "http://127.0.0.1:5432/macrodb",
    ] {
        let err = parse_postgres_url(Environment::Local, bad).expect_err(bad);
        let msg = err.to_string();
        assert!(!msg.contains("pw"), "leaked password for {bad}: {msg}");
    }
}

#[test]
fn parse_postgres_url_blocks_loopback_subdomain_localhost_shorthand_ipv4_and_cross_env() {
    let dev = parse_postgres_url(
        Environment::Develop,
        "postgres://admin:secret@macro-db-dev.abc123.example.com:5432/macrodb",
    )
    .expect("valid dev rds url");
    assert_eq!(dev.ssl_mode(), SslMode::Require);
    assert_eq!(
        dev.sanitized_display(),
        "macro-db-dev.abc123.example.com:5432/macrodb"
    );

    let prod = parse_postgres_url(
        Environment::Production,
        "postgresql://admin:secret@macro-db-prod.xyz789.example.com:5432/macrodb?sslmode=verify-full",
    )
    .expect("valid prod rds url");
    assert_eq!(prod.ssl_mode(), SslMode::VerifyFull);

    let canonical_remote_ip = parse_postgres_url(
        Environment::Production,
        "postgres://admin:secret@10.20.30.40:5432/macrodb?sslmode=verify-ca",
    )
    .expect("canonical non-loopback ipv4 allowed");
    assert_eq!(canonical_remote_ip.host(), "10.20.30.40");

    for (env, bad) in [
        (
            Environment::Develop,
            "postgres://u:s@127.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@localhost.:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@[::1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@[::ffff:127.0.0.1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@db.localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@a.b.LOCALHOST.:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://db.localhost.localdomain:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@127.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@127.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@2130706433:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@0x7f000001:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@0x7f.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@0177.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@0:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:s@0.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:s@macro-db-prod.abc.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://u:s@db.prod.example.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://u:s@macro-db-dev.abc.example.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://u:s@db.dev.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://u:s@db.dev.example.com:5432/macrodb?sslmode=disable",
        ),
        (
            Environment::Production,
            "postgres://u:s@db.prod.example.com:5432/macrodb?sslmode=prefer",
        ),
        (
            Environment::Production,
            "postgres://u:s@db.prod.example.com:5432/macrodb?options=-c%20foo=bar",
        ),
    ] {
        assert!(
            parse_postgres_url(env, bad).is_err(),
            "expected refusal for {env}: {bad}"
        );
    }
}

#[tokio::test]
async fn verify_mode_reads_only_and_honors_fail_on_stale() {
    let alice = sample_user("alice@example.com");
    let bob = sample_user("bob@example.com");
    let link_a1 = Uuid::now_v7();
    let link_a2 = Uuid::now_v7();

    let mut store = FakeSignalStore {
        all_users: vec![alice.clone(), bob.clone()],
        ..FakeSignalStore::default()
    };
    store
        .links_by_user
        .insert(alice.clone(), vec![link_a1, link_a2]);
    store.links_by_user.insert(bob.clone(), Vec::new());
    store.mismatched_by_link.insert(link_a1, 3);
    store.mismatched_by_link.insert(link_a2, 2);

    let default_verify = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Verify,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: parse_concurrency("2").expect("two"),
            fail_on_stale: false,
        },
        UserSelection::All,
    )
    .await
    .expect("default verify");

    assert_eq!(default_verify.outcome(), Outcome::Success);
    assert_eq!(default_verify.total_users, 2);
    assert_eq!(default_verify.succeeded_users, 2);
    assert_eq!(default_verify.users_without_links, 1);
    assert_eq!(default_verify.failed_users, 0);
    assert_eq!(default_verify.total_links, 2);
    assert_eq!(default_verify.total_mismatched_threads, 5);
    assert_eq!(default_verify.total_cleared_threads, 0);
    assert_eq!(default_verify.total_flagged_threads, 0);
    assert_eq!(default_verify.results[0].status, UserStatus::Ok);
    assert_eq!(default_verify.results[1].status, UserStatus::NoLinks);
    assert_eq!(store.verify_call_count(), 2);
    assert_eq!(store.set_true_call_count(), 0);
    assert_eq!(store.recompute_call_count(), 0);

    let fail_on_stale = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Verify,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: true,
        },
        UserSelection::All,
    )
    .await
    .expect("fail-on-stale verify");

    assert_eq!(fail_on_stale.outcome(), Outcome::DiscrepanciesFound);
    assert_eq!(fail_on_stale.total_mismatched_threads, 5);
    assert_eq!(store.set_true_call_count(), 0);
    assert_eq!(store.recompute_call_count(), 0);

    store.mismatched_by_link.insert(link_a1, 0);
    store.mismatched_by_link.insert(link_a2, 0);
    let clean_verify = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Verify,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: true,
        },
        UserSelection::All,
    )
    .await
    .expect("clean verify");
    assert_eq!(clean_verify.outcome(), Outcome::Success);
    assert_eq!(clean_verify.total_mismatched_threads, 0);
}

#[tokio::test]
async fn set_true_only_and_full_recompute_dispatch_exact_modes() {
    let alice = sample_user("alice@example.com");
    let link_id = Uuid::now_v7();

    let mut store = FakeSignalStore::default();
    store.links_by_user.insert(alice.clone(), vec![link_id]);
    store.set_true_by_link.insert(link_id, 7);
    store.recompute_by_link.insert(
        link_id,
        FullRecomputeResult {
            cleared_threads: 10,
            flagged_threads: 8,
        },
    );

    let set_true_report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Develop,
            mode: BackfillMode::SetTrueOnly,
            database: "macro-db-dev.example.com:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        UserSelection::Ids(vec![alice.clone()]),
    )
    .await
    .expect("set-true-only");

    assert_eq!(set_true_report.outcome(), Outcome::Success);
    assert_eq!(set_true_report.total_flagged_threads, 7);
    assert_eq!(set_true_report.total_cleared_threads, 0);
    assert_eq!(set_true_report.total_mismatched_threads, 0);
    assert_eq!(store.set_true_call_count(), 1);
    assert_eq!(store.recompute_call_count(), 0);
    assert_eq!(store.verify_call_count(), 0);

    let recompute_report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Develop,
            mode: BackfillMode::FullRecompute,
            database: "macro-db-dev.example.com:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        UserSelection::Ids(vec![alice]),
    )
    .await
    .expect("full-recompute");

    assert_eq!(recompute_report.outcome(), Outcome::Success);
    assert_eq!(recompute_report.total_cleared_threads, 10);
    assert_eq!(recompute_report.total_flagged_threads, 8);
    assert_eq!(recompute_report.total_mismatched_threads, 0);
    assert_eq!(store.recompute_call_count(), 1);
}

#[tokio::test]
async fn partial_failures_preserve_order_and_never_log_macro_ids() {
    let alice = sample_user("alice-private@example.com");
    let bob = sample_user("bob-private@example.com");
    let carol = sample_user("carol-private@example.com");
    let link_alice = Uuid::now_v7();
    let link_bob = Uuid::now_v7();

    let mut store = FakeSignalStore {
        all_users: vec![alice.clone(), bob.clone(), carol.clone()],
        ..FakeSignalStore::default()
    };
    store.links_by_user.insert(alice.clone(), vec![link_alice]);
    store.links_by_user.insert(bob.clone(), vec![link_bob]);
    store.set_true_by_link.insert(link_alice, 4);
    store
        .fail_link
        .insert(link_bob, "setting signal flags failed with database error");
    store
        .fail_user_links
        .insert(carol.clone(), "listing email links timed out");

    let buffer = SharedBuffer::default();
    let subscriber = crate::outbound::subscriber(EnvFilter::new("trace"), buffer.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    let report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::SetTrueOnly,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: parse_concurrency("3").expect("three"),
            fail_on_stale: false,
        },
        UserSelection::All,
    )
    .await
    .expect("partial failure run");

    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.total_users, 3);
    assert_eq!(report.succeeded_users, 1);
    assert_eq!(report.failed_users, 2);
    assert_eq!(report.total_flagged_threads, 4);
    assert_eq!(report.results[0].macro_id, alice);
    assert_eq!(report.results[0].status, UserStatus::Ok);
    assert_eq!(report.results[1].macro_id, bob);
    assert_eq!(report.results[1].status, UserStatus::Failed);
    assert_eq!(
        report.results[1].error.as_deref(),
        Some("setting signal flags failed with database error")
    );
    assert_eq!(report.results[2].macro_id, carol);
    assert_eq!(report.results[2].status, UserStatus::Failed);
    assert_eq!(
        report.results[2].error.as_deref(),
        Some("listing email links timed out")
    );

    let logs = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(logs.contains("signal flag backfill starting"), "{logs}");
    assert!(logs.contains("signal flag backfill finished"), "{logs}");
    assert!(!logs.contains("alice-private@example.com"), "{logs}");
    assert!(!logs.contains("bob-private@example.com"), "{logs}");
    assert!(!logs.contains("carol-private@example.com"), "{logs}");
}

#[tokio::test]
async fn list_all_macro_ids_error_bubbles_up() {
    let store = FakeSignalStore {
        fail_list_all: Some("listing macro IDs failed with database error"),
        ..FakeSignalStore::default()
    };

    let err = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Verify,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        UserSelection::All,
    )
    .await
    .expect_err("list_all error");

    assert!(
        err.format_current_context()
            .to_string()
            .contains("listing macro IDs")
    );
}
