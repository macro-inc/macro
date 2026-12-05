use std::time::Duration;

use super::TtlCache;

#[tokio::test(start_paused = true)]
async fn entries_expire_after_ttl() {
    let cache = TtlCache::new(4, Duration::from_secs(60));
    cache.insert("a", 1);
    tokio::time::advance(Duration::from_secs(59)).await;
    assert_eq!(cache.get(&"a"), Some(1));
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(cache.get(&"a"), None);
}

#[tokio::test(start_paused = true)]
async fn capacity_evicts_least_recently_used() {
    let cache = TtlCache::new(2, Duration::from_secs(60));
    cache.insert("a", 1);
    cache.insert("b", 2);
    assert_eq!(cache.get(&"a"), Some(1));
    cache.insert("c", 3);
    assert_eq!(cache.get(&"b"), None);
    assert_eq!(cache.get(&"a"), Some(1));
    assert_eq!(cache.get(&"c"), Some(3));
}
