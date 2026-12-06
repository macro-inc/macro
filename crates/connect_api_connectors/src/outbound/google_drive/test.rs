use super::GoogleDriveApi;

#[test]
fn docs_calls_go_to_the_docs_host() {
    let api = GoogleDriveApi::new().unwrap();
    assert_eq!(api.docs_base_url.as_str(), "https://docs.googleapis.com/");
    assert_eq!(api.base_url.as_str(), "https://www.googleapis.com/");
}
