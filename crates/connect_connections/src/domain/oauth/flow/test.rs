use super::ApiKeyRejection;

#[test]
fn api_key_refusals_map_to_rejections() {
    for (code, expected) in [
        ("invalid_api_key", Some(ApiKeyRejection::Invalid)),
        ("api_key_refused", Some(ApiKeyRejection::Refused)),
        ("api_key_unchecked", Some(ApiKeyRejection::Unchecked)),
        ("api_key_required", None),
        ("invalid_tenant", None),
    ] {
        assert_eq!(ApiKeyRejection::from_code(code), expected, "{code}");
    }
}
