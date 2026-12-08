use super::*;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn internal_key_is_sensitive_in_diagnostics() {
    let header = sensitive_auth_header("dummy-internal-key").expect("valid header");
    assert!(header.is_sensitive());
    assert!(!format!("{header:?}").contains("dummy-internal-key"));
}

#[test]
fn try_new_without_redirects_rejects_empty_and_invalid_keys_without_echoing() {
    let empty_err = StaticFileServiceClient::try_new_without_redirects(
        String::new(),
        "http://127.0.0.1:8100".to_owned(),
    )
    .err()
    .expect("empty key must fail");
    assert!(empty_err.to_string().contains("empty"));

    let secret = "secret-key-with-\nnewline";
    let invalid_err = StaticFileServiceClient::try_new_without_redirects(
        secret.to_owned(),
        "http://127.0.0.1:8100".to_owned(),
    )
    .err()
    .expect("invalid header key must fail");
    let rendered = format!("{invalid_err:#} {invalid_err:?}");
    assert!(!rendered.contains("secret-key-with"));
}

#[tokio::test]
async fn try_new_without_redirects_refuses_redirect_on_delete_file() {
    let origin = MockServer::start().await;
    let redirect_target = MockServer::start().await;

    Mock::given(method("DELETE"))
        .and(path("/internal/file/test-id"))
        .and(header(INTERNAL_ACCESS_HEADER, "dummy-internal-key"))
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("location", format!("{}/redirected", redirect_target.uri())),
        )
        .expect(1)
        .mount(&origin)
        .await;

    Mock::given(method("DELETE"))
        .and(path("/redirected"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&redirect_target)
        .await;

    let client = StaticFileServiceClient::try_new_without_redirects(
        "dummy-internal-key".to_owned(),
        format!("{}/", origin.uri()),
    )
    .expect("client builds");

    let err = client
        .delete_file("test-id")
        .await
        .expect_err("redirect must not succeed as a deletion");
    assert!(err.to_string().contains("307"), "unexpected error: {err:#}");
}

#[tokio::test]
async fn delete_file_404_preserves_reqwest_status_without_url() {
    let server = MockServer::start().await;

    Mock::given(method("DELETE"))
        .and(path("/internal/file/missing-id"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;

    let client = StaticFileServiceClient::try_new_without_redirects(
        "dummy-internal-key".to_owned(),
        server.uri(),
    )
    .expect("client builds");

    let err = client
        .delete_file("missing-id")
        .await
        .expect_err("404 must return error");
    let reqwest_err = err
        .downcast_ref::<reqwest::Error>()
        .expect("callers downcast delete_file HTTP errors to reqwest::Error");
    assert_eq!(reqwest_err.status(), Some(reqwest::StatusCode::NOT_FOUND));
    assert!(reqwest_err.url().is_none());
    assert!(!format!("{err:#}").contains(&server.uri()));
}
