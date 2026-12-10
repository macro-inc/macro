use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Mutex;

use macro_env::Environment;
use rootcause::Report;
use uuid::Uuid;

use super::*;

#[derive(Default)]
struct FakeReverseSfsStore {
    link_messages: HashMap<Uuid, Vec<Uuid>>,
    all_message_ids: Vec<Uuid>,
    messages: HashMap<Uuid, MessageRow>,
    mappings: Vec<SfsMapping>,
    forced_rows_affected: Option<u64>,
    lookup_batches_seen: Mutex<Vec<Vec<String>>>,
    update_batches_seen: Mutex<Vec<Vec<MessageHtmlUpdate>>>,
}

impl ReverseSfsStore for FakeReverseSfsStore {
    async fn count_messages(&self, scope: &LinkScope) -> Result<usize, Report> {
        match scope {
            LinkScope::Links(link_ids) => Ok(link_ids
                .iter()
                .filter_map(|id| self.link_messages.get(id))
                .map(Vec::len)
                .sum()),
            LinkScope::AllLinks => Ok(self.all_message_ids.len()),
        }
    }

    async fn fetch_message_ids_for_link(&self, link_id: Uuid) -> Result<Vec<Uuid>, Report> {
        Ok(self
            .link_messages
            .get(&link_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn fetch_all_message_ids(&self) -> Result<Vec<Uuid>, Report> {
        Ok(self.all_message_ids.clone())
    }

    async fn fetch_messages_by_ids(&self, ids: &[Uuid]) -> Result<Vec<MessageRow>, Report> {
        Ok(ids
            .iter()
            .filter_map(|id| self.messages.get(id).cloned())
            .collect())
    }

    async fn lookup_source_urls_bulk(
        &self,
        destination_urls: &[String],
    ) -> Result<Vec<SfsMapping>, Report> {
        self.lookup_batches_seen
            .lock()
            .expect("lock lookup batches")
            .push(destination_urls.to_vec());

        Ok(self
            .mappings
            .iter()
            .filter(|mapping| destination_urls.contains(&mapping.destination))
            .cloned()
            .collect())
    }

    async fn bulk_update_message_html(&self, updates: &[MessageHtmlUpdate]) -> Result<u64, Report> {
        self.update_batches_seen
            .lock()
            .expect("lock update batches")
            .push(updates.to_vec());

        Ok(self
            .forced_rows_affected
            .unwrap_or_else(|| u64::try_from(updates.len()).expect("usize fits u64")))
    }
}

#[test]
fn sfs_url_regex_compiles_and_extracts_matching_urls() {
    assert!(SFS_URL_REGEX.is_some());

    let html = r#"
        <div>
            <img src="https://static-file-service.macro.com/file/aaa-111" alt="one">
            <img src="https://cdn.example.com/regular.png" alt="ignore">
            <a href='http://localhost:8100/static-file-service/file/bbb-222?v=1'>link</a>
            <img src="https://static-file-service.macro.com/file/aaa-111" alt="dup">
        </div>
    "#;

    let urls = extract_sfs_urls(html);
    assert_eq!(
        urls,
        vec![
            "https://static-file-service.macro.com/file/aaa-111",
            "http://localhost:8100/static-file-service/file/bbb-222?v=1",
            "https://static-file-service.macro.com/file/aaa-111",
        ]
    );
    assert!(extract_sfs_urls("<p>no static files here</p>").is_empty());
}

#[test]
fn restored_source_url_stays_inside_its_attribute() {
    let html = r#"<img src="https://static-file-service.example/file/1" alt="logo">"#;

    let restored = restore_source_url(
        html,
        "https://static-file-service.example/file/1",
        r#"https://images.example/a "quoted".png?w=1&h=2"#,
    );

    assert_eq!(
        restored,
        r#"<img src="https://images.example/a &quot;quoted&quot;.png?w=1&amp;h=2" alt="logo">"#
    );
}

#[test]
fn compute_message_reversal_counts_reversed_and_missing_urls() {
    let sfs_found = "https://static-file-service.macro.com/file/1";
    let sfs_missing = "https://static-file-service.macro.com/file/2";
    let html =
        format!(r#"<img src="{sfs_found}"><img src="{sfs_missing}"><img src="{sfs_found}">"#);
    let urls = extract_sfs_urls(&html);
    let mappings = HashMap::from([(sfs_found, r#"https://origin.example/img?a=1&b="2""#)]);

    let reversal = compute_message_reversal(&html, &urls, &mappings);
    assert_eq!(reversal.urls_reversed, 2);
    assert_eq!(reversal.urls_not_found, 1);
    assert_eq!(
        reversal.new_html,
        format!(
            r#"<img src="https://origin.example/img?a=1&amp;b=&quot;2&quot;"><img src="{sfs_missing}"><img src="https://origin.example/img?a=1&amp;b=&quot;2&quot;">"#
        )
    );
}

#[test]
fn batch_size_and_offset_defaults_and_bounds() {
    assert_eq!(BatchSize::DEFAULT.get(), 10);
    assert_eq!(
        resolve_batch_size(None, None).expect("default batch").get(),
        10
    );
    assert_eq!(
        resolve_batch_size(None, Some("1"))
            .expect("min batch")
            .get(),
        1
    );
    assert_eq!(
        resolve_batch_size(None, Some("1000"))
            .expect("max batch")
            .get(),
        1000
    );
    assert!(resolve_batch_size(None, Some("0")).is_err());
    assert!(resolve_batch_size(None, Some("1001")).is_err());
    assert!(resolve_batch_size(None, Some("-5")).is_err());
    assert!(resolve_batch_size(None, Some("not-a-number")).is_err());

    assert_eq!(resolve_offset(None, None).expect("default offset"), 0);
    assert_eq!(resolve_offset(Some(25), Some("99")).expect("cli wins"), 25);
    assert_eq!(resolve_offset(None, Some("42")).expect("env offset"), 42);
    assert_eq!(resolve_offset(None, Some("0")).expect("zero offset"), 0);
    assert!(resolve_offset(None, Some("-1")).is_err());
    assert!(resolve_offset(None, Some("abc")).is_err());
}

#[test]
fn scope_resolution_and_execute_scope_guard() {
    let u1 = Uuid::now_v7();
    let u2 = Uuid::now_v7();

    assert!(validate_execute_scope_presence(Mode::DryRun, &[], false, false).is_ok());
    assert!(validate_execute_scope_presence(Mode::Execute, &[u1], false, false).is_ok());
    assert!(validate_execute_scope_presence(Mode::Execute, &[], true, false).is_ok());
    assert!(validate_execute_scope_presence(Mode::Execute, &[], false, true).is_ok());
    assert!(matches!(
        validate_execute_scope_presence(Mode::Execute, &[], false, false),
        Err(TargetRefusal::ExecuteRequiresExplicitScope)
    ));

    // CLI --link-id deduplicates preserving order and overrides LINK_IDS.
    assert_eq!(
        resolve_scope(&[u1, u2, u1], false, Some("ignored")).expect("cli link ids"),
        LinkScope::Links(vec![u1, u2])
    );

    // CLI --all-links overrides LINK_IDS.
    assert_eq!(
        resolve_scope(&[], true, Some("ignored")).expect("cli all links"),
        LinkScope::AllLinks
    );

    // Fallback to LINK_IDS when neither flag is passed.
    let env_raw = format!(
        " {} , {} , {} ",
        u1.hyphenated(),
        u2.hyphenated(),
        u1.hyphenated()
    );
    assert_eq!(
        resolve_scope(&[], false, Some(&env_raw)).expect("env link ids"),
        LinkScope::Links(vec![u1, u2])
    );

    // Invalid or empty LINK_IDS fails closed without echoing raw value.
    for bad in [
        "",
        "   ",
        ",",
        "not-a-uuid",
        &format!("{},", u1.hyphenated()),
    ] {
        let err = parse_link_ids_env(bad).expect_err(bad);
        assert_eq!(err, ConfigError::InvalidLinkIds);
        if !bad.is_empty() && !bad.trim().is_empty() && bad != "," {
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

#[tokio::test]
async fn dry_run_scans_and_reports_without_writing() {
    let m1 = Uuid::now_v7();
    let m2 = Uuid::now_v7();
    let m3 = Uuid::now_v7();
    let sfs_found = "https://static-file-service.macro.com/file/111";
    let sfs_missing = "https://static-file-service.macro.com/file/222";

    let mut store = FakeReverseSfsStore {
        all_message_ids: vec![m1, m2, m3],
        mappings: vec![SfsMapping {
            source: r#"https://origin.example/a "quoted".png?x=1&y=2"#.to_owned(),
            destination: sfs_found.to_owned(),
        }],
        ..Default::default()
    };
    store.messages.insert(
        m1,
        MessageRow {
            id: m1,
            body_html_sanitized: Some(format!(
                r#"<img src="{sfs_found}"><img src="{sfs_missing}">"#
            )),
        },
    );
    store.messages.insert(
        m2,
        MessageRow {
            id: m2,
            body_html_sanitized: Some(format!(r#"<img src="{sfs_missing}">"#)),
        },
    );
    store.messages.insert(
        m3,
        MessageRow {
            id: m3,
            body_html_sanitized: Some("<p>plain html</p>".to_owned()),
        },
    );

    let request = ReverseSfsRequest {
        environment: Environment::Local,
        mode: Mode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        scope: LinkScope::AllLinks,
        batch_size: BatchSize::try_new(2).expect("valid batch"),
        offset: 0,
    };

    let mut progress_count = 0usize;
    let report = run_reverse_sfs(&store, request, |_| progress_count += 1)
        .await
        .expect("dry-run succeeds");

    assert_eq!(report.mode, Mode::DryRun);
    assert_eq!(report.scope, ScopeKind::AllLinks);
    assert_eq!(report.link_count, None);
    assert_eq!(report.total_messages, 3);
    assert_eq!(report.messages_scanned, 3);
    assert_eq!(report.messages_with_sfs_urls, 2);
    assert_eq!(report.messages_would_update, 1);
    assert_eq!(report.messages_updated, 0);
    assert_eq!(report.urls_reversed, 1);
    assert_eq!(report.urls_not_found, 2);
    assert_eq!(report.outcome(), Outcome::Success);
    assert_eq!(progress_count, 2);
    assert!(
        store
            .update_batches_seen
            .lock()
            .expect("lock updates")
            .is_empty()
    );
}

#[tokio::test]
async fn execute_persists_escaped_html_and_applies_offset_only_to_first_link() {
    let link_a = Uuid::now_v7();
    let link_b = Uuid::now_v7();
    let skipped_msg = Uuid::now_v7();
    let missing_row_id = Uuid::now_v7();
    let msg_a2 = Uuid::now_v7();
    let msg_b1 = Uuid::now_v7();

    let sfs_a = "https://static-file-service.macro.com/file/aaa";
    let sfs_b = "https://static-file-service.macro.com/file/bbb";

    let mut store = FakeReverseSfsStore {
        mappings: vec![
            SfsMapping {
                source: r#"https://origin.example/a"1.png"#.to_owned(),
                destination: sfs_a.to_owned(),
            },
            SfsMapping {
                source: "https://origin.example/b.png?x=1&y=2".to_owned(),
                destination: sfs_b.to_owned(),
            },
        ],
        ..Default::default()
    };
    store
        .link_messages
        .insert(link_a, vec![skipped_msg, missing_row_id, msg_a2]);
    store.link_messages.insert(link_b, vec![msg_b1]);
    store.messages.insert(
        skipped_msg,
        MessageRow {
            id: skipped_msg,
            body_html_sanitized: Some(format!(r#"<img src="{sfs_a}">"#)),
        },
    );
    store.messages.insert(
        msg_a2,
        MessageRow {
            id: msg_a2,
            body_html_sanitized: Some(format!(r#"<img src="{sfs_a}">"#)),
        },
    );
    store.messages.insert(
        msg_b1,
        MessageRow {
            id: msg_b1,
            body_html_sanitized: Some(format!(r#"<img src="{sfs_b}">"#)),
        },
    );

    let request = ReverseSfsRequest {
        environment: Environment::Local,
        mode: Mode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        scope: LinkScope::Links(vec![link_a, link_b]),
        batch_size: BatchSize::try_new(1).expect("batch size 1"),
        offset: 1,
    };

    let report = run_reverse_sfs(&store, request, |_| {})
        .await
        .expect("execute succeeds");

    assert_eq!(report.mode, Mode::Execute);
    assert_eq!(report.scope, ScopeKind::Links);
    assert_eq!(report.link_count, Some(2));
    assert_eq!(report.total_messages, 4);
    assert_eq!(report.messages_scanned, 2);
    assert_eq!(report.messages_would_update, 2);
    assert_eq!(report.messages_updated, 2);
    assert_eq!(report.urls_reversed, 2);
    assert_eq!(report.urls_not_found, 0);
    assert_eq!(report.outcome(), Outcome::Success);

    let updates: Vec<MessageHtmlUpdate> = store
        .update_batches_seen
        .lock()
        .expect("lock updates")
        .iter()
        .flatten()
        .cloned()
        .collect();
    assert_eq!(
        updates,
        vec![
            MessageHtmlUpdate {
                id: msg_a2,
                body_html_sanitized: r#"<img src="https://origin.example/a&quot;1.png">"#
                    .to_owned(),
            },
            MessageHtmlUpdate {
                id: msg_b1,
                body_html_sanitized: r#"<img src="https://origin.example/b.png?x=1&amp;y=2">"#
                    .to_owned(),
            },
        ]
    );
}

#[tokio::test]
async fn execute_returns_partial_failure_when_update_affects_fewer_rows() {
    let m1 = Uuid::now_v7();
    let m2 = Uuid::now_v7();
    let sfs = "https://static-file-service.macro.com/file/partial";

    let mut store = FakeReverseSfsStore {
        all_message_ids: vec![m1, m2],
        mappings: vec![SfsMapping {
            source: "https://origin.example/p.png".to_owned(),
            destination: sfs.to_owned(),
        }],
        forced_rows_affected: Some(1),
        ..Default::default()
    };
    for id in [m1, m2] {
        store.messages.insert(
            id,
            MessageRow {
                id,
                body_html_sanitized: Some(format!(r#"<img src="{sfs}">"#)),
            },
        );
    }

    let request = ReverseSfsRequest {
        environment: Environment::Local,
        mode: Mode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        scope: LinkScope::AllLinks,
        batch_size: BatchSize::DEFAULT,
        offset: 0,
    };

    let report = run_reverse_sfs(&store, request, |_| {})
        .await
        .expect("run partial");
    assert_eq!(report.messages_would_update, 2);
    assert_eq!(report.messages_updated, 1);
    assert_eq!(report.outcome(), Outcome::PartialFailure);
}
