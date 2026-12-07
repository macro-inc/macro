use super::*;

/// A test person's typed id.
fn person(name: &str) -> MacroUserIdStr<'static> {
    format!("macro|{name}@example.com")
        .try_into()
        .expect("test user ids are valid")
}
use rate_limit_outbound::redis::RedisRateLimitOps;
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone, Default)]
struct Counter {
    now: Arc<AtomicU64>,
    windows: Arc<Mutex<HashMap<String, u64>>>,
}

impl RedisRateLimitOps for Counter {
    async fn check_and_increment(
        &self,
        key: &str,
        max_count: u64,
        expiry_seconds: u64,
    ) -> Result<(bool, u64, Option<u64>), rootcause::Report> {
        assert_eq!((max_count, expiry_seconds), (1, 1));
        let now = self.now.load(Ordering::Relaxed);
        let mut windows = self.windows.lock().unwrap();
        if windows.get(key).is_some_and(|expires| *expires > now) {
            return Ok((false, 1, Some(1)));
        }
        windows.insert(key.to_owned(), now + expiry_seconds);
        Ok((true, 1, None))
    }

    async fn decrement(&self, _: &str) -> Result<(), rootcause::Report> {
        panic!("send requests must not refund their request budget")
    }
}

fn limiter(counter: Counter) -> impl SendRateLimiter {
    SendRequestLimiter(rate_limit_core::RateLimitServiceImpl {
        repo: rate_limit_outbound::redis::RedisRateLimitAdapter { redis: counter },
    })
}

#[tokio::test]
async fn a_users_budget_is_shared_across_replicas_and_recovers_after_one_second() {
    let counter = Counter::default();
    let first_replica = limiter(counter.clone());
    let second_replica = limiter(counter.clone());
    let alice = person("alice");
    let (first, second) = tokio::join!(first_replica.check(&alice), second_replica.check(&alice));
    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    let denied = first.err().or_else(|| second.err()).unwrap();
    assert_eq!(denied.current_context(), &ExternalChatError::RateLimited);
    second_replica.check(&person("bob")).await.unwrap();
    assert_eq!(counter.windows.lock().unwrap().len(), 2);
    counter.now.store(1, Ordering::Relaxed);
    second_replica.check(&person("alice")).await.unwrap();
}

struct Unavailable;

impl RedisRateLimitOps for Unavailable {
    async fn check_and_increment(
        &self,
        _: &str,
        _: u64,
        _: u64,
    ) -> Result<(bool, u64, Option<u64>), rootcause::Report> {
        Err(rootcause::report!("counter unavailable"))
    }

    async fn decrement(&self, _: &str) -> Result<(), rootcause::Report> {
        panic!("no ticket exists")
    }
}

#[tokio::test]
async fn unavailable_shared_counter_fails_closed() {
    let limiter = SendRequestLimiter(rate_limit_core::RateLimitServiceImpl {
        repo: rate_limit_outbound::redis::RedisRateLimitAdapter { redis: Unavailable },
    });
    assert_eq!(
        limiter
            .check(&person("alice"))
            .await
            .unwrap_err()
            .current_context(),
        &ExternalChatError::Unavailable
    );
}

macro_env_var::maybe_env_var! {
    struct RedisUrl;
}

#[tokio::test]
async fn redis_enforces_the_shared_budget_without_affecting_another_user() {
    // Unique, expiring keys on the CI Redis, or set `REDIS_URL` to a private
    // one; never clear shared Redis.
    let redis_url = RedisUrl::new();
    let url = redis_url
        .as_ref()
        .and_then(RedisUrl::value)
        .unwrap_or("redis://127.0.0.1:6379");
    let redis = redis::Client::open(url).unwrap();
    let first = SendRequestLimiter(rate_limit_core::RateLimitServiceImpl {
        repo: rate_limit_outbound::redis::RedisRateLimitAdapter {
            redis: redis.clone(),
        },
    });
    let second = SendRequestLimiter(rate_limit_core::RateLimitServiceImpl {
        repo: rate_limit_outbound::redis::RedisRateLimitAdapter { redis },
    });
    let alice = format!("whatsapp-rate-test-{}", uuid::Uuid::now_v7());
    let bob = format!("whatsapp-rate-test-{}", uuid::Uuid::now_v7());
    let (alice, bob) = (person(&alice), person(&bob));
    let (one, two, other) = tokio::join!(
        first.check(&alice),
        second.check(&alice),
        second.check(&bob)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert_eq!(
        one.err().or_else(|| two.err()).unwrap().current_context(),
        &ExternalChatError::RateLimited
    );
    other.unwrap();
}
