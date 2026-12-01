use super::*;
use crate::domain::model::ForbiddenReason;
use connectors::fake::{FakeConnection, FakeConnectors};
use serde_json::json;
#[path = "../../../test_support.rs"]
mod support;

fn linear() -> &'static str {
    "linear"
}

#[tokio::test(start_paused = true)]
async fn rate_limit_holds_the_shared_account_and_retries() {
    let mut limited = support::answer(StatusCode::TOO_MANY_REQUESTS, json!({"limited":true}));
    limited
        .headers
        .insert(http::header::RETRY_AFTER, "10".parse().unwrap());
    let (_, service) = support::connected(
        "linear",
        vec![
            limited,
            support::ok(json!({"ok":true})),
            support::ok(json!({"ok":true})),
        ],
    );
    let connections = Connections::new(service, linear(), Duration::from_secs(1));
    let user = support::user();
    let a = connections.open(&user).await.unwrap();
    let b = connections.open(&user).await.unwrap();
    assert!(Arc::ptr_eq(&a.pacer, &b.pacer));
    let started = Instant::now();
    assert_eq!(
        a.read(Method::POST, "https://api.linear.app/graphql", None)
            .await
            .unwrap(),
        json!({"ok":true})
    );
    assert_eq!(Instant::now() - started, Duration::from_secs(10));
    b.read(Method::POST, "https://api.linear.app/graphql", None)
        .await
        .unwrap();
    assert_eq!(Instant::now() - started, Duration::from_secs(11));
}

#[tokio::test]
async fn reads_go_through_the_users_connection_to_the_fixed_url() {
    let (fake, service) = support::connected("linear", vec![support::ok(json!({"ok":true}))]);
    let connections = Connections::new(service, linear(), Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();
    session
        .read(
            Method::POST,
            "https://api.linear.app/graphql",
            Some(&json!({"query":"query { viewer { id } }"})),
        )
        .await
        .unwrap();

    let calls = fake.api_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, Method::POST);
    assert_eq!(calls[0].url, "https://api.linear.app/graphql");
    assert_eq!(
        support::bodies(&fake),
        vec![Some(json!({"query":"query { viewer { id } }"}))]
    );
}

#[tokio::test]
async fn forbidden_answers_are_not_retried() {
    let (fake, service) = support::connected(
        "linear",
        vec![support::answer(StatusCode::FORBIDDEN, json!({}))],
    );
    let connections = Connections::new(service, linear(), Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();
    assert!(matches!(
        session
            .read(Method::POST, "https://api.linear.app/graphql", None)
            .await,
        Err(TrackerError::Forbidden { status: 403, .. })
    ));
    assert_eq!(fake.api_calls().len(), 1);
}

async fn not_connected(fake: FakeConnectors) -> bool {
    let connections = Connections::new(Arc::new(fake.build()), linear(), Duration::ZERO);
    matches!(
        connections.open(&support::user()).await,
        Err(TrackerError::NotConnected)
    )
}

/// Opening reads only what the connectors services decide: anything but a
/// usable connection that provides the app's API is "not connected".
#[tokio::test]
async fn only_a_usable_connection_with_api_access_opens() {
    let user = support::user();

    assert!(not_connected(FakeConnectors::new().with_catalog_app("linear")).await);
    assert!(
        not_connected(
            FakeConnectors::new().with_connection(&user, FakeConnection::app("linear").disabled())
        )
        .await
    );
    assert!(
        not_connected(
            FakeConnectors::new()
                .with_connection(&user, FakeConnection::app("linear").needs_reauth())
        )
        .await
    );
    // A flagged user whose Connect app is tools-only has no API access.
    assert!(
        not_connected(
            FakeConnectors::new()
                .with_connect_app("linear", false)
                .with_macro_connect_enabled(&user)
                .with_connection(&user, FakeConnection::app("linear"))
        )
        .await
    );
    // An overlaid app's native server never gives API access.
    assert!(
        not_connected(
            FakeConnectors::new()
                .with_overlay("linear", "https://mcp.linear.app/mcp")
                .with_connection(&user, FakeConnection::app("linear"))
        )
        .await
    );

    // A flagged user's Connect app with API access opens.
    let connect = FakeConnectors::new()
        .with_connect_app("linear", true)
        .with_macro_connect_enabled(&user)
        .with_connection(&user, FakeConnection::app("linear"));
    let connections = Connections::new(Arc::new(connect.build()), linear(), Duration::ZERO);
    assert!(connections.open(&user).await.is_ok());
}

#[tokio::test]
async fn a_refusal_keeps_only_a_typed_reason_never_the_body() {
    let (_, service) = support::connected(
        "linear",
        vec![
            support::answer(
                StatusCode::FORBIDDEN,
                json!({"category": "MISSING_SCOPES", "message": "scope crm.objects.deals.read"}),
            ),
            support::answer(
                StatusCode::FORBIDDEN,
                json!({"message": "Ada Lovelace may not read this project"}),
            ),
        ],
    );
    let connections = Connections::new(service, linear(), Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();
    let first = session
        .read(Method::POST, "https://api.linear.app/graphql", None)
        .await;
    assert!(
        matches!(
            first,
            Err(TrackerError::Forbidden {
                status: 403,
                reason: ForbiddenReason::MissingScopes
            })
        ),
        "{first:?}"
    );
    let second = session
        .read(Method::POST, "https://api.linear.app/graphql", None)
        .await;
    let error = second.unwrap_err();
    assert!(matches!(
        error,
        TrackerError::Forbidden {
            status: 403,
            reason: ForbiddenReason::Other
        }
    ));
    // Nothing the provider wrote about who may read what reaches a log.
    assert!(!format!("{error:?} {error}").contains("Ada"));
}

fn bytes(status: StatusCode, body: &[u8], content_type: &str) -> connectors::ApiBytesResponse {
    let mut headers = HeaderMap::new();
    headers.insert(http::header::CONTENT_TYPE, content_type.parse().unwrap());
    connectors::ApiBytesResponse {
        status,
        headers,
        body: body.to_vec(),
        over_limit: false,
    }
}

#[tokio::test]
async fn a_download_keeps_the_body_byte_for_byte_with_its_type() {
    let pdf = b"%PDF-1.7\n\xff\xfe\x00\x80".to_vec();
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn([bytes(
                StatusCode::OK,
                &pdf,
                "application/pdf",
            )]),
        );
    let connections = Connections::new(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();

    let download = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/f1?alt=media",
            "*/*",
            1024,
        )
        .await
        .unwrap();

    assert_eq!(download.bytes, pdf);
    assert_eq!(download.content_type.as_deref(), Some("application/pdf"));
    let calls = fake.api_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].headers[http::header::ACCEPT], "*/*");
}

