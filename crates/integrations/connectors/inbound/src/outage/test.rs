use super::*;
use std::time::Duration;

fn asana() -> ConnectorId {
    ConnectorId::parse("asana").unwrap()
}

fn outage(failure: UpstreamFailure) -> UpstreamError {
    UpstreamError {
        service: "The app connection service",
        failure,
    }
}

#[test]
fn the_message_names_the_app_and_what_could_not_be_done() {
    let down = outage(UpstreamFailure::Unavailable);

    assert_eq!(
        app_outage_message(&down, &asana(), AppOperation::Connect),
        "Asana can't be connected right now. Try again in a few minutes."
    );
    assert_eq!(
        app_outage_message(&down, &asana(), AppOperation::Update),
        "Asana can't be updated right now. Try again in a few minutes."
    );
    assert_eq!(
        app_outage_message(&down, &asana(), AppOperation::Remove),
        "Asana can't be removed right now. Try again in a few minutes."
    );
    assert!(
        !app_outage_message(&down, &asana(), AppOperation::Inspect).contains("connection service")
    );
}

#[tokio::test]
async fn throttling_keeps_its_status_code_and_retry_after() {
    let response = app_outage_response(
        outage(UpstreamFailure::RateLimited {
            retry_after: Some(Duration::from_secs(30)),
        }),
        &asana(),
        AppOperation::Connect,
    );

    assert_eq!(
        response.status(),
        axum::http::StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(response.headers()[RETRY_AFTER], "30");
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "message": "Asana can't be connected right now. Try again shortly.",
            "code": "upstream_rate_limited",
        })
    );
}
