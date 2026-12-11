//! Run against the CI Redis, or set `REDIS_URL` to a private one.
use super::*;

macro_env_var::maybe_env_var! {
    struct RedisUrl;
}

fn client() -> redis::Client {
    let redis_url = RedisUrl::new();
    let url = redis_url
        .as_ref()
        .and_then(RedisUrl::value)
        .unwrap_or("redis://127.0.0.1:6379");
    redis::Client::open(url).unwrap()
}

fn fresh_key(label: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("test-sliding-{label}-{nanos}")
}

/// 2027-01-15T08:00:00Z, on a minute boundary.
const NOW: u64 = 1_800_000_000;
const MINUTE: u64 = 60;

#[tokio::test]
async fn each_window_counts_only_its_own_minutes() {
    let client = client();
    let key = fresh_key("windows");

    let at = |minutes_ago: u64| NOW - minutes_ago * MINUTE;
    assert_eq!(
        incr_in_sliding_windows(&client, &key, at(59), &[5, 60])
            .await
            .unwrap(),
        vec![1, 1]
    );
    assert_eq!(
        incr_in_sliding_windows(&client, &key, at(5), &[5, 60])
            .await
            .unwrap(),
        vec![1, 2]
    );
    assert_eq!(
        incr_in_sliding_windows(&client, &key, at(4), &[5, 60])
            .await
            .unwrap(),
        vec![2, 3]
    );
    // The last second of the current minute still shares it.
    assert_eq!(
        incr_in_sliding_windows(&client, &key, NOW + 59, &[5, 60])
            .await
            .unwrap(),
        vec![2, 4]
    );
}

#[tokio::test]
async fn a_minute_past_the_longest_window_is_dropped() {
    let client = client();
    let key = fresh_key("drop");

    incr_in_sliding_windows(&client, &key, NOW - 60 * MINUTE, &[5, 60])
        .await
        .unwrap();
    let counts = incr_in_sliding_windows(&client, &key, NOW, &[5, 60])
        .await
        .unwrap();
    assert_eq!(counts, vec![1, 1]);

    let mut connection = client.get_multiplexed_async_connection().await.unwrap();
    let minutes_kept: u64 = redis::cmd("HLEN")
        .arg(&key)
        .query_async(&mut connection)
        .await
        .unwrap();
    assert_eq!(minutes_kept, 1);

    let ttl: i64 = redis::cmd("TTL")
        .arg(&key)
        .query_async(&mut connection)
        .await
        .unwrap();
    assert!((3590..=3600).contains(&ttl), "ttl {ttl}");
}

/// A caller whose clock runs a minute fast still counts; a minute further
/// ahead comes from a clock that jumped and is dropped rather than holding
/// every window up until real time catches up with it.
#[tokio::test]
async fn only_the_next_minute_ahead_is_kept() {
    let client = client();
    let key = fresh_key("ahead");

    for minutes_ahead in [1, 2] {
        incr_in_sliding_windows(&client, &key, NOW + minutes_ahead * MINUTE, &[5, 60])
            .await
            .unwrap();
    }
    let counts = incr_in_sliding_windows(&client, &key, NOW, &[5, 60])
        .await
        .unwrap();
    assert_eq!(counts, vec![2, 2]);

    let mut connection = client.get_multiplexed_async_connection().await.unwrap();
    let minutes_kept: u64 = redis::cmd("HLEN")
        .arg(&key)
        .query_async(&mut connection)
        .await
        .unwrap();
    assert_eq!(minutes_kept, 2);
}

/// Concurrent callers each see their own count, so a limit compared against
/// the result admits exactly as many as it allows.
#[tokio::test]
async fn concurrent_counts_are_distinct() {
    let client = client();
    let key = fresh_key("concurrent");

    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..25 {
        let client = client.clone();
        let key = key.clone();
        calls.spawn(async move {
            incr_in_sliding_windows(&client, &key, NOW, &[5])
                .await
                .unwrap()
        });
    }

    let mut seen: Vec<u64> = calls.join_all().await.concat();
    seen.sort_unstable();
    assert_eq!(seen, (1..=25).collect::<Vec<u64>>());
}

#[tokio::test]
async fn no_window_is_refused() {
    let client = client();
    let key = fresh_key("empty");
    assert!(
        incr_in_sliding_windows(&client, &key, NOW, &[])
            .await
            .is_err()
    );
    assert!(
        incr_in_sliding_windows(&client, &key, NOW, &[5, 0])
            .await
            .is_err()
    );
}
