use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::Mutex;

use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

const OUTLOOK_LINK: Uuid = uuid::uuid!("0190a000-0000-7000-8000-000000000001");
const GMAIL_LINK: Uuid = uuid::uuid!("0190a000-0000-7000-8000-000000000002");

const QUOTED_PREVIEW: &str =
    "Tell sam I said hello From: Riley Sent: Tuesday To: Sam Subject: Hello Original message";

#[derive(Clone, Debug)]
struct FakeRow {
    id: Uuid,
    link_id: Uuid,
    provider_id: Option<String>,
    subject: Option<String>,
    body_html_sanitized: Option<String>,
    body_text: Option<String>,
    snippet: Option<String>,
}

struct FakeSnippetStore {
    outlook_links: Vec<Uuid>,
    rows: Mutex<Vec<FakeRow>>,
    fail_links: HashMap<Uuid, &'static str>,
    fail_list: Option<&'static str>,
    update_calls: Mutex<usize>,
    /// Optional hook to simulate ingest rewriting a row between read and update.
    concurrent_rewrite_before_apply: Option<(Uuid, String)>,
    /// Optional override returning a fixed page to test non-advancing cursor guard.
    stalled_cursor_link: Option<Uuid>,
}

impl FakeSnippetStore {
    fn seeded() -> Self {
        let reply_html = email_utils::sanitize_email_html(concat!(
            "<html><body><div>Tell sam   I said\nhello</div>",
            "<div id=\"appendonsend\"></div><hr><div id=\"divRplyFwdMsg\">",
            "<b>From:</b> Riley<br><b>Sent:</b> Tuesday<br><b>To:</b> Sam<br>",
            "<b>Subject:</b> Hello</div><div>Original message</div></body></html>"
        ));
        let reply_text = "Tell sam I said hello\n**From:** Riley\n**Sent:** Tuesday\n**To:** Sam\n**Subject:** Hello\nOriginal message";

        let rows = vec![
            FakeRow {
                id: Uuid::now_v7(),
                link_id: OUTLOOK_LINK,
                provider_id: Some("outlook-html-reply".to_owned()),
                subject: Some("RE: Hello".to_owned()),
                body_html_sanitized: Some(reply_html.clone()),
                body_text: Some(reply_text.to_owned()),
                snippet: Some(QUOTED_PREVIEW.to_owned()),
            },
            FakeRow {
                id: Uuid::now_v7(),
                link_id: OUTLOOK_LINK,
                provider_id: Some("outlook-text-reply".to_owned()),
                subject: Some("RE: Hello".to_owned()),
                body_html_sanitized: None,
                body_text: Some(
                    "Me too\n\nOn Tue, Oct 20, 2026 at 3:00 PM Riley <riley@example.com> wrote:\n> God I love outlook"
                        .to_owned(),
                ),
                snippet: Some(
                    "Me too On Tue, Oct 20, 2026 at 3:00 PM Riley <riley@example.com> wrote: > God I love outlook"
                        .to_owned(),
                ),
            },
            FakeRow {
                id: Uuid::now_v7(),
                link_id: OUTLOOK_LINK,
                provider_id: Some("outlook-no-body".to_owned()),
                subject: Some("RE: Hello".to_owned()),
                body_html_sanitized: None,
                body_text: None,
                snippet: Some("Graph preview kept".to_owned()),
            },
            FakeRow {
                id: Uuid::now_v7(),
                link_id: OUTLOOK_LINK,
                provider_id: None,
                subject: Some("RE: Hello".to_owned()),
                body_html_sanitized: Some("<div>Draft Outlook has not seen</div>".to_owned()),
                body_text: Some("Draft Outlook has not seen".to_owned()),
                snippet: None,
            },
            FakeRow {
                id: Uuid::now_v7(),
                link_id: GMAIL_LINK,
                provider_id: Some("gmail-reply".to_owned()),
                subject: Some("RE: Hello".to_owned()),
                body_html_sanitized: Some(reply_html),
                body_text: Some(reply_text.to_owned()),
                snippet: Some(QUOTED_PREVIEW.to_owned()),
            },
        ];

        Self {
            outlook_links: vec![OUTLOOK_LINK],
            rows: Mutex::new(rows),
            fail_links: HashMap::new(),
            fail_list: None,
            update_calls: Mutex::new(0),
            concurrent_rewrite_before_apply: None,
            stalled_cursor_link: None,
        }
    }

