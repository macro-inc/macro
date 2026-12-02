use super::*;

/// The details carry the causes under reqwest's own message, which alone
/// says only that the request failed.
#[test]
fn a_failed_request_names_its_causes() {
    let error = reqwest::Client::new()
        .get("http://[::1")
        .build()
        .expect_err("not a URL");
    let own = error.to_string();

    let AuthServiceClientError::RequestBuildError { details } = send_failure(error) else {
        panic!("a request error");
    };

    assert!(details.starts_with(&own), "{details}");
    assert!(details.len() > own.len(), "{details}");
}
