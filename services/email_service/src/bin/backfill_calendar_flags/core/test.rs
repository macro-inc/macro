use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Mutex;

use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid macro user id")
}

#[derive(Default)]
struct FakeCalendarStore {
    all_users: Vec<MacroUserIdStr<'static>>,
    links_by_user: HashMap<MacroUserIdStr<'static>, Vec<Uuid>>,
    unflagged_by_link: Mutex<HashMap<Uuid, u64>>,
    fail_list_all: Option<&'static str>,
    fail_list_links: HashMap<MacroUserIdStr<'static>, &'static str>,
    fail_links: HashMap<Uuid, &'static str>,
    list_all_calls: Mutex<usize>,
    count_calls: Mutex<usize>,
    flag_calls: Mutex<usize>,
}

impl FakeCalendarStore {
    fn list_all_call_count(&self) -> usize {
        *self.list_all_calls.lock().expect("lock list_all_calls")
    }

    fn count_call_count(&self) -> usize {
        *self.count_calls.lock().expect("lock count_calls")
    }

    fn flag_call_count(&self) -> usize {
        *self.flag_calls.lock().expect("lock flag_calls")
    }
}

impl CalendarFlagBackfillStore for FakeCalendarStore {
    async fn list_all_macro_ids(&self) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        *self.list_all_calls.lock().expect("lock list_all_calls") += 1;
        if let Some(message) = self.fail_list_all {
            return Err(report!("{message}"));
        }
        Ok(self.all_users.clone())
    }

    async fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("owned macro id");
        if let Some(message) = self.fail_list_links.get(&owned) {
            return Err(report!("{message}"));
        }
        Ok(self.links_by_user.get(&owned).cloned().unwrap_or_default())
    }

    async fn count_unflagged_calendar_threads(&self, link_id: Uuid) -> Result<u64, Report> {
        *self.count_calls.lock().expect("lock count_calls") += 1;
        if let Some(message) = self.fail_links.get(&link_id) {
            return Err(report!("{message}"));
        }
        Ok(self
            .unflagged_by_link
            .lock()
            .expect("lock unflagged")
            .get(&link_id)
            .copied()
            .unwrap_or(0))
    }

    async fn flag_calendar_threads(&self, link_id: Uuid) -> Result<u64, Report> {
        *self.flag_calls.lock().expect("lock flag_calls") += 1;
        if let Some(message) = self.fail_links.get(&link_id) {
            return Err(report!("{message}"));
        }
        let mut guard = self.unflagged_by_link.lock().expect("lock unflagged");
        let count = guard.get(&link_id).copied().unwrap_or(0);
        guard.insert(link_id, 0);
        Ok(count)
    }
}

fn sample_request(mode: BackfillMode) -> BackfillRequest {
    BackfillRequest {
        environment: Environment::Local,
        mode,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("4").expect("four"),
    }
}

#[tokio::test]
async fn dry_run_counts_unflagged_threads_without_writing_and_execute_is_idempotent() {
    let alice = macro_id("macro|alice@example.com");
    let bob = macro_id("macro|bob@example.com");
    let link_a1 = Uuid::now_v7();
    let link_a2 = Uuid::now_v7();

    let mut store = FakeCalendarStore {
        all_users: vec![alice.clone(), bob.clone()],
        ..FakeCalendarStore::default()
    };
    store
        .links_by_user
        .insert(alice.clone(), vec![link_a2, link_a1]);
    store.links_by_user.insert(bob.clone(), Vec::new());
    {
        let mut counts = store.unflagged_by_link.lock().expect("lock unflagged");
        counts.insert(link_a1, 3);
        counts.insert(link_a2, 2);
    }

    let dry_report = execute_backfill(
        &store,
        sample_request(BackfillMode::DryRun),
        UserSelection::All,
    )
    .await
    .expect("dry-run backfill");

    assert_eq!(dry_report.outcome(), Outcome::Success);
    assert_eq!(store.list_all_call_count(), 1);
    assert_eq!(store.count_call_count(), 2);
    assert_eq!(store.flag_call_count(), 0);
    assert_eq!(dry_report.total_users, 2);
    assert_eq!(dry_report.succeeded_users, 2);
    assert_eq!(dry_report.no_link_users, 1);
    assert_eq!(dry_report.failed_users, 0);
    assert_eq!(dry_report.total_links, 2);
    assert_eq!(dry_report.total_unflagged_threads, 5);
    assert_eq!(dry_report.total_flagged_threads, 0);
    assert_eq!(dry_report.results[0].macro_id, alice);
    assert_eq!(dry_report.results[0].status, UserStatus::Ok);
    assert_eq!(dry_report.results[1].macro_id, bob);
    assert_eq!(dry_report.results[1].status, UserStatus::NoLinks);

    // Execute updates the threads and leaves the second execute pass at zero.
    let exec_report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        UserSelection::Ids(vec![alice.clone(), bob.clone()]),
    )
    .await
    .expect("execute backfill");

    assert_eq!(exec_report.outcome(), Outcome::Success);
    // Explicit user selection skips list_all_macro_ids.
    assert_eq!(store.list_all_call_count(), 1);
    assert_eq!(store.flag_call_count(), 2);
    assert_eq!(exec_report.total_unflagged_threads, 5);
    assert_eq!(exec_report.total_flagged_threads, 5);

    let rerun_report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        UserSelection::Ids(vec![alice]),
    )
    .await
    .expect("rerun backfill");
    assert_eq!(rerun_report.outcome(), Outcome::Success);
    assert_eq!(rerun_report.total_unflagged_threads, 0);
    assert_eq!(rerun_report.total_flagged_threads, 0);
}