    fn snippets(&self) -> Vec<(Option<String>, Option<String>)> {
        let mut pairs: Vec<(Option<String>, Option<String>)> = self
            .rows
            .lock()
            .expect("lock rows")
            .iter()
            .map(|row| (row.provider_id.clone(), row.snippet.clone()))
            .collect();
        pairs.sort_by(|left, right| left.0.cmp(&right.0));
        pairs
    }

    fn update_call_count(&self) -> usize {
        *self.update_calls.lock().expect("lock update_calls")
    }
}

impl OutlookSnippetStore for FakeSnippetStore {
    async fn list_outlook_links(&self, requested: Option<&[Uuid]>) -> Result<Vec<Uuid>, Report> {
        if let Some(message) = self.fail_list {
            return Err(report!("{message}"));
        }

        let mut links: Vec<Uuid> = match requested {
            None => self.outlook_links.clone(),
            Some(ids) => {
                let wanted: HashSet<Uuid> = ids.iter().copied().collect();
                self.outlook_links
                    .iter()
                    .copied()
                    .filter(|id| wanted.contains(id))
                    .collect()
            }
        };
        links.sort();
        Ok(links)
    }

    async fn fetch_message_page(
        &self,
        link_id: Uuid,
        after_provider_id: &str,
        limit: i64,
    ) -> Result<Vec<StoredMessage>, Report> {
        if let Some(message) = self.fail_links.get(&link_id) {
            return Err(report!("{message}"));
        }

        if self.stalled_cursor_link == Some(link_id) {
            return Ok(vec![StoredMessage {
                id: Uuid::now_v7(),
                provider_id: after_provider_id.to_owned(),
                subject: None,
                body_html_sanitized: None,
                body_text: None,
                snippet: None,
            }]);
        }

        let rows = self.rows.lock().expect("lock rows");
        let mut page: Vec<StoredMessage> = rows
            .iter()
            .filter_map(|row| {
                let provider_id = row.provider_id.as_ref()?;
                if row.link_id == link_id && provider_id.as_str() > after_provider_id {
                    Some(StoredMessage {
                        id: row.id,
                        provider_id: provider_id.clone(),
                        subject: row.subject.clone(),
                        body_html_sanitized: row.body_html_sanitized.clone(),
                        body_text: row.body_text.clone(),
                        snippet: row.snippet.clone(),
                    })
                } else {
                    None
                }
            })
            .collect();

        page.sort_by(|left, right| left.provider_id.cmp(&right.provider_id));
        page.truncate(usize::try_from(limit).unwrap_or(0));
        Ok(page)
    }

