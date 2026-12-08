use super::*;

#[test]
fn default_forward_target_is_local_https() {
    assert!(is_local_https(
        &Url::parse("https://localhost:8090/email/gmail/webhook").unwrap()
    ));
    assert!(is_local_https(
        &Url::parse("https://127.0.0.1:8090/email/gmail/webhook").unwrap()
    ));
    assert!(!is_local_https(
        &Url::parse("http://email-service:8080/gmail/webhook").unwrap()
    ));
    assert!(!is_local_https(
        &Url::parse("https://pubsub.googleapis.com/v1/x").unwrap()
    ));
}

#[test]
fn local_proxy_ca_loads_the_checked_in_pem() {
    let pem = local_proxy_ca_pem().expect("infra/local/certs/ca.pem must be readable");
    assert!(
        std::str::from_utf8(&pem)
            .unwrap_or_default()
            .contains("BEGIN CERTIFICATE"),
        "checked-in CA is not a PEM"
    );
    assert!(
        local_proxy_ca().is_some(),
        "reqwest must parse the local CA"
    );
}

#[test]
fn webhook_client_builds_for_the_default_https_target() {
    let url = Url::parse("https://localhost:8090/email/gmail/webhook").unwrap();
    webhook_client(&url).expect("webhook client should trust the checked-in CA");
}

#[tokio::test]
#[ignore = "requires a running local HTTPS proxy; set LOCAL_E2E_BACKEND_ORIGIN for a named instance"]
async fn webhook_client_verifies_local_https_when_the_proxy_is_up() {
    let origin = macro_env_var::maybe_read_env("LOCAL_E2E_BACKEND_ORIGIN")
        .unwrap_or_else(|| "https://localhost:8090".to_owned());
    let url = Url::parse(&format!("{origin}/auth/health")).unwrap();
    let client = webhook_client(&url).expect("webhook client should trust the checked-in CA");
    let response = client
        .get(url)
        .send()
        .await
        .expect("local HTTPS webhook client must verify TLS and reach the proxy");
    assert!(response.status().is_success(), "proxy health should be 2xx");
}

#[test]
fn plan_is_deterministic_and_never_future_dated() {
    let now = Utc::now();
    let a = generate_plan("bigbox-10k@macro-test.com", 500, 42);
    let b = generate_plan("bigbox-10k@macro-test.com", 500, 42);
    assert_eq!(a.len(), 500);
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(
            x.message_id, y.message_id,
            "same seed must give the same plan"
        );
        assert_eq!(x.subject, y.subject);
    }
    assert!(
        a.iter()
            .all(|m| m.date <= now + chrono::Duration::seconds(5)),
        "no message may be dated in the future"
    );
    let sent = a.iter().filter(|m| m.labels.contains(&"SENT")).count();
    assert!(sent > 0, "threads must include outgoing replies");
}
