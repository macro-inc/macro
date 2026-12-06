use super::{quoted_after, quoted_before, split};

#[test]
fn query_terms_give_their_quoted_strings() {
    let q = "(name contains 'plan' and 'mock-folder-1' in parents) and trashed = false";
    assert_eq!(quoted_after(q, "name contains "), Some("plan"));
    assert_eq!(quoted_before(q, " in parents"), Some("mock-folder-1"));
    assert_eq!(quoted_after(q, "mimeType = "), None);
}

#[test]
fn a_body_splits_at_each_delimiter() {
    assert_eq!(
        split(b"--b\r\none\r\n--b\r\ntwo\r\n--b--", b"--b"),
        [&b""[..], b"\r\none\r\n", b"\r\ntwo\r\n", b"--"]
    );
}
