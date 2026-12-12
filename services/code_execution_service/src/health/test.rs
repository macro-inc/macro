use super::*;

/// A host whose uid slots leaked, or whose boots keep failing, stops
/// reporting healthy so the load balancer sends its runs elsewhere.
#[test]
fn a_host_that_cant_start_sandboxes_is_not_serving() {
    assert!(serving(64, 0));
    assert!(serving(MIN_FREE_UID_SLOTS, MAX_BOOT_FAILURES - 1));
    assert!(!serving(MIN_FREE_UID_SLOTS - 1, 0), "slots leaked");
    assert!(!serving(0, 0), "no slot left");
    assert!(!serving(64, MAX_BOOT_FAILURES), "boots keep failing");
}
