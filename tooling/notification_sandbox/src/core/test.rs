use std::{
    ffi::OsString, num::NonZeroUsize, os::unix::ffi::OsStringExt, process::ExitCode, time::Duration,
};

use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::DeviceEndpoint;

use super::{
    config::{
        DEFAULT_RECIPIENT_EMAIL, Outcome, SandboxSnsConfig, build_device_endpoints,
        minutes_to_duration,
    },
    notification::build_sandbox_notification_request,
    target::{
        DEFAULT_DATABASE_URL, DEFAULT_REDIS_URI, LocalSslMode, SigningSecret, SnsEndpointArn,
        TargetRefusal, ValidatedEmail, parse_local_postgres_url, parse_local_redis_url,
        validate_process_overrides,
    },
};

#[test]
fn parses_valid_loopback_postgres_urls_and_redacts_debug() {
    let default_target = parse_local_postgres_url(DEFAULT_DATABASE_URL).expect("default pg url");
    assert_eq!(default_target.host(), "localhost");
    assert_eq!(default_target.port(), 5432);
    assert_eq!(default_target.database(), "macrodb");
    assert_eq!(default_target.username(), Some("user"));
    assert_eq!(default_target.password(), Some("password"));
    assert_eq!(default_target.ssl_mode(), None);

    let secret = "super-secret-pg-pass";
    let ipv4_target = parse_local_postgres_url(&format!(
        "postgresql://admin:{secret}@127.0.0.42:5433/my%20db?sslmode=disable"
    ))
    .expect("ipv4 loopback pg url");
    assert_eq!(ipv4_target.host(), "127.0.0.42");
    assert_eq!(ipv4_target.port(), 5433);
    assert_eq!(ipv4_target.database(), "my db");
    assert_eq!(ipv4_target.username(), Some("admin"));
    assert_eq!(ipv4_target.password(), Some(secret));
    assert_eq!(ipv4_target.ssl_mode(), Some(LocalSslMode::Disable));

    let debug_output = format!("{ipv4_target:?}");
    assert!(!debug_output.contains(secret));
    assert!(!debug_output.contains("admin"));

    let ipv6_target = parse_local_postgres_url("postgres://[::1]/macrodb?sslmode=require")
        .expect("ipv6 loopback");
    assert_eq!(ipv6_target.host(), "::1");
    assert_eq!(ipv6_target.ssl_mode(), Some(LocalSslMode::Require));
}

