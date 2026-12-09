use super::*;

#[test]
fn validates_table_name_agreement_with_selected_environment() {
    assert!(validate_table_for_env(Environment::Local, "connection-gateway-table").is_ok());
    assert!(validate_table_for_env(Environment::Local, "connection-gateway-table-local").is_ok());
    assert!(
        validate_table_for_env(Environment::Develop, "connection-gateway-table-dev-f2b369a")
            .is_ok()
    );
    assert!(
        validate_table_for_env(
            Environment::Production,
            "connection-gateway-table-prod-b7d67f7"
        )
        .is_ok()
    );

    for (env, bad_table) in [
        (Environment::Local, ""),
        (Environment::Local, "my-table"),
        (Environment::Local, "connection-gateway-table-dev-f2b369a"),
        (Environment::Local, "connection-gateway-table-prod-b7d67f7"),
        (Environment::Local, " connection-gateway-table"),
        (Environment::Develop, ""),
        (Environment::Develop, "connection-gateway-table"),
        (Environment::Develop, "connection-gateway-table-local"),
        (Environment::Develop, "connection-gateway-table-dev"),
        (Environment::Develop, "connection-gateway-table-dev-f2b369"),
        (
            Environment::Develop,
            "connection-gateway-table-dev-f2b369aa",
        ),
        (Environment::Develop, "connection-gateway-table-dev-F2B369A"),
        (Environment::Develop, "connection-gateway-table-dev-prod123"),
        (
            Environment::Develop,
            "connection-gateway-table-prod-b7d67f7",
        ),
        (Environment::Production, "connection-gateway-table"),
        (Environment::Production, "connection-gateway-table-local"),
        (Environment::Production, "connection-gateway-table-prod"),
        (
            Environment::Production,
            "connection-gateway-table-dev-f2b369a",
        ),
        (
            Environment::Production,
            "connection-gateway-table-prod-B7D67F7",
        ),
    ] {
        assert!(
            validate_table_for_env(env, bad_table).is_err(),
            "expected error for env={env}, table={bad_table:?}"
        );
    }
}

#[test]
fn resolves_table_name_precedence_and_defaults() {
    assert_eq!(
        resolve_table_name(Environment::Local, None, None).expect("local default"),
        "connection-gateway-table"
    );
    assert_eq!(
        resolve_table_name(
            Environment::Local,
            None,
            Some("connection-gateway-table-local")
        )
        .expect("local env var"),
        "connection-gateway-table-local"
    );
    assert_eq!(
        resolve_table_name(
            Environment::Develop,
            Some("connection-gateway-table-dev-f2b369a"),
            Some("connection-gateway-table-prod-b7d67f7"),
        )
        .expect("cli flag overrides env var"),
        "connection-gateway-table-dev-f2b369a"
    );

    assert!(resolve_table_name(Environment::Develop, None, None).is_err());
    assert!(resolve_table_name(Environment::Production, None, None).is_err());
    assert!(
        resolve_table_name(
            Environment::Develop,
            None,
            Some("connection-gateway-table-prod-b7d67f7"),
        )
        .is_err()
    );
}

#[test]
fn local_endpoint_resolution_requires_loopback_or_local_container_host() {
    assert_eq!(
        resolve_local_endpoint(Some("http://localhost:4566/"), None, None)
            .expect("localhost localstack"),
        "http://localhost:4566"
    );
    assert_eq!(
        resolve_local_endpoint(None, Some("http://127.0.0.1:8000"), None).expect("loopback v4"),
        "http://127.0.0.1:8000"
    );
    assert_eq!(
        resolve_local_endpoint(None, None, Some("http://[::1]:8000")).expect("loopback v6"),
        "http://[::1]:8000"
    );
    assert_eq!(
        resolve_local_endpoint(
            Some("http://localstack:4566"),
            Some("http://localstack:4566/"),
            None,
        )
        .expect("matching endpoints"),
        "http://localstack:4566"
    );

    assert!(resolve_local_endpoint(None, None, None).is_err());
    assert!(
        resolve_local_endpoint(
            Some("http://localhost:4566"),
            Some("http://localhost:8000"),
            None,
        )
        .is_err()
    );
    for remote in [
        "https://dynamodb.us-east-1.amazonaws.com",
        "http://localhost.example.com:8000",
        "http://user:pass@localhost:8000",
        "http://localhost:8000?foo=bar",
        "ftp://localhost:8000",
    ] {
        assert!(
            resolve_local_endpoint(Some(remote), None, None).is_err(),
            "expected rejection for {remote}"
        );
    }
}

