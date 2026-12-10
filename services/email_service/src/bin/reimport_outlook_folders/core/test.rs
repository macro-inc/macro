use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Mutex;

use email_core::mailbox::reimport::{LinkOutcome, ReimportMode};
use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

#[derive(Default)]
struct FakeRunner {
    all_links: Vec<Uuid>,
    outcomes: HashMap<Uuid, Result<LinkOutcome, &'static str>>,
    fail_resolve: Option<&'static str>,
    observed_calls: Mutex<Vec<(Vec<Uuid>, usize, ReimportMode)>>,
}

impl OutlookReimportRunner for FakeRunner {
    async fn resolve_links(&self, requested: Option<Vec<Uuid>>) -> Result<Vec<Uuid>, Report> {
        if let Some(msg) = self.fail_resolve {
            return Err(report!("{msg}"));
        }
        Ok(requested.unwrap_or_else(|| self.all_links.clone()))
    }

    async fn run_reimport(
        &self,
        links: Vec<Uuid>,
        concurrency: Concurrency,
        mode: ReimportMode,
    ) -> Vec<(Uuid, Result<LinkOutcome, Report>)> {
        self.observed_calls
            .lock()
            .expect("lock observed calls")
            .push((links.clone(), concurrency.get(), mode));

        links
            .into_iter()
            .map(|id| {
                let outcome = match self.outcomes.get(&id) {
                    Some(Ok(outcome)) => Ok(*outcome),
                    Some(Err(msg)) => Err(report!("{msg}")),
                    None => Ok(LinkOutcome::NotOutlook),
                };
                (id, outcome)
            })
            .collect()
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
    assert_eq!(parse_concurrency("10").expect("max").get(), MAX_CONCURRENCY);
    assert!(parse_concurrency("0").is_err());
    assert!(parse_concurrency("11").is_err());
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
        resolve_concurrency(None, Some(" 7 "))
            .expect("env fallback")
            .get(),
        7
    );
    assert_eq!(
        resolve_concurrency(None, Some("0")),
        Err(ConfigError::InvalidConcurrencyEnv)
    );
    assert_eq!(
        resolve_concurrency(None, Some("11")),
        Err(ConfigError::InvalidConcurrencyEnv)
    );
}