    async fn apply_snippet_updates(&self, updates: &[SnippetUpdate]) -> Result<u64, Report> {
        *self.update_calls.lock().expect("lock update_calls") += 1;

        let mut rows = self.rows.lock().expect("lock rows");
        if let Some((target_id, replacement)) = &self.concurrent_rewrite_before_apply
            && let Some(row) = rows.iter_mut().find(|row| row.id == *target_id)
        {
            row.snippet = Some(replacement.clone());
        }

        let mut affected = 0u64;
        for update in updates {
            if let Some(row) = rows.iter_mut().find(|row| row.id == update.message_id)
                && row.snippet == update.previous_snippet
            {
                row.snippet = Some(update.new_snippet.clone());
                affected += 1;
            }
        }
        Ok(affected)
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
fn link_selection_preserves_order_and_enforces_execute_guard() {
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();

    // Bare execute refuses so an operator cannot rewrite every Outlook link by accident.
    assert!(matches!(
        resolve_link_selection(&[], false, None, BackfillMode::Execute),
        Err(LinkSelectionError::Refusal(
            TargetRefusal::ExecuteRequiresLinkSelection
        ))
    ));

    // Dry run without links defaults to scanning all Outlook links.
    assert_eq!(
        resolve_link_selection(&[], false, None, BackfillMode::DryRun).expect("dry-run all"),
        LinkSelection::All
    );

    // Explicit --all-links is allowed for execute.
    assert_eq!(
        resolve_link_selection(&[], true, None, BackfillMode::Execute).expect("cli all-links"),
        LinkSelection::All
    );

    // Named links preserve exact order and deduplicate repeats.
    assert_eq!(
        resolve_link_selection(&[second, first, second], false, None, BackfillMode::Execute)
            .expect("cli ids"),
        LinkSelection::Ids(vec![second, first])
    );

    // Env LINK_IDS fallback preserves order and deduplicates.
    let env_list = format!(" {second} , {first} , {second} ");
    assert_eq!(
        resolve_link_selection(&[], false, Some(&env_list), BackfillMode::Execute)
            .expect("env ids"),
        LinkSelection::Ids(vec![second, first])
    );

    // Malformed env LINK_IDS fails with typed ConfigError without echoing raw input.
    let bad_uuid = resolve_link_selection(
        &[],
        false,
        Some(&format!("{first},not-a-uuid")),
        BackfillMode::DryRun,
    )
    .expect_err("invalid second uuid");
    assert!(matches!(
        bad_uuid,
        LinkSelectionError::Config(ConfigError::InvalidLinkIdInEnv { position: 2 })
    ));

    let empty_env = resolve_link_selection(&[], false, Some(""), BackfillMode::DryRun)
        .expect_err("empty LINK_IDS");
    assert!(matches!(
        empty_env,
        LinkSelectionError::Config(ConfigError::InvalidLinkIdInEnv { position: 1 })
    ));

    // CLI flags override env fallbacks.
    assert_eq!(
        resolve_link_selection(&[first], false, Some("bad"), BackfillMode::Execute)
            .expect("cli link-id wins"),
        LinkSelection::Ids(vec![first])
    );
    assert_eq!(
        resolve_link_selection(&[], true, Some("bad"), BackfillMode::Execute)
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
async fn rewrites_only_outlook_replies_that_have_a_body() {
    let store = FakeSnippetStore::seeded();

    let report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("execute backfill");

    assert_eq!(report.outcome(), Outcome::Success);
    assert_eq!(report.total_links, 1);
    assert_eq!(report.succeeded_links, 1);
    assert_eq!(report.failed_links, 0);
    assert_eq!(report.total_stale_snippets, 2);
    assert_eq!(report.total_updated_snippets, 2);
    assert_eq!(report.results[0].link_id, OUTLOOK_LINK);
    assert_eq!(report.results[0].stale_snippets, 2);
    assert_eq!(report.results[0].updated_snippets, 2);

    assert_eq!(
        store.snippets(),
        vec![
            (None, None),
            (Some("gmail-reply".into()), Some(QUOTED_PREVIEW.into())),
            (
                Some("outlook-html-reply".into()),
                Some("Tell sam I said hello".into()),
            ),
            (
                Some("outlook-no-body".into()),
                Some("Graph preview kept".into()),
            ),
            (Some("outlook-text-reply".into()), Some("Me too".into())),
        ]
    );
}

#[tokio::test]
async fn dry_run_counts_stale_snippets_without_writing_and_honors_fail_on_stale() {
    let store = FakeSnippetStore::seeded();
    let before = store.snippets();

    let dry_run = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("dry-run backfill");

    assert_eq!(dry_run.outcome(), Outcome::Success);
    assert_eq!(dry_run.total_stale_snippets, 2);
    assert_eq!(dry_run.total_updated_snippets, 0);
    assert_eq!(store.update_call_count(), 0);
    assert_eq!(store.snippets(), before);

    let verify = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: true,
        },
        LinkSelection::All,
    )
    .await
    .expect("fail-on-stale dry-run");

    assert_eq!(verify.outcome(), Outcome::StaleSnippetsFound);
    assert_eq!(verify.total_stale_snippets, 2);
    assert_eq!(verify.total_updated_snippets, 0);
    assert_eq!(store.update_call_count(), 0);
    assert_eq!(store.snippets(), before);
}

#[tokio::test]
async fn a_second_run_changes_nothing() {
    let store = FakeSnippetStore::seeded();

    let first = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("first execute");
    assert_eq!(first.total_updated_snippets, 2);
    assert_eq!(store.update_call_count(), 1);
    let after_first = store.snippets();

    let second = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("second execute");
    assert_eq!(second.outcome(), Outcome::Success);
    assert_eq!(second.total_stale_snippets, 0);
    assert_eq!(second.total_updated_snippets, 0);
    // Clean pages skip empty UPDATE round-trips.
    assert_eq!(store.update_call_count(), 1);

    let verify_after = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: true,
        },
        LinkSelection::All,
    )
    .await
    .expect("verify after execute");
    assert_eq!(verify_after.outcome(), Outcome::Success);
    assert_eq!(verify_after.total_stale_snippets, 0);
    assert_eq!(store.snippets(), after_first);
}

