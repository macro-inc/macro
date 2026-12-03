use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::LOGOUT_TIMEOUT;
use crate::FusionAuthClient;

#[tokio::test]
async fn logout_gives_up_on_a_server_that_never_answers() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/oauth2/logout"))
        .respond_with(ResponseTemplate::new(200).set_delay(LOGOUT_TIMEOUT * 10))
        .mount(&server)
        .await;
    let client = FusionAuthClient::new(
        "api-key".into(),
        "application-id".into(),
        "client-secret".into(),
        server.uri(),
        "http://localhost:28011/oauth/redirect".into(),
        "google-client-id".into(),
        "google-client-secret".into(),
    );

    let started = std::time::Instant::now();
    client
        .logout("tenant")
        .await
        .expect_err("a logout past its deadline must fail");
    assert!(started.elapsed() < LOGOUT_TIMEOUT * 5);
}
