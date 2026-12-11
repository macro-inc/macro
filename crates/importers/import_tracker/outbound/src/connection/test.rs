use super::*;
use import_tracker_core::model::ForbiddenReason;
use integrations_core::models::ApiResponse;
use serde_json::json;
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};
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
    let a = connections.open(&user, import_job("job")).await.unwrap();
    let b = connections.open(&user, import_job("job")).await.unwrap();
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
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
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
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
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
        connections.open(&support::user(), import_job("job")).await,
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
    // An overlaid app's native server never gives API access.
    assert!(
        not_connected(
            FakeConnectors::new()
                .with_overlay("linear", "https://mcp.linear.app/mcp")
                .with_connection(&user, FakeConnection::app("linear"))
        )
        .await
    );

    // A connection with API access opens.
    let connected = FakeConnectors::new().with_connection(&user, FakeConnection::app("linear"));
    let connections = Connections::new(Arc::new(connected.build()), linear(), Duration::ZERO);
    assert!(connections.open(&user, import_job("job")).await.is_ok());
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
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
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

/// A failed answer keeps its status and a typed reason, never the body: the
/// error is logged and recorded on spans, and a body can quote content.
#[tokio::test]
async fn a_failed_answer_keeps_only_its_status() {
    let (_, service) = support::connected(
        "asana",
        vec![support::answer(
            StatusCode::BAD_REQUEST,
            json!({"errors": [{"message": "SENTINEL-provider-text about Ada"}]}),
        )],
    );
    let connections = Connections::new(service, "asana", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let error = session
        .read(
            Method::GET,
            "https://app.asana.com/api/1.0/workspaces",
            None,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            TrackerError::Upstream {
                status: 400,
                reason: import_tracker_core::model::UpstreamReason::Other
            }
        ),
        "{error:?}"
    );
    assert!(!format!("{error} {error:?}").contains("SENTINEL"));
}

/// With `UnixSeconds` (ClickUp), an answer showing no requests left holds
/// the account until `X-RateLimit-Reset`, before the next request is refused.
#[tokio::test(start_paused = true)]
async fn an_exhausted_window_holds_the_account_until_its_reset() {
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 20;
    let mut last = support::ok(json!({"ok":true}));
    last.headers
        .insert("x-ratelimit-remaining", "0".parse().unwrap());
    last.headers
        .insert("x-ratelimit-reset", reset.to_string().parse().unwrap());
    let (_, service) = support::connected("clickup", vec![last, support::ok(json!({"ok":true}))]);
    let connections = Connections::new(service, "clickup", Duration::ZERO)
        .with_rate_limit_headers(RateLimitHeaders::UnixSeconds);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let started = Instant::now();
    session
        .read(Method::GET, "https://api.clickup.com/api/v2/team", None)
        .await
        .unwrap();
    session
        .read(Method::GET, "https://api.clickup.com/api/v2/team", None)
        .await
        .unwrap();
    assert!(Instant::now() - started >= Duration::from_secs(18));
}