#[tokio::test]
async fn stored_snippet_guard_skips_rows_rewritten_since_read() {
    let mut store = FakeSnippetStore::seeded();
    let html_row_id = store
        .rows
        .lock()
        .expect("lock rows")
        .iter()
        .find(|row| row.provider_id.as_deref() == Some("outlook-html-reply"))
        .expect("html row")
        .id;
    store.concurrent_rewrite_before_apply = Some((html_row_id, "Fresh ingest snippet".to_owned()));

    let report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("execute with concurrent rewrite");

    assert_eq!(report.total_stale_snippets, 2);
    assert_eq!(report.total_updated_snippets, 1);

    let html_snippet = store
        .snippets()
        .into_iter()
        .find(|(provider_id, _)| provider_id.as_deref() == Some("outlook-html-reply"))
        .expect("html snippet")
        .1;
    assert_eq!(html_snippet.as_deref(), Some("Fresh ingest snippet"));
}

#[tokio::test]
async fn paginates_across_multiple_pages_and_handles_partial_and_stalled_failures() {
    let ok_link = uuid::uuid!("0190a000-0000-7000-8000-000000000010");
    let failing_link = uuid::uuid!("0190a000-0000-7000-8000-000000000020");
    let stalled_link = uuid::uuid!("0190a000-0000-7000-8000-000000000030");

    let mut rows = Vec::new();
    for i in 0..505usize {
        rows.push(FakeRow {
            id: Uuid::now_v7(),
            link_id: ok_link,
            provider_id: Some(format!("msg-{i:04}")),
            subject: Some("RE: Multi".to_owned()),
            body_html_sanitized: None,
            body_text: Some(format!(
                "Reply {i}\n\nOn Tue, Oct 20, 2026 at 3:00 PM Riley <riley@example.com> wrote:\n> Old"
            )),
            snippet: Some("Old quoted preview".to_owned()),
        });
    }

    let mut fail_links = HashMap::new();
    fail_links.insert(failing_link, "reading Outlook messages timed out");

    let store = FakeSnippetStore {
        outlook_links: vec![ok_link, failing_link, stalled_link],
        rows: Mutex::new(rows),
        fail_links,
        fail_list: None,
        update_calls: Mutex::new(0),
        concurrent_rewrite_before_apply: None,
        stalled_cursor_link: Some(stalled_link),
    };

    let report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Develop,
            mode: BackfillMode::Execute,
            database: "macro-db-dev.example.com:5432/macrodb".to_owned(),
            concurrency: parse_concurrency("3").expect("three"),
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("execute multi-link");

    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.total_links, 3);
    assert_eq!(report.succeeded_links, 1);
    assert_eq!(report.failed_links, 2);
    assert_eq!(report.total_pages, 2);
    assert_eq!(report.total_messages_scanned, 505);
    assert_eq!(report.total_stale_snippets, 505);
    assert_eq!(report.total_updated_snippets, 505);
    assert_eq!(report.failures, vec![failing_link, stalled_link]);
    assert_eq!(report.results[0].link_id, ok_link);
    assert_eq!(report.results[0].status, "ok");
    assert_eq!(report.results[1].link_id, failing_link);
    assert_eq!(report.results[1].status, "failed");
    assert_eq!(
        report.results[1].error.as_deref(),
        Some("reading Outlook messages timed out")
    );
    assert_eq!(report.results[2].link_id, stalled_link);
    assert_eq!(report.results[2].status, "failed");
    assert!(
        report.results[2]
            .error
            .as_deref()
            .is_some_and(|msg| msg.contains("pagination cursor did not advance"))
    );
}

struct ScriptedPageStore {
    links: Vec<Uuid>,
    pages: HashMap<(Uuid, String), Vec<StoredMessage>>,
    updates: Mutex<Vec<SnippetUpdate>>,
}

impl OutlookSnippetStore for ScriptedPageStore {
    async fn list_outlook_links(&self, _requested: Option<&[Uuid]>) -> Result<Vec<Uuid>, Report> {
        Ok(self.links.clone())
    }