#[tokio::test]
async fn partial_failures_preserve_order_and_report_completed_links() {
    let ok_user = macro_id("macro|ok@example.com");
    let partial_fail_user = macro_id("macro|partial@example.com");
    let list_fail_user = macro_id("macro|broken@example.com");

    let link_ok = uuid::uuid!("0190a000-0000-7000-8000-000000000001");
    let link_p1 = uuid::uuid!("0190a000-0000-7000-8000-000000000002");
    let link_p2 = uuid::uuid!("0190a000-0000-7000-8000-000000000003");

    let mut store = FakeCalendarStore::default();
    store.links_by_user.insert(ok_user.clone(), vec![link_ok]);
    store
        .links_by_user
        .insert(partial_fail_user.clone(), vec![link_p2, link_p1]);
    store
        .fail_list_links
        .insert(list_fail_user.clone(), "listing email links timed out");
    store
        .fail_links
        .insert(link_p2, "flagging calendar attachment threads timed out");
    {
        let mut counts = store.unflagged_by_link.lock().expect("lock unflagged");
        counts.insert(link_ok, 4);
        counts.insert(link_p1, 2);
    }

    let report = execute_backfill(
        &store,
        sample_request(BackfillMode::Execute),
        UserSelection::Ids(vec![
            ok_user.clone(),
            partial_fail_user.clone(),
            list_fail_user.clone(),
        ]),
    )
    .await
    .expect("execute with partial failures");

    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.total_users, 3);
    assert_eq!(report.succeeded_users, 1);
    assert_eq!(report.failed_users, 2);
    assert_eq!(report.total_links, 2);
    assert_eq!(report.total_flagged_threads, 6);

    assert_eq!(report.results[0].macro_id, ok_user);
    assert_eq!(report.results[0].status, UserStatus::Ok);
    assert_eq!(report.results[0].flagged_threads, 4);

    // link_p1 sorted before link_p2, so 1 of 2 links completed before failure.
    assert_eq!(report.results[1].macro_id, partial_fail_user);
    assert_eq!(report.results[1].status, UserStatus::Failed);
    assert_eq!(report.results[1].links_found, 2);
    assert_eq!(report.results[1].links_processed, 1);
    assert_eq!(report.results[1].flagged_threads, 2);
    assert!(
        report.results[1]
            .error
            .as_deref()
            .is_some_and(|e| e.contains("timed out"))
    );

    assert_eq!(report.results[2].macro_id, list_fail_user);
    assert_eq!(report.results[2].status, UserStatus::Failed);
    assert_eq!(report.results[2].links_found, 0);
}

#[tokio::test]
async fn list_all_macro_ids_failure_propagates_as_operational_error() {
    let store = FakeCalendarStore {
        fail_list_all: Some("listing email_links macro IDs failed"),
        ..FakeCalendarStore::default()
    };

    let err = execute_backfill(
        &store,
        sample_request(BackfillMode::DryRun),
        UserSelection::All,
    )
    .await
    .expect_err("list_all error should propagate");
    assert!(
        err.format_current_context()
            .to_string()
            .contains("listing email_links macro IDs")
    );
}