#[tokio::test]
async fn a_download_longer_than_its_limit_is_dropped_unread() {
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn([bytes(
                StatusCode::OK,
                &[7; 11],
                "application/octet-stream",
            )]),
        );
    let connections = Connections::new(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();

    let download = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/f1?alt=media",
            "*/*",
            10,
        )
        .await
        .unwrap();

    assert!(download.over_limit);
    assert!(download.bytes.is_empty());
    // Over the limit is a size, not a failure worth retrying.
    assert_eq!(fake.api_calls().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_google_403_rate_limit_is_held_and_retried() {
    let limited = bytes(
        StatusCode::FORBIDDEN,
        br#"{"error":{"code":403,"errors":[{"domain":"usageLimits","reason":"userRateLimitExceeded"}]}}"#,
        "application/json",
    );
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn([
                limited.clone(),
                limited,
                bytes(StatusCode::OK, b"done", "text/markdown"),
            ]),
        );
    let connections = Connections::new(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();
    let started = Instant::now();

    let download = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/d1/export",
            "text/markdown",
            1024,
        )
        .await
        .unwrap();

    assert_eq!(download.bytes, b"done");
    // Exponential holds of 1 s, then 2 s.
    assert_eq!(Instant::now() - started, Duration::from_secs(3));
    assert_eq!(fake.api_calls().len(), 3);
}

#[tokio::test]
async fn a_google_scope_refusal_is_typed_as_missing_scopes() {
    let (_, service) = support::connected(
        "google_drive",
        vec![support::answer(
            StatusCode::FORBIDDEN,
            json!({"error":{"code":403,"errors":[{"reason":"insufficientPermissions"}],"status":"PERMISSION_DENIED"}}),
        )],
    );
    let connections = Connections::new(service, "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();

    let refused = session
        .read(
            Method::GET,
            "https://www.googleapis.com/drive/v3/files",
            None,
        )
        .await;

    assert!(matches!(
        refused,
        Err(TrackerError::Forbidden {
            status: 403,
            reason: ForbiddenReason::MissingScopes,
        })
    ));
}

#[tokio::test]
async fn a_google_export_size_refusal_is_typed_as_too_large() {
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn([bytes(
                StatusCode::FORBIDDEN,
                br#"{"error":{"code":403,"errors":[{"reason":"exportSizeLimitExceeded"}]}}"#,
                "application/json",
            )]),
        );
    let connections = Connections::new(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();

    let refused = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/d1/export",
            "text/markdown",
            1024,
        )
        .await;

    assert!(matches!(
        refused,
        Err(TrackerError::Forbidden {
            status: 403,
            reason: ForbiddenReason::TooLarge,
        })
    ));
}

#[tokio::test(start_paused = true)]
async fn google_quota_still_exhausted_after_every_retry_is_typed_rate_limited() {
    let limited = bytes(
        StatusCode::FORBIDDEN,
        br#"{"error":{"code":403,"message":"Quota exceeded for Secret plan.docx","errors":[{"domain":"usageLimits","reason":"userRateLimitExceeded"}]}}"#,
        "application/json",
    );
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn(std::iter::repeat_n(limited, 5)),
        );
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();
    let started = Instant::now();

    let refused = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/d1/export",
            "text/markdown",
            1024,
        )
        .await;

    assert!(matches!(
        refused,
        Err(TrackerError::Forbidden {
            status: 403,
            reason: ForbiddenReason::RateLimited,
        })
    ));
    // Holds of 1, 2, 4 and 8 s, each with under a second of jitter.
    let held = Instant::now() - started;
    assert!(
        held >= Duration::from_secs(15) && held < Duration::from_secs(19),
        "{held:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_google_failure_keeps_none_of_googles_text() {
    let failing = bytes(
        StatusCode::NOT_FOUND,
        br#"{"error":{"code":404,"message":"File not found: 1SecretFileId00001 (Secret plan.docx)"}}"#,
        "application/json",
    );
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn([
                failing,
                bytes(
                    StatusCode::OK,
                    br#"{"files": "Secret plan.docx"#,
                    "application/json",
                ),
            ]),
        );
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections.open(&support::user()).await.unwrap();

    let not_found = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/1SecretFileId00001?alt=media",
            "*/*",
            1024,
        )
        .await
        .unwrap_err();
    let malformed = session
        .read(
            Method::GET,
            "https://www.googleapis.com/drive/v3/files",
            None,
        )
        .await
        .unwrap_err();

    for error in [not_found, malformed] {
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("Secret"), "{shown}");
        assert!(!shown.contains("1SecretFileId00001"), "{shown}");
    }
}
