//! Refusals, rate limits, outages, redaction and the connection changing
//! mid-read.

use super::*;
use import_tracker_core::model::UpstreamReason;

#[tokio::test(start_paused = true)]
async fn an_inactive_token_must_be_reconnected() {
    let (_, service) = connected(vec![ok(SELF_INACTIVE)]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::NeedsReauth), "{error:?}");
}

/// A 429 as Attio sends it: `Retry-After` as an HTTP date
/// (<https://docs.attio.com/rest-api/guides/rate-limiting>), `seconds` from
/// now.
fn rate_limited(seconds: i64) -> ApiResponse {
    let mut limited = answer(StatusCode::TOO_MANY_REQUESTS, RATE_LIMITED);
    let at = chrono::Utc::now() + chrono::Duration::seconds(seconds);
    limited.headers.insert(
        http::header::RETRY_AFTER,
        HeaderValue::from_str(&at.format("%a, %d %b %Y %H:%M:%S GMT").to_string()).unwrap(),
    );
    limited
}

/// The documented self answer with only these scopes granted.
fn self_with_scopes(scopes: &str) -> ApiResponse {
    let mut identify: serde_json::Value = serde_json::from_str(SELF).unwrap();
    identify["scope"] = scopes.into();
    answer(StatusCode::OK, &identify.to_string())
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_waits_for_its_retry_after_date_and_retries() {
    let mut responses = vec![rate_limited(30)];
    responses.extend(whole_workspace());
    let (fake, service) = connected(responses);
    let started = tokio::time::Instant::now();
    let inventory = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap();

    assert_eq!(inventory.companies.len(), 2);
    assert_eq!(fake.api_calls().len(), 11);
    assert!(
        started.elapsed() >= Duration::from_secs(28),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_that_never_lifts_is_rate_limited_and_its_last_hold_is_kept() {
    let mut responses = vec![rate_limited(1); 4];
    responses.push(rate_limited(60));
    responses.push(ok(SELF));
    let (fake, service) = connected(responses);
    let attio = connections(service);
    let error = attio.inventory(&user(), &|_| {}).await.unwrap_err();

    assert!(matches!(error, AttioError::RateLimited), "{error:?}");
    assert_eq!(fake.api_calls().len(), 5);

    // The next read on this connection waits out the last answer's date.
    let started = tokio::time::Instant::now();
    let _ = attio.inventory(&user(), &|_| {}).await;
    assert!(
        started.elapsed() >= Duration::from_secs(58),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn server_errors_that_never_stop_are_an_outage_not_a_rate_limit() {
    let failing = answer(StatusCode::SERVICE_UNAVAILABLE, "{}");
    let (_, service) = connected(vec![failing; 5]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::Outage { status: 503 }),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_with_every_scope_granted_is_forbidden() {
    let (_, service) = connected(vec![
        ok(SELF),
        ok(OBJECTS),
        answer(StatusCode::FORBIDDEN, FORBIDDEN),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::Forbidden { code: None }),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_for_a_scope_the_token_lacks_names_that_scope() {
    let (_, service) = connected(vec![
        self_with_scopes("object_configuration:read"),
        ok(OBJECTS),
        answer(StatusCode::FORBIDDEN, FORBIDDEN),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::MissingScope(Scope::UserManagement)),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_records_refusal_names_whichever_records_scope_is_missing() {
    let mut responses: Vec<ApiResponse> = [
        OBJECTS_WITHOUT_DEALS,
        WORKSPACE_MEMBERS,
        ATTRIBUTES_COMPANIES,
        ATTRIBUTES_PEOPLE,
    ]
    .into_iter()
    .map(ok)
    .collect();
    responses.insert(
        0,
        self_with_scopes("object_configuration:read user_management:read"),
    );
    responses.push(answer(StatusCode::FORBIDDEN, FORBIDDEN));
    let (_, service) = connected(responses);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::MissingScope(Scope::RecordPermission)),
        "{error:?}"
    );
    assert_eq!(
        AttioRead::Records {
            object: Object::People,
            bound: RecordBound::First,
        }
        .scopes(),
        [Scope::RecordPermission, Scope::ObjectConfiguration]
    );
}

#[tokio::test(start_paused = true)]
async fn a_read_write_grant_counts_as_its_read_scope() {
    let mut responses: Vec<ApiResponse> = [
        OBJECTS_WITHOUT_DEALS,
        WORKSPACE_MEMBERS,
        ATTRIBUTES_COMPANIES,
        ATTRIBUTES_PEOPLE,
    ]
    .into_iter()
    .map(ok)
    .collect();
    responses.insert(
        0,
        self_with_scopes(
            "object_configuration:read-write user_management:read record_permission:read-write",
        ),
    );
    responses.push(answer(StatusCode::FORBIDDEN, FORBIDDEN));
    let (_, service) = connected(responses);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::Forbidden { code: None }),
        "{error:?}"
    );
}

#[test]
fn an_error_keeps_no_provider_text_or_proxy_url() {
    const BODY_SENTINEL: &str = "sentinel-body-ada@example.org";
    const URL_SENTINEL: &str = "external_user_id=sentinel-user";
    let read = AttioRead::Objects;
    let errors = [
        map_error(
            read,
            TrackerError::Upstream {
                status: 400,
                reason: UpstreamReason::Other,
            },
            None,
        ),
        map_error(
            read,
            TrackerError::Upstream {
                status: 418,
                reason: UpstreamReason::Other,
            },
            None,
        ),
        map_error(
            read,
            TrackerError::Transport(rootcause::report!(
                "error sending request for url (https://proxy.example.com/connections/x/proxy?{}): {}",
                URL_SENTINEL,
                BODY_SENTINEL
            )),
            None,
        ),
        map_error(read, TrackerError::Decode("expected value"), None),
        // A refusal whose code is an identifier-shaped provider value: only
        // Attio's classifier sees the body, and it keeps a typed reason.
        map_error(
            read,
            TrackerError::Forbidden {
                status: 403,
                reason: attio_refusal(
                    &serde_json::json!({
                        "status_code": 403,
                        "type": "auth_error",
                        "code": "sentinel_code_ada",
                        "message": BODY_SENTINEL,
                    })
                    .to_string(),
                ),
            },
            None,
        ),
    ];

    for error in &errors {
        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains("sentinel"), "{shown}");
        }
    }
    assert!(matches!(
        errors[0],
        AttioError::Upstream {
            status: 400,
            code: None
        }
    ));
    assert!(matches!(
        errors[1],
        AttioError::Upstream {
            status: 418,
            code: None
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn an_unauthorized_token_must_be_reconnected() {
    let (_, service) = connected(vec![answer(StatusCode::UNAUTHORIZED, "{}")]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::NeedsReauth), "{error:?}");
}

#[tokio::test]
async fn a_user_without_attio_is_not_connected() {
    let fake = FakeConnectors::new().with_catalog_app(ATTIO_APP);
    let connected = connections(Arc::new(fake.build()))
        .connected(&user())
        .await
        .unwrap();

    assert!(!connected);
}

/// Read the stand-in while `change` alters the user's Attio connection once
/// the last records query (deals) has been answered.
async fn read_while_connection_changes(
    change: impl Fn(&connectors_outbound::fake::FakeAccounts) + Send + Sync + 'static,
) -> Result<Inventory, AttioError> {
    let standin = AttioStandin::new();
    let fake = FakeConnectors::new().with_catalog_app(ATTIO_APP);
    let accounts = fake.accounts();
    let fake = fake.with_connection(
        &user(),
        FakeConnection::app(ATTIO_APP)
            .with_account("first")
            .answering_with(move |call| {
                let response = standin.respond(&call.method, &call.url, call.body.as_ref());
                if call.url.ends_with("/v2/objects/deals/records/query") {
                    change(&accounts);
                }
                response
            }),
    );
    connections(Arc::new(fake.build()))
        .inventory(&user(), &|_| {})
        .await
}

#[tokio::test]
async fn a_connection_turned_off_during_the_read_returns_no_inventory() {
    let error = read_while_connection_changes(|accounts| accounts.disable(&user(), ATTIO_APP))
        .await
        .unwrap_err();

    assert!(matches!(error, AttioError::NotConnected), "{error:?}");
}

#[tokio::test]
async fn a_connection_switched_to_another_account_during_the_read_returns_no_inventory() {
    let error = read_while_connection_changes(|accounts| {
        accounts.switch(&user(), ATTIO_APP, "second");
    })
    .await
    .unwrap_err();

    assert!(matches!(error, AttioError::ConnectionChanged), "{error:?}");
}

#[tokio::test]
async fn an_unchanged_connection_keeps_its_inventory() {
    let inventory = read_while_connection_changes(|_| {}).await.unwrap();

    assert_eq!(inventory.companies.len(), 5);
}

#[tokio::test(start_paused = true)]
async fn a_billing_refusal_is_not_read_as_a_missing_scope() {
    let billing = serde_json::json!({
        "status_code": 403,
        "type": "auth_error",
        "code": "billing_error",
        "message": "Upgrade required."
    })
    .to_string();
    let (_, service) = connected(vec![
        self_with_scopes("object_configuration:read"),
        ok(OBJECTS),
        answer(StatusCode::FORBIDDEN, &billing),
    ]);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            AttioError::Forbidden {
                code: Some(AttioCode::BillingError)
            }
        ),
        "{error:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_records_refusal_without_object_configuration_names_that_scope() {
    let mut responses: Vec<ApiResponse> = [
        OBJECTS_WITHOUT_DEALS,
        WORKSPACE_MEMBERS,
        ATTRIBUTES_COMPANIES,
        ATTRIBUTES_PEOPLE,
    ]
    .into_iter()
    .map(ok)
    .collect();
    responses.insert(
        0,
        self_with_scopes("record_permission:read user_management:read"),
    );
    responses.push(answer(StatusCode::FORBIDDEN, FORBIDDEN));
    let (_, service) = connected(responses);
    let error = connections(service)
        .inventory(&user(), &|_| {})
        .await
        .unwrap_err();

    assert!(
        matches!(error, AttioError::MissingScope(Scope::ObjectConfiguration)),
        "{error:?}"
    );
}

/// Attio connected for `user` through a connection whose API names no
/// credential.
fn connected_naming_no_account(fake: FakeConnectors) -> FakeConnectors {
    fake.with_catalog_app(ATTIO_APP).with_connection(
        &user(),
        FakeConnection::app(ATTIO_APP)
            .with_account("first")
            .naming_no_account(),
    )
}

/// Once the connector service lists Attio with API access, its connection
/// names the account (its connection id), so the refusal below lifts.
#[tokio::test]
async fn a_connector_service_attio_connection_is_connected() {
    let fake = FakeConnectors::new()
        .with_service_app(ATTIO_APP, true)
        .with_connection(&user(), FakeConnection::app(ATTIO_APP));

    assert!(
        connections(Arc::new(fake.build()))
            .connected(&user())
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn an_attio_connection_naming_no_account_is_refused_before_anything_is_read() {
    for switched in [false, true] {
        let fake = connected_naming_no_account(FakeConnectors::new());
        let attio = connections(Arc::new(fake.build()));
        if switched {
            fake.accounts().switch(&user(), ATTIO_APP, "second");
        }

        let connected = attio.connected(&user()).await.unwrap_err();
        let read = attio.read(&user(), &|_| {}).await.err().unwrap();

        assert!(
            matches!(connected, AttioError::UnverifiableConnection),
            "{connected:?}"
        );
        assert!(
            matches!(read, AttioError::UnverifiableConnection),
            "{read:?}"
        );
        assert!(fake.api_calls().is_empty(), "switched: {switched}");
    }
}

#[tokio::test]
async fn a_reads_connection_check_fails_once_the_account_changes_or_goes() {
    let standin = AttioStandin::new();
    let fake = FakeConnectors::new()
        .with_catalog_app(ATTIO_APP)
        .with_connection(
            &user(),
            FakeConnection::app(ATTIO_APP)
                .with_account("first")
                .answering_with(move |call| {
                    standin.respond(&call.method, &call.url, call.body.as_ref())
                }),
        );
    let attio = connections(Arc::new(fake.build()));

    let read = attio.read(&user(), &|_| {}).await.unwrap();
    read.connection.still_current().await.unwrap();

    fake.accounts().switch(&user(), ATTIO_APP, "second");
    let switched = read.connection.still_current().await.unwrap_err();
    assert!(
        matches!(switched, AttioError::ConnectionChanged),
        "{switched:?}"
    );

    fake.accounts().disable(&user(), ATTIO_APP);
    let gone = read.connection.still_current().await.unwrap_err();
    assert!(matches!(gone, AttioError::NotConnected), "{gone:?}");
}