#[test]
fn concurrency_parsing_and_resolution_enforce_bounds_and_default_10() {
    assert_eq!(Concurrency::default().get(), DEFAULT_CONCURRENCY);
    assert_eq!(DEFAULT_CONCURRENCY, 10);
    assert_eq!(MAX_CONCURRENCY, 50);

    assert_eq!(parse_concurrency("1").expect("one").get(), 1);
    assert_eq!(parse_concurrency(" 50 ").expect("fifty").get(), 50);
    assert!(parse_concurrency("0").is_err());
    assert!(parse_concurrency("51").is_err());
    assert!(parse_concurrency("-1").is_err());
    assert!(parse_concurrency("abc").is_err());

    assert_eq!(resolve_concurrency(None, None).expect("default").get(), 10);
    assert_eq!(
        resolve_concurrency(None, Some("25"))
            .expect("from env")
            .get(),
        25
    );
    assert_eq!(
        resolve_concurrency(Some(parse_concurrency("7").expect("seven")), Some("bad"))
            .expect("cli overrides env")
            .get(),
        7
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
fn user_selection_enforces_explicit_execute_scope_and_deduplicates() {
    let alice = macro_id("macro|alice@example.com");
    let bob = macro_id("macro|bob@example.com");

    // Bare dry-run scans all users; bare execute refuses.
    assert_eq!(
        resolve_user_selection(&[], false, None, BackfillMode::DryRun).expect("bare dry-run"),
        UserSelection::All
    );
    assert!(matches!(
        resolve_user_selection(&[], false, None, BackfillMode::Execute),
        Err(UserSelectionError::Refusal(
            TargetRefusal::ExecuteRequiresUserSelection
        ))
    ));

    // --all-users overrides MACRO_IDS even when MACRO_IDS is invalid.
    assert_eq!(
        resolve_user_selection(&[], true, Some("not-a-macro-id"), BackfillMode::Execute)
            .expect("all-users"),
        UserSelection::All
    );

    // --macro-id deduplicates and overrides MACRO_IDS.
    let selected = resolve_user_selection(
        &[alice.clone(), bob.clone(), alice.clone()],
        false,
        Some("bad-env-value"),
        BackfillMode::Execute,
    )
    .expect("cli macro ids");
    assert_eq!(
        selected,
        UserSelection::Ids(vec![alice.clone(), bob.clone()])
    );
    assert_eq!(selected.confirmation_scope(), "2 macro IDs");

    // MACRO_IDS env fallback parses, trims, and deduplicates.
    let from_env = resolve_user_selection(
        &[],
        false,
        Some(" macro|Alice@Example.com , macro|bob@example.com , macro|alice@example.com "),
        BackfillMode::Execute,
    )
    .expect("env macro ids");
    assert_eq!(from_env, UserSelection::Ids(vec![alice.clone(), bob]));

    // Single macro ID confirmation scope omits raw email.
    let single = UserSelection::Ids(vec![alice]);
    assert_eq!(single.confirmation_scope(), "1 macro ID");
    assert!(!single.confirmation_scope().contains("alice"));
    assert_eq!(UserSelection::All.confirmation_scope(), "all users");

    // Invalid MACRO_IDS entries report position only without echoing raw email.
    match resolve_user_selection(
        &[],
        false,
        Some("macro|alice@example.com,secret@example.com"),
        BackfillMode::DryRun,
    ) {
        Err(UserSelectionError::Config(err)) => {
            assert_eq!(err, ConfigError::InvalidMacroIdInEnv { position: 2 });
            assert!(!err.to_string().contains("secret@example.com"));
        }
        other => panic!("expected invalid env config error, got {other:?}"),
    }

    assert!(matches!(
        resolve_user_selection(&[], false, Some("  "), BackfillMode::DryRun),
        Err(UserSelectionError::Config(
            ConfigError::InvalidMacroIdInEnv { position: 1 }
        ))
    ));
}

#[test]
fn ambient_environment_and_process_override_validation_fail_closed() {
    assert!(validate_ambient_environment(Environment::Local, None).is_ok());
    assert!(validate_ambient_environment(Environment::Local, Some("local")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Production, Some("prod")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("prod")).is_err());
    assert!(validate_ambient_environment(Environment::Production, Some("staging")).is_err());

    assert!(
        validate_process_overrides([OsString::from("PATH"), OsString::from("DATABASE_URL")])
            .is_ok()
    );
    for forbidden in [
        "PGHOST",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGDATABASE",
        "PGOPTIONS",
        "PGSSLMODE",
        "PG_CUSTOM",
        "LOG_SENSITIVE_BODIES",
    ] {
        let err = validate_process_overrides([OsString::from(forbidden)])
            .expect_err("forbidden ambient override");
        assert!(err.to_string().contains(forbidden), "{err}");
    }
}

#[test]
fn postgres_url_validation_enforces_environment_tls_host_and_redaction_rules() {
    // Valid local URLs.
    let local = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:s3cr3t%21@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local url");
    assert_eq!(local.host(), "127.0.0.1");
    assert_eq!(local.port(), 5439);
    assert_eq!(local.database(), "macrodb");
    assert_eq!(local.username(), Some("localuser"));
    assert_eq!(local.password(), Some("s3cr3t!"));
    assert_eq!(local.ssl_mode(), SslMode::Disable);
    assert_eq!(local.sanitized_display(), "127.0.0.1:5439/macrodb");
    let debug = format!("{local:?}");
    assert!(!debug.contains("s3cr3t"), "{debug}");
    assert!(!debug.contains("localuser"), "{debug}");

    let ipv6_local = parse_postgres_url(Environment::Local, "postgresql://[::1]/macrodb")
        .expect("valid ipv6 loopback");
    assert_eq!(ipv6_local.sanitized_display(), "[::1]:5432/macrodb");
    assert_eq!(ipv6_local.ssl_mode(), SslMode::Prefer);

    // Valid remote dev/prod URLs.
    let dev = parse_postgres_url(
        Environment::Develop,
        "postgres://app:pass@macro-db-dev.example.com:5432/macrodb",
    )
    .expect("valid dev url");
    assert_eq!(dev.ssl_mode(), SslMode::Require);

    let prod = parse_postgres_url(
        Environment::Production,
        "postgres://app:pass@macro-db-prod.example.com/macrodb?sslmode=verify-full",
    )
    .expect("valid prod url");
    assert_eq!(prod.ssl_mode(), SslMode::VerifyFull);

    // Rejected URLs (local vs remote, shorthand IPv4, *.localhost, cross-env, weak TLS, unsafe params).
    let rejected = [
        (Environment::Local, ""),
        (Environment::Local, " postgres://127.0.0.1:5432/macrodb "),
        (Environment::Local, "http://127.0.0.1:5432/macrodb"),
        (Environment::Local, "postgres://127.0.0.1:0/macrodb"),
        (Environment::Local, "postgres://127.0.0.1:5432/macrodb#frag"),
        (Environment::Local, "postgres://127.0.0.1:5432/"),
        (Environment::Local, "postgres://127.0.0.1:5432/a/b"),
        (Environment::Local, "postgres://127.0.0.1:5432/macrodb?"),
        (
            Environment::Local,
            "postgres://127.0.0.1:5432/macrodb?host=evil.internal",
        ),
        (
            Environment::Local,
            "postgres://127.0.0.1:5432/macrodb?sslmode=disable&sslmode=require",
        ),
        (
            Environment::Local,
            "postgres://macro-db-dev.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://127.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://db.localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://db.localhost.localdomain:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://localstack:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://[::1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://[::ffff:127.0.0.1]:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://0.0.0.0:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://127.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://2130706433:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://0x7f000001:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://0177.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://db.prd.example.com:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://macro-db-dev.abc.us-east-1.rds.amazonaws.com:5432/macrodb",
        ),
        (
            Environment::Production,
            "postgres://db.prod.example.com:5432/macrodb?sslmode=disable",
        ),
        (
            Environment::Production,
            "postgres://db.prod.example.com:5432/macrodb?sslmode=allow",
        ),
        (
            Environment::Production,
            "postgres://db.prod.example.com:5432/macrodb?sslmode=prefer",
        ),
    ];

    for (env, url) in rejected {
        assert!(
            parse_postgres_url(env, url).is_err(),
            "expected refusal for env={env} url={url}"
        );
    }
}
