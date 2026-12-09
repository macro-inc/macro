use super::*;

#[test]
fn accepts_loopback_postgres_urls_and_builds_explicit_connect_options() {
    for (url, expected_host, expected_port, expected_db, expected_ssl) in [
        (
            "postgres://user:password@localhost:5432/macrodb",
            "localhost",
            5432,
            "macrodb",
            PgSslMode::Prefer,
        ),
        (
            "postgresql://user@LOCALHOST/macrodb?sslmode=disable",
            "localhost",
            5432,
            "macrodb",
            PgSslMode::Disable,
        ),
        (
            "postgres://user:p%40ss@127.0.0.1:5433/local_db?sslmode=prefer",
            "127.0.0.1",
            5433,
            "local_db",
            PgSslMode::Prefer,
        ),
        (
            "postgres://user:password@127.0.0.2/macrodb",
            "127.0.0.2",
            5432,
            "macrodb",
            PgSslMode::Prefer,
        ),
        (
            "postgres://user:password@[::1]:5434/macrodb",
            "::1",
            5434,
            "macrodb",
            PgSslMode::Prefer,
        ),
    ] {
        let target = parse_local_database_options(url).expect(url);
        assert_eq!(target.host(), expected_host, "{url}");
        assert_eq!(target.port(), expected_port, "{url}");
        assert_eq!(target.database(), expected_db, "{url}");

        let options = target.into_options();
        assert_eq!(options.get_host(), expected_host, "{url}");
        assert_eq!(options.get_port(), expected_port, "{url}");
        assert_eq!(options.get_database(), Some(expected_db), "{url}");
        assert!(options.get_socket().is_none(), "{url}");
        assert_eq!(
            format!("{:?}", options.get_ssl_mode()),
            format!("{expected_ssl:?}"),
            "{url}"
        );
    }
}

#[test]
fn rejects_non_loopback_and_malformed_urls_without_echoing_secrets() {
    let secret = "super-secret-placeholder-98765";
    for bad_url in [
        "".to_owned(),
        format!(" postgres://user:{secret}@localhost:5432/macrodb"),
        format!("postgres://user:{secret}@localhost:5432/macrodb\n"),
        format!("postgres://user:{secret}@localhost:5432/macrodb\0"),
        format!("postgres://user:{secret}%00@localhost:5432/macrodb"),
        format!("postgres://user%00:{secret}@localhost:5432/macrodb"),
        format!("postgres://user:{secret}@localhost:5432/macro%00db"),
        format!("https://user:{secret}@localhost:5432/macrodb"),
        format!("mysql://user:{secret}@localhost:5432/macrodb"),
        format!(
            "postgres://user:{secret}@macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb"
        ),
        format!(
            "postgres://user:{secret}@macro-db-prod.example.us-east-1.rds.amazonaws.com/macrodb"
        ),
        format!("postgres://user:{secret}@0.0.0.0:5432/macrodb"),
        format!("postgres://user:{secret}@10.0.0.1:5432/macrodb"),
        format!("postgres://user:{secret}@169.254.169.254:5432/macrodb"),
        format!("postgres://user:{secret}@[::]:5432/macrodb"),
        format!("postgres://user:{secret}@[::ffff:127.0.0.1]:5432/macrodb"),
        format!("postgres://user:{secret}@localhost.localdomain:5432/macrodb"),
        format!("postgres://user:{secret}@localhost.example.org:5432/macrodb"),
        format!("postgres://user:{secret}@localhost.:5432/macrodb"),
        format!("postgres://user:{secret}@localhost,macro-db-prod.example.org:5432/macrodb"),
        "postgres:///macrodb".to_owned(),
        format!("postgres://user:{secret}@localhost:0/macrodb"),
        "postgres://localhost:5432/macrodb".to_owned(),
        format!("postgres://user:{secret}@localhost:5432/"),
        format!("postgres://user:{secret}@localhost:5432/macro/db"),
        format!("postgres://user:{secret}@localhost:5432/macrodb#frag-{secret}"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?host=macro-db-prod.example.org"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?hostaddr=10.0.0.1"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?options=-c+search_path%3Dother"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?sslmode=require"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?sslmode=verify-full"),
        format!("postgres://user:{secret}@localhost:5432/macrodb?sslmode=disable&sslmode=prefer"),
    ] {
        let Err(refusal) = parse_local_database_options(&bad_url) else {
            panic!("unexpectedly accepted database URL: {bad_url}");
        };
        let rendered = refusal.to_string();
        assert!(!rendered.contains(secret), "{rendered}");
    }
}

#[test]
fn resolve_local_database_enforces_precedence_and_refuses_pg_overrides() {
    let default_target = resolve_local_database(None, Vec::new()).expect("default local target");
    assert_eq!(default_target.host(), "localhost");
    assert_eq!(default_target.port(), 5432);
    assert_eq!(default_target.database(), "macrodb");

    let env_target = resolve_local_database(
        None,
        vec![(
            OsString::from("DATABASE_URL"),
            OsString::from("postgres://user:password@127.0.0.1:5433/dev_local"),
        )],
    )
    .expect("loopback DATABASE_URL");
    assert_eq!(env_target.host(), "127.0.0.1");
    assert_eq!(env_target.port(), 5433);
    assert_eq!(env_target.database(), "dev_local");

    let cli_wins = resolve_local_database(
        Some("postgres://user:password@[::1]:5435/explicit"),
        vec![(
            OsString::from("DATABASE_URL"),
            OsString::from("postgres://user:secret@macro-db-prod.example.invalid/macrodb"),
        )],
    )
    .expect("explicit local --database-url overrides ambient DATABASE_URL");
    assert_eq!(cli_wins.host(), "::1");
    assert_eq!(cli_wins.port(), 5435);
    assert_eq!(cli_wins.database(), "explicit");

    let remote_env = resolve_local_database(
        None,
        vec![(
            OsString::from("DATABASE_URL"),
            OsString::from(
                "postgres://user:secret-env-value@macro-db-prod.example.invalid/macrodb",
            ),
        )],
    );
    let Err(refusal) = remote_env else {
        panic!("remote DATABASE_URL must be refused");
    };
    assert_eq!(refusal, TargetRefusal::NonLoopbackHost);
    assert!(!refusal.to_string().contains("secret-env-value"));

    for key in [
        "PGHOST",
        "PGHOSTADDR",
        "PGPORT",
        "PGUSER",
        "PGPASSWORD",
        "PGPASSFILE",
        "PGOPTIONS",
        "PGSSLCERT",
        "PGSSLKEY",
        "PGSSLROOTCERT",
        "PGSSLMODE",
        "PG_FUTURE_SETTING",
        "LOG_SENSITIVE_BODIES",
    ] {
        let result = resolve_local_database(
            Some("postgres://user:password@localhost:5432/macrodb"),
            vec![(OsString::from(key), OsString::from("secret-override-value"))],
        );
        let Err(refusal) = result else {
            panic!("ambient override {key} must be refused");
        };
        let rendered = refusal.to_string();
        assert!(rendered.contains(key), "{rendered}");
        assert!(!rendered.contains("secret-override-value"), "{rendered}");
    }
}

#[test]
fn subscriber_keeps_sqlx_and_third_party_targets_disabled() {
    let filter = EnvFilter::new("trace,sqlx=trace,sqlx::query=trace,hyper_util=trace");
    tracing::subscriber::with_default(subscriber(filter, std::io::sink), || {
        assert!(!tracing::enabled!(
            target: "sqlx::query", tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "hyper_util::client", tracing::Level::TRACE
        ));
        assert!(tracing::enabled!(tracing::Level::INFO));
    });
}