/// Linear's headers never read ClickUp's: a Unix-seconds reset is ignored,
/// so Linear and Jira keep their pacing.
#[tokio::test(start_paused = true)]
async fn linear_pacing_ignores_a_unix_seconds_reset() {
    let mut last = support::ok(json!({"ok":true}));
    last.headers
        .insert("x-ratelimit-remaining", "0".parse().unwrap());
    last.headers
        .insert("x-ratelimit-reset", "99999999999".parse().unwrap());
    let (_, service) = support::connected("linear", vec![last, support::ok(json!({"ok":true}))]);
    let connections = Connections::new(service, linear(), Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let started = Instant::now();
    for _ in 0..2 {
        session
            .read(Method::POST, "https://api.linear.app/graphql", None)
            .await
            .unwrap();
    }
    assert_eq!(Instant::now() - started, Duration::ZERO);
}

/// A request already waiting for its slot when another request's answer
/// installs a rate-limit hold waits out that hold too.
#[tokio::test(start_paused = true)]
async fn a_queued_waiter_honours_a_hold_installed_while_it_slept() {
    let pacer = Arc::new(RequestPacer::new(Duration::from_secs(1), DEFAULT_MAX_HOLD));
    let started = Instant::now();
    pacer.wait().await;
    let mut queued = std::pin::pin!(pacer.wait());
    // Poll the waiter once: it is now asleep on the next slot.
    assert!(futures::poll!(queued.as_mut()).is_pending());
    pacer.hold(Duration::from_secs(10)).await;

    queued.await;
    assert!(
        Instant::now() - started >= Duration::from_secs(10),
        "{:?}",
        Instant::now() - started
    );
}

/// A provider's hold is capped, so an absurd `Retry-After` neither
/// overflows the clock nor parks the account for good.
#[tokio::test(start_paused = true)]
async fn a_hold_is_capped() {
    let pacer = RequestPacer::new(Duration::ZERO, Duration::from_secs(15 * 60));
    let started = Instant::now();
    pacer.hold(Duration::MAX).await;
    pacer.wait().await;
    assert_eq!(Instant::now() - started, Duration::from_secs(15 * 60));
}

/// Linear's windows last an hour; a reset that far out is honoured, not
/// cut short and retried early.
#[tokio::test(start_paused = true)]
async fn a_linear_reset_an_hour_out_is_honoured() {
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        + 3_600_000;
    let mut limited = support::answer(StatusCode::TOO_MANY_REQUESTS, json!({}));
    limited.headers.insert(
        "x-ratelimit-requests-reset",
        reset.to_string().parse().unwrap(),
    );
    let (_, service) = support::connected("linear", vec![limited, support::ok(json!({"ok":true}))]);
    let connections = Connections::new(service, linear(), Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let started = Instant::now();
    session
        .read(Method::POST, "https://api.linear.app/graphql", None)
        .await
        .unwrap();
    assert!(
        Instant::now() - started >= Duration::from_secs(3_590),
        "{:?}",
        Instant::now() - started
    );
}

/// The last 429 of a read that gave up still holds the account, so the next
/// read waits for the window.
#[tokio::test(start_paused = true)]
async fn a_final_rate_limit_still_holds_the_account() {
    let limited = || {
        let mut answer = support::answer(StatusCode::TOO_MANY_REQUESTS, json!({}));
        answer
            .headers
            .insert(http::header::RETRY_AFTER, "30".parse().unwrap());
        answer
    };
    let (_, service) = support::connected(
        "clickup",
        vec![
            limited(),
            limited(),
            limited(),
            limited(),
            limited(),
            support::ok(json!({"ok":true})),
        ],
    );
    let connections = Connections::new(service, "clickup", Duration::ZERO)
        .with_rate_limit_headers(RateLimitHeaders::UnixSeconds);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let url = "https://api.clickup.com/api/v2/team";
    assert!(matches!(
        session.read(Method::GET, url, None).await,
        Err(TrackerError::Upstream { status: 429, .. })
    ));
    let gave_up = Instant::now();
    session.read(Method::GET, url, None).await.unwrap();
    assert_eq!(Instant::now() - gave_up, Duration::from_secs(30));
}

/// A refused or malformed answer leaves no provider text in the error's
/// display or debug form, which spans and logs record.
#[tokio::test(start_paused = true)]
async fn errors_carry_no_provider_text() {
    let (_, service) = support::connected(
        "clickup",
        vec![
            support::answer(
                StatusCode::BAD_REQUEST,
                json!({"err": "sensitive task title", "ECODE": "ITEM_015"}),
            ),
            ApiResponse {
                status: StatusCode::OK,
                headers: HeaderMap::new(),
                body: "sensitive task title, not JSON".into(),
            },
        ],
    );
    let connections = Connections::new(service, "clickup", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let url = "https://api.clickup.com/api/v2/team";
    for _ in 0..2 {
        let error = session.read(Method::GET, url, None).await.unwrap_err();
        assert!(
            !format!("{error} {error:?}").contains("sensitive"),
            "{error:?}"
        );
    }
}

/// A read that gave up on a 429 without any reset still holds the account
/// for its backoff.
#[tokio::test(start_paused = true)]
async fn a_final_rate_limit_without_a_reset_holds_its_backoff() {
    let limited = || support::answer(StatusCode::TOO_MANY_REQUESTS, json!({}));
    let (_, service) = support::connected(
        "clickup",
        vec![
            limited(),
            limited(),
            limited(),
            limited(),
            limited(),
            support::ok(json!({"ok":true})),
        ],
    );
    let connections = Connections::new(service, "clickup", Duration::ZERO)
        .with_rate_limit_headers(RateLimitHeaders::UnixSeconds);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let url = "https://api.clickup.com/api/v2/team";
    assert!(session.read(Method::GET, url, None).await.is_err());
    let gave_up = Instant::now();
    session.read(Method::GET, url, None).await.unwrap();
    assert_eq!(Instant::now() - gave_up, Duration::from_secs(16));
}

fn bytes(
    status: StatusCode,
    body: &[u8],
    content_type: &str,
) -> integrations_core::models::ApiBytesResponse {
    let mut headers = HeaderMap::new();
    headers.insert(http::header::CONTENT_TYPE, content_type.parse().unwrap());
    integrations_core::models::ApiBytesResponse {
        status,
        headers,
        body: body.to_vec(),
        over_limit: false,
    }
}

#[tokio::test]
async fn a_download_keeps_the_body_byte_for_byte() {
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
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();

    let download = session
        .read_bytes(
            "https://www.googleapis.com/drive/v3/files/f1?alt=media",
            "*/*",
            1024,
        )
        .await
        .unwrap();

    assert_eq!(download.bytes, pdf);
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
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();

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
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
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
    // Exponential holds of 1 s, then 2 s, each with under a second of jitter.
    let held = Instant::now() - started;
    assert!(
        held >= Duration::from_secs(3) && held < Duration::from_secs(5),
        "{held:?}"
    );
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
    let connections = Connections::google(service, "google_drive", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();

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
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();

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
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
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

/// The last quota answer of a download that gave up still holds the
/// account: the next request waits for its `Retry-After`, for a 429 and for
/// both of Google's 403 rate limits.
#[tokio::test(start_paused = true)]
async fn a_final_quota_answer_on_a_download_still_holds_the_account() {
    for (status, reason) in [
        (StatusCode::TOO_MANY_REQUESTS, "rateLimitExceeded"),
        (StatusCode::FORBIDDEN, "rateLimitExceeded"),
        (StatusCode::FORBIDDEN, "userRateLimitExceeded"),
    ] {
        let mut limited = bytes(
            status,
            format!(
                r#"{{"error":{{"code":{},"errors":[{{"domain":"usageLimits","reason":"{reason}"}}]}}}}"#,
                status.as_u16()
            )
            .as_bytes(),
            "application/json",
        );
        limited
            .headers
            .insert(http::header::RETRY_AFTER, "40".parse().unwrap());
        let fake = FakeConnectors::new()
            .with_catalog_app("google_drive")
            .with_connection(
                &support::user(),
                FakeConnection::app("google_drive").answering_in_turn(
                    std::iter::repeat_n(limited, 5).chain([bytes(
                        StatusCode::OK,
                        br#"{"size":"1"}"#,
                        "application/json",
                    )]),
                ),
            );
        let connections =
            Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
        let session = connections
            .open(&support::user(), import_job("job"))
            .await
            .unwrap();

        assert!(
            session
                .read_bytes(
                    "https://www.googleapis.com/drive/v3/files/f1?alt=media",
                    "*/*",
                    1024,
                )
                .await
                .is_err(),
            "{status} {reason}"
        );
        let gave_up = Instant::now();
        session
            .read(
                Method::GET,
                "https://www.googleapis.com/drive/v3/files/f2",
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            Instant::now() - gave_up,
            Duration::from_secs(40),
            "{status} {reason}"
        );
    }
}

/// The same on the JSON path for Google's 403 rate limits.
#[tokio::test(start_paused = true)]
async fn a_final_google_403_rate_limit_on_a_read_still_holds_the_account() {
    let mut limited = bytes(
        StatusCode::FORBIDDEN,
        br#"{"error":{"code":403,"errors":[{"domain":"usageLimits","reason":"userRateLimitExceeded"}]}}"#,
        "application/json",
    );
    limited
        .headers
        .insert(http::header::RETRY_AFTER, "40".parse().unwrap());
    let fake = FakeConnectors::new()
        .with_catalog_app("google_drive")
        .with_connection(
            &support::user(),
            FakeConnection::app("google_drive").answering_in_turn(
                std::iter::repeat_n(limited, 5).chain([bytes(
                    StatusCode::OK,
                    br#"{"files":[]}"#,
                    "application/json",
                )]),
            ),
        );
    let connections = Connections::google(Arc::new(fake.build()), "google_drive", Duration::ZERO);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let url = "https://www.googleapis.com/drive/v3/files";

    assert!(session.read(Method::GET, url, None).await.is_err());
    let gave_up = Instant::now();
    session.read(Method::GET, url, None).await.unwrap();
    assert_eq!(Instant::now() - gave_up, Duration::from_secs(40));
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
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();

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

/// With `RetryAfterOnly` (Asana), a 429 without `Retry-After` waits its
/// backoff: Linear's reset headers on it are not read.
#[tokio::test(start_paused = true)]
async fn retry_after_only_ignores_linear_reset_headers() {
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        + 3_600_000;
    let mut limited = support::answer(StatusCode::TOO_MANY_REQUESTS, json!({}));
    limited.headers.insert(
        "x-ratelimit-requests-reset",
        reset.to_string().parse().unwrap(),
    );
    let (_, service) = support::connected("asana", vec![limited, support::ok(json!({"ok":true}))]);
    let connections = Connections::new(service, "asana", Duration::ZERO)
        .with_rate_limit_headers(RateLimitHeaders::RetryAfterOnly);
    let session = connections
        .open(&support::user(), import_job("job"))
        .await
        .unwrap();
    let started = Instant::now();
    session
        .read(
            Method::GET,
            "https://app.asana.com/api/1.0/workspaces",
            None,
        )
        .await
        .unwrap();
    assert_eq!(Instant::now() - started, Duration::from_secs(1));
}
