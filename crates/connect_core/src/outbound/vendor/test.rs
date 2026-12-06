use super::{VendorFailure, of_result};

#[tokio::test]
async fn no_answer_is_transient() {
    // Nothing listens on port 9 of the loopback.
    let result = reqwest::Client::new()
        .get("http://127.0.0.1:9/")
        .timeout(std::time::Duration::from_secs(2))
        .send()
        .await;
    assert_eq!(of_result(&result), Some(VendorFailure::Transient));
}

#[tokio::test]
async fn a_request_that_cannot_be_built_is_final() {
    let result = reqwest::Client::new().get("not a url").send().await;
    assert_eq!(of_result(&result), Some(VendorFailure::Final));
}