#[test]
fn link_selection_preserves_order_and_enforces_execute_guard() {
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();

    // Bare execute refuses.
    assert!(matches!(
        resolve_link_selection(&[], false, None, None, ReimportMode::Apply),
        Err(LinkSelectionError::Refusal(
            TargetRefusal::ExecuteRequiresLinkSelection
        ))
    ));

    // Dry run without links defaults to all Outlook links.
    assert_eq!(
        resolve_link_selection(&[], false, None, None, ReimportMode::Verify).expect("dry-run all"),
        LinkSelection::All
    );

    // Explicit --all-links or ALL_LINKS=true allowed for execute.
    assert_eq!(
        resolve_link_selection(&[], true, None, None, ReimportMode::Apply).expect("cli all-links"),
        LinkSelection::All
    );
    assert_eq!(
        resolve_link_selection(&[], false, None, Some("true"), ReimportMode::Apply)
            .expect("env all-links"),
        LinkSelection::All
    );

    // Named links preserve exact order and deduplicate repeats.
    assert_eq!(
        resolve_link_selection(
            &[second, first, second],
            false,
            None,
            None,
            ReimportMode::Apply
        )
        .expect("cli ids"),
        LinkSelection::Ids(vec![second, first])
    );

    // Env LINK_IDS fallback preserves order.
    let env_list = format!(" {second} , {first} ");
    assert_eq!(
        resolve_link_selection(
            &[],
            false,
            Some(&env_list),
            Some("false"),
            ReimportMode::Apply
        )
        .expect("env ids"),
        LinkSelection::Ids(vec![second, first])
    );

    // Conflicting LINK_IDS and ALL_LINKS=true refuses.
    assert!(matches!(
        resolve_link_selection(
            &[],
            false,
            Some(&env_list),
            Some("true"),
            ReimportMode::Apply
        ),
        Err(LinkSelectionError::Refusal(
            TargetRefusal::ConflictingLinkSelection
        ))
    ));
    assert!(matches!(
        resolve_link_selection(
            &[],
            false,
            Some(&env_list),
            Some("true"),
            ReimportMode::Verify
        ),
        Err(LinkSelectionError::Refusal(
            TargetRefusal::ConflictingLinkSelection
        ))
    ));

    // Malformed env values fail with typed ConfigError without echoing raw text.
    let bad_uuid = resolve_link_selection(
        &[],
        false,
        Some(&format!("{first},not-a-uuid")),
        None,
        ReimportMode::Verify,
    )
    .expect_err("invalid second uuid");
    assert!(matches!(
        bad_uuid,
        LinkSelectionError::Config(ConfigError::InvalidLinkIdInEnv { position: 2 })
    ));

    let bad_bool = resolve_link_selection(&[], false, None, Some("yes"), ReimportMode::Verify)
        .expect_err("invalid bool");
    assert!(matches!(
        bad_bool,
        LinkSelectionError::Config(ConfigError::InvalidAllLinksEnv)
    ));

    // CLI flags override env fallbacks.
    assert_eq!(
        resolve_link_selection(
            &[first],
            false,
            Some("bad"),
            Some("true"),
            ReimportMode::Apply
        )
        .expect("cli link-id wins"),
        LinkSelection::Ids(vec![first])
    );
    assert_eq!(
        resolve_link_selection(&[], true, Some("bad"), Some("invalid"), ReimportMode::Apply)
            .expect("cli all-links wins"),
        LinkSelection::All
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
        // Standard loopback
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
        // *.localhost and *.localhost.localdomain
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
        // Shorthand / non-canonical IPv4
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
        // Cross-env hostnames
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
        // Weak SSL and unsafe query params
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
async fn execute_reimport_aggregates_outcomes_interrupted_and_failures() {
    let reimported = Uuid::now_v7();
    let interrupted = Uuid::now_v7();
    let current = Uuid::now_v7();
    let failed = Uuid::now_v7();

    let mut runner = FakeRunner::default();
    runner
        .outcomes
        .insert(reimported, Ok(LinkOutcome::Reimported));
    runner
        .outcomes
        .insert(interrupted, Ok(LinkOutcome::Interrupted));
    runner.outcomes.insert(current, Ok(LinkOutcome::Current));
    runner.outcomes.insert(failed, Err("lock timeout"));

    // Interrupted without failures exits Success (preserving legacy semantics).
    let interrupted_only = execute_reimport(
        &runner,
        ReimportRequest {
            environment: Environment::Local,
            mode: ReimportMode::Apply,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: parse_concurrency("2").expect("two"),
        },
        LinkSelection::Ids(vec![reimported, interrupted, current]),
    )
    .await
    .expect("run interrupted only");

    assert_eq!(interrupted_only.outcome(), Outcome::Success);
    assert_eq!(interrupted_only.total_links, 3);
    assert_eq!(interrupted_only.interrupted, 1);
    assert!(interrupted_only.failures.is_empty());
    assert_eq!(interrupted_only.outcomes.get("reimported"), Some(&1));
    assert_eq!(interrupted_only.outcomes.get("interrupted"), Some(&1));
    assert_eq!(interrupted_only.outcomes.get("current"), Some(&1));

    // Per-link failure yields PartialFailure and names failed link IDs.
    let with_failure = execute_reimport(
        &runner,
        ReimportRequest {
            environment: Environment::Develop,
            mode: ReimportMode::Apply,
            database: "macro-db-dev.example.com:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
        },
        LinkSelection::Ids(vec![reimported, failed]),
    )
    .await
    .expect("run with failure");

    assert_eq!(with_failure.outcome(), Outcome::PartialFailure);
    assert_eq!(with_failure.failures, vec![failed]);
    assert_eq!(with_failure.outcomes.get("reimported"), Some(&1));
    assert_eq!(with_failure.outcomes.get("failed"), None);
    assert_eq!(with_failure.results[1].outcome, "failed");
    assert_eq!(
        with_failure.results[1].error.as_deref(),
        Some("lock timeout")
    );
}
