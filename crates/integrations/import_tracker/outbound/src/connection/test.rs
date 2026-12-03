use super::*;
use connectors_core::models::ApiResponse;
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};
use import_tracker_core::model::ForbiddenReason;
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
    let session = connections.open(&support::user()).await.unwrap();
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
    let session = connections.open(&support::user()).await.unwrap();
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
    let session = connections.open(&support::user()).await.unwrap();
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
    let session = connections.open(&support::user()).await.unwrap();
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
    let session = connections.open(&support::user()).await.unwrap();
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
    let session = connections.open(&support::user()).await.unwrap();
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
    let session = connections.open(&support::user()).await.unwrap();
    let url = "https://api.clickup.com/api/v2/team";
    assert!(session.read(Method::GET, url, None).await.is_err());
    let gave_up = Instant::now();
    session.read(Method::GET, url, None).await.unwrap();
    assert_eq!(Instant::now() - gave_up, Duration::from_secs(16));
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
    let session = connections.open(&support::user()).await.unwrap();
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