#[test]
fn rejects_non_loopback_and_unsafe_postgres_urls_without_echoing_secrets() {
    let secret = "pg-do-not-leak-999";
    let rejected = [
        "",
        " postgres://localhost/macrodb",
        "postgres://localhost/macrodb\n",
        &format!("http://admin:{secret}@localhost/macrodb"),
        &format!("postgres://admin:{secret}@db.prod.internal:5432/macrodb"),
        &format!("postgres://admin:{secret}@10.0.0.1:5432/macrodb"),
        &format!("postgres://admin:{secret}@0.0.0.0:5432/macrodb"),
        &format!("postgres://admin:{secret}@169.254.169.254:5432/macrodb"),
        &format!("postgres://admin:{secret}@2130706433:5432/macrodb"),
        &format!("postgres://admin:{secret}@0x7f000001:5432/macrodb"),
        &format!("postgres://admin:{secret}@localhost,evil.internal:5432/macrodb"),
        &format!("postgres://admin:{secret}@%6cocalhost:5432/macrodb"),
        &format!("postgres://admin:{secret}@localhost:0/macrodb"),
        &format!("postgres://admin:{secret}@localhost:5432/"),
        &format!("postgres://admin:{secret}@localhost:5432/a/b"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb#frag"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?host=evil.internal"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?hostaddr=10.0.0.2"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?service=prod"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?passfile=/etc/passwd"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?pgpassfile=/etc/passwd"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?sslmode=verify-full"),
        &format!("postgres://admin:{secret}@localhost:5432/macrodb?sslmode=disable&sslmode=prefer"),
    ];

    for raw in rejected {
        let Err(err) = parse_local_postgres_url(raw) else {
            panic!("must reject {raw:?}");
        };
        let msg = err.to_string();
        assert!(
            matches!(err, TargetRefusal::InvalidPostgresUrl { .. }),
            "{raw:?} -> {err:?}"
        );
        assert!(!msg.contains(secret), "{raw:?} leaked secret in {msg:?}");
        assert!(
            !msg.contains("evil.internal"),
            "{raw:?} leaked host in {msg:?}"
        );
    }
}

#[test]
fn parses_valid_loopback_redis_urls_and_redacts_debug() {
    let default_target = parse_local_redis_url(DEFAULT_REDIS_URI).expect("default redis url");
    assert_eq!(default_target.host(), "localhost");
    assert_eq!(default_target.port(), 6379);
    assert!(!default_target.tls());
    assert_eq!(default_target.db(), 0);

    let secret = "redis-secret-42";
    let tls_target = parse_local_redis_url(&format!("rediss://default:{secret}@[::1]:6380/3"))
        .expect("ipv6 tls redis url");
    assert_eq!(tls_target.host(), "::1");
    assert_eq!(tls_target.port(), 6380);
    assert!(tls_target.tls());
    assert_eq!(tls_target.db(), 3);
    assert_eq!(tls_target.username(), Some("default"));
    assert_eq!(tls_target.password(), Some(secret));

    let debug_output = format!("{tls_target:?}");
    assert!(!debug_output.contains(secret));
    assert!(!debug_output.contains("default"));
}

#[test]
fn rejects_non_loopback_and_unsafe_redis_urls_without_echoing_secrets() {
    let secret = "redis-do-not-leak-888";
    let rejected = [
        "",
        "redis://localhost:6379 ",
        &format!("http://:{secret}@localhost:6379"),
        &format!("redis://:{secret}@redis.prod.internal:6379/0"),
        &format!("redis://:{secret}@10.0.0.9:6379/0"),
        &format!("redis://:{secret}@0.0.0.0:6379/0"),
        &format!("redis://:{secret}@2130706433:6379/0"),
        &format!("redis://:{secret}@localhost:0/0"),
        &format!("redis://:{secret}@localhost:6379/notanumber"),
        &format!("redis://:{secret}@localhost:6379/0?timeout=1"),
        &format!("redis://:{secret}@localhost:6379/0#frag"),
    ];

    for raw in rejected {
        let Err(err) = parse_local_redis_url(raw) else {
            panic!("must reject {raw:?}");
        };
        let msg = err.to_string();
        assert!(
            matches!(err, TargetRefusal::InvalidRedisUrl { .. }),
            "{raw:?} -> {err:?}"
        );
        assert!(!msg.contains(secret), "{raw:?} leaked secret in {msg:?}");
    }
}

#[test]
fn refuses_ambient_pg_sensitive_logging_and_non_utf8_env_vars() {
    assert!(
        validate_process_overrides([
            (OsString::from("HOME"), OsString::from("/tmp")),
            (
                OsString::from("DATABASE_URL"),
                OsString::from(DEFAULT_DATABASE_URL)
            ),
        ])
        .is_ok()
    );

    for blocked in [
        "PGHOST",
        "PGPASSWORD",
        "PGPASSFILE",
        "PG_CUSTOM",
        "LOG_SENSITIVE_BODIES",
    ] {
        let err = validate_process_overrides([(
            OsString::from(blocked),
            OsString::from("secret-value-never-echo"),
        )])
        .expect_err("must refuse ambient override");
        assert_eq!(
            err,
            TargetRefusal::AmbientOverride {
                name: blocked.to_owned()
            }
        );
        assert!(!err.to_string().contains("secret-value-never-echo"));
    }

    let non_utf8 = OsString::from_vec(vec![0xff, 0xfe]);
    for tracked in ["DATABASE_URL", "REDIS_URI", "URL_SIGNING_HMAC"] {
        let err = validate_process_overrides([(OsString::from(tracked), non_utf8.clone())])
            .expect_err("must refuse non-utf8 tracked env var");
        assert_eq!(err, TargetRefusal::NonUtf8EnvVar { name: tracked });
    }
}

#[test]
fn validates_sns_endpoint_arns() {
    let valid = [
        "arn:aws:sns:us-east-1:123456789012:endpoint/APNS/macro-app/12345678-1234-1234-1234-123456789012",
        "arn:aws:sns:us-west-2:000000000000:endpoint/APNS_SANDBOX/my-app/device-1",
        "arn:aws:sns:eu-central-1:123456789012:endpoint/GCM/device-1",
    ];
    for raw in valid {
        let Ok(arn) = SnsEndpointArn::parse(raw) else {
            panic!("should accept {raw}");
        };
        assert_eq!(arn.as_str(), raw);
    }

    let invalid = [
        "",
        "not-an-arn",
        "arn:aws:s3:us-east-1:123456789012:endpoint/APNS/app/id",
        "arn:aws:sns:us-east-1:123456789012:my-topic",
        "arn:aws:sns::123456789012:endpoint/APNS/app/id",
        "arn:aws:sns:us-east-1::endpoint/APNS/app/id",
        "arn:aws:sns:us-east-1:notdigits:endpoint/APNS/app/id",
        "arn:aws:sns:us-east-1:123456789012:endpoint/",
        "arn:aws:sns:us-east-1:123456789012:endpoint/APNS",
        "arn:aws:sns:us-east-1:123456789012:endpoint/APNS//id",
        "arn:aws:sns:us-east-1:123456789012:endpoint/APNS/app/id with space",
        "arn:aws:sns:us-east-1:123456789012:endpoint/APNS/app/id\n",
    ];
    for raw in invalid {
        assert!(
            matches!(
                SnsEndpointArn::parse(raw),
                Err(TargetRefusal::InvalidSnsEndpointArn { .. })
            ),
            "should reject {raw:?}"
        );
    }
}

#[test]
fn validates_email_and_redacts_signing_secret() {
    let email = ValidatedEmail::parse("Sandbox.User@Example.COM").expect("valid email");
    assert_eq!(email.as_str(), "sandbox.user@example.com");
    assert!(ValidatedEmail::parse("not-an-email").is_err());
    assert!(ValidatedEmail::parse(" user@example.com ").is_err());

    let custom_secret = "hmac-top-secret-value";
    let secret = SigningSecret::from_optional_env(Some(custom_secret));
    assert_eq!(secret.as_bytes(), custom_secret.as_bytes());
    let debug = format!("{secret:?}");
    assert!(!debug.contains(custom_secret));
    assert!(debug.contains("REDACTED"));
}

#[test]
fn builds_mock_and_real_device_endpoints_and_notification_request() {
    let user_id = MacroUserIdStr::try_from_email(DEFAULT_RECIPIENT_EMAIL).expect("valid recipient");
    let two = NonZeroUsize::new(2).expect("non-zero");

    let mock_map = build_device_endpoints(&user_id, &SandboxSnsConfig::Mock, two);
    let mock_endpoints = mock_map.get(&user_id).expect("recipient entry");
    assert_eq!(mock_endpoints.len(), 2);
    assert!(matches!(
        &mock_endpoints[0],
        DeviceEndpoint::Ios(arn) if arn.ends_with("/endpoint-1")
    ));
    assert!(matches!(
        &mock_endpoints[1],
        DeviceEndpoint::Ios(arn) if arn.ends_with("/endpoint-2")
    ));

    let real_arn =
        SnsEndpointArn::parse("arn:aws:sns:us-east-1:123456789012:endpoint/APNS/macro/device-1")
            .expect("valid arn");
    let real_map = build_device_endpoints(
        &user_id,
        &SandboxSnsConfig::Real {
            endpoint_arns: vec![real_arn.clone()],
        },
        NonZeroUsize::new(1).expect("non-zero"),
    );
    let real_endpoints = real_map.get(&user_id).expect("recipient entry");
    assert_eq!(real_endpoints.len(), 1);
    assert!(matches!(
        &real_endpoints[0],
        DeviceEndpoint::Ios(arn) if arn == real_arn.as_str()
    ));

    let _request = build_sandbox_notification_request(&user_id).expect("builds notification");
}

#[test]
fn maps_minutes_and_outcomes_cleanly() {
    assert_eq!(minutes_to_duration(30), Duration::from_secs(1800));
    assert_eq!(minutes_to_duration(u64::MAX), Duration::from_secs(u64::MAX));

    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
