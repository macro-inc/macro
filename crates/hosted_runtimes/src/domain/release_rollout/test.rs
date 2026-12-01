use super::*;

#[test]
fn retries_wait_five_minutes_doubling_to_an_hour() {
    assert_eq!(retry_delay(1), Duration::minutes(5));
    assert_eq!(retry_delay(2), Duration::minutes(10));
    assert_eq!(retry_delay(3), Duration::minutes(20));
    assert_eq!(retry_delay(4), Duration::minutes(40));
    assert_eq!(retry_delay(5), Duration::hours(1));
    assert_eq!(retry_delay(u32::MAX), Duration::hours(1));
}

#[test]
fn p95_is_the_nearest_rank() {
    assert_eq!(p95(vec![]), None);
    assert_eq!(p95(vec![7]), Some(7));
    assert_eq!(p95((1..=20).collect()), Some(19));
    assert_eq!(p95((1..=100).rev().collect()), Some(95));
}