#[test]
fn process_override_guard_blocks_local_endpoint_vars_for_dev_and_prod() {
    assert!(
        check_process_overrides(
            Environment::Local,
            [
                OsString::from("LOCAL_AWS_URL"),
                OsString::from("AWS_ENDPOINT_URL")
            ],
        )
        .is_ok()
    );
    assert!(
        check_process_overrides(Environment::Local, [OsString::from("LOG_SENSITIVE_BODIES")])
            .is_err()
    );

    for env in [Environment::Develop, Environment::Production] {
        assert!(check_process_overrides(env, [OsString::from("AWS_PROFILE")]).is_ok());
        for forbidden in [
            "LOCAL_AWS_URL",
            "AWS_ENDPOINT_URL",
            "AWS_ENDPOINT_URL_DYNAMODB",
            "LOG_SENSITIVE_BODIES",
        ] {
            assert!(
                check_process_overrides(env, [OsString::from(forbidden)]).is_err(),
                "expected {forbidden} to be rejected for {env}"
            );
        }
    }
}

#[test]
fn decode_item_handles_complete_partial_and_malformed_rows() {
    let full = HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S("#document#abc".to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S("conn-1".to_owned())),
        (
            "entity_type".to_owned(),
            AttributeValue::S("document".to_owned()),
        ),
        (
            "created_at".to_owned(),
            AttributeValue::N("1000".to_owned()),
        ),
        ("last_ping".to_owned(), AttributeValue::N("2000".to_owned())),
    ]);
    assert_eq!(
        decode_item(&full),
        Some(ConnectionRecord {
            key: ConnectionKey {
                pk: "#document#abc".to_owned(),
                sk: "conn-1".to_owned(),
            },
            entity_type: "document".to_owned(),
            created_at: 1000,
            last_ping: Some(2000),
        })
    );

    let minimal = HashMap::from([
        ("PK".to_owned(), AttributeValue::S("#user#u1".to_owned())),
        ("SK".to_owned(), AttributeValue::S("conn-2".to_owned())),
    ]);
    assert_eq!(
        decode_item(&minimal),
        Some(ConnectionRecord {
            key: ConnectionKey {
                pk: "#user#u1".to_owned(),
                sk: "conn-2".to_owned(),
            },
            entity_type: "unknown".to_owned(),
            created_at: 0,
            last_ping: None,
        })
    );

    let missing_sk = HashMap::from([("PK".to_owned(), AttributeValue::S("#user#u1".to_owned()))]);
    assert_eq!(decode_item(&missing_sk), None);
}

#[test]
fn subscriber_blocks_aws_sdk_trace_targets() {
    let filter = EnvFilter::new(
        "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_dynamodb=trace,hyper_util=trace",
    );
    tracing::subscriber::with_default(subscriber(filter, std::io::sink), || {
        assert!(!tracing::enabled!(
            target: "aws_smithy_runtime::client::orchestrator::http",
            tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "aws_sdk_dynamodb::operation::scan",
            tracing::Level::TRACE
        ));
        assert!(!tracing::enabled!(
            target: "hyper_util::client",
            tracing::Level::TRACE
        ));
        assert!(tracing::enabled!(tracing::Level::INFO));
    });
}
