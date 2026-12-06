use super::*;
use crate::test_snapshot::assert_page;

#[test]
fn the_verification_pages() {
    assert_page("verification_confirmed", &confirmed_page());
    assert_page(
        "verification_expired",
        &expired_page("https://connect.example/a&b<c>"),
    );
    assert_page("verification_failed", &failed_page());
}