    async fn fetch_message_page(
        &self,
        link_id: Uuid,
        after_provider_id: &str,
        _limit: i64,
    ) -> Result<Vec<StoredMessage>, Report> {
        Ok(self
            .pages
            .get(&(link_id, after_provider_id.to_owned()))
            .cloned()
            .unwrap_or_default())
    }

    async fn apply_snippet_updates(&self, updates: &[SnippetUpdate]) -> Result<u64, Report> {
        self.updates
            .lock()
            .expect("lock scripted updates")
            .extend_from_slice(updates);
        Ok(updates.len() as u64)
    }
}

fn scripted_reply(provider_id: &str, reply_line: &str) -> StoredMessage {
    StoredMessage {
        id: Uuid::now_v7(),
        provider_id: provider_id.to_owned(),
        subject: Some("RE: Collation".to_owned()),
        body_html_sanitized: None,
        body_text: Some(format!(
            "{reply_line}\n\nOn Tue, Oct 20, 2026 at 3:00 PM Riley <riley@example.com> wrote:\n> Quoted"
        )),
        snippet: Some("Old quoted preview".to_owned()),
    }
}

#[tokio::test]
async fn paginates_under_case_interleaved_collation_and_rejects_cyclic_or_empty_cursors() {
    // Under en_US.UTF-8 collation, lowercase precedes uppercase (`a < A < b < B`),
    // so Postgres legitimately advances from "AAMk_a001" to "AAMk_B001" even though
    // Rust byte order sorts "AAMk_B001" < "AAMk_a001".
    assert!("AAMk_B001" < "AAMk_a001");

    let collated_link = uuid::uuid!("0190a000-0000-7000-8000-000000000040");
    let cyclic_link = uuid::uuid!("0190a000-0000-7000-8000-000000000041");
    let empty_cursor_link = uuid::uuid!("0190a000-0000-7000-8000-000000000042");

    let mut pages = HashMap::new();
    // Collation-ordered 3-page link: "" -> "AAMk_a001" -> "AAMk_B001" -> "AAMk_c001" -> done.
    pages.insert(
        (collated_link, String::new()),
        vec![scripted_reply("AAMk_a001", "First page reply")],
    );
    pages.insert(
        (collated_link, "AAMk_a001".to_owned()),
        vec![scripted_reply("AAMk_B001", "Second page reply")],
    );
    pages.insert(
        (collated_link, "AAMk_B001".to_owned()),
        vec![scripted_reply("AAMk_c001", "Third page reply")],
    );

    // Cyclic link: "" -> "AAMk_a001" -> "AAMk_B001" -> "AAMk_a001" (cycle!).
    pages.insert(
        (cyclic_link, String::new()),
        vec![scripted_reply("AAMk_a001", "Cycle start")],
    );
    pages.insert(
        (cyclic_link, "AAMk_a001".to_owned()),
        vec![scripted_reply("AAMk_B001", "Cycle hop")],
    );
    pages.insert(
        (cyclic_link, "AAMk_B001".to_owned()),
        vec![scripted_reply("AAMk_a001", "Cycle repeat")],
    );

    // Empty cursor link: "" -> "".
    pages.insert(
        (empty_cursor_link, String::new()),
        vec![scripted_reply("", "Empty cursor")],
    );

    let store = ScriptedPageStore {
        links: vec![collated_link, cyclic_link, empty_cursor_link],
        pages,
        updates: Mutex::new(Vec::new()),
    };

    let report = execute_backfill(
        &store,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
    )
    .await
    .expect("execute scripted collation test");

    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.succeeded_links, 1);
    assert_eq!(report.failed_links, 2);

    assert_eq!(report.results[0].link_id, collated_link);
    assert_eq!(report.results[0].status, "ok");
    assert_eq!(report.results[0].pages, 3);
    assert_eq!(report.results[0].messages_scanned, 3);
    assert_eq!(report.results[0].stale_snippets, 3);
    assert_eq!(report.results[0].updated_snippets, 3);

    assert_eq!(report.results[1].link_id, cyclic_link);
    assert_eq!(report.results[1].status, "failed");
    assert!(
        report.results[1]
            .error
            .as_deref()
            .is_some_and(|msg| msg.contains("pagination cursor did not advance"))
    );

    assert_eq!(report.results[2].link_id, empty_cursor_link);
    assert_eq!(report.results[2].status, "failed");
    assert!(
        report.results[2]
            .error
            .as_deref()
            .is_some_and(|msg| msg.contains("pagination cursor did not advance"))
    );
}
