use super::percent_decode;

#[test]
fn percent_decoding_leaves_what_is_not_an_escape() {
    assert_eq!(
        percent_decode("mock-doc-1%3AbatchUpdate"),
        "mock-doc-1:batchUpdate"
    );
    assert_eq!(percent_decode("100%"), "100%");
    assert_eq!(percent_decode("a%zzb"), "a%zzb");
}
