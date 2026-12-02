//! Redis-based rate limit adapter.

#[cfg(test)]
mod test;

use std::sync::LazyLock;
use std::time::Duration;

use rootcause::Report;

use crate::domain::models::{
    RateLimitConfig, RateLimitExceeded, RateLimitKey, RateLimitOk, RateLimitResult,
    TokenBucketConfig, TokenBucketResult,
};
use crate::domain::ports::{RateBudgetPort, RateLimitPort, TokenBucketPort};

/// Redis key prefix for rate limit counters.
const KEY_PREFIX: &str = "rtl";

/// Redis key prefix for token buckets, apart from the counters so a bucket
/// and a counter built from the same data never share a key.
const TOKEN_BUCKET_PREFIX: &str = "rtb";

/// Format a [`RateLimitKey`] into the Redis key string used for storage.
fn redis_key(key: &RateLimitKey) -> String {
    format!("{KEY_PREFIX}:{}", key.to_hex_string())
}

/// Format a [`RateLimitKey`] into the Redis key of its token bucket.
fn token_bucket_key(key: &RateLimitKey) -> String {
    format!("{TOKEN_BUCKET_PREFIX}:{}", key.to_hex_string())
}

static TOKEN_BUCKET_SCRIPT: LazyLock<redis::Script> =
    LazyLock::new(|| redis::Script::new(include_str!("redis/token_bucket.lua")));

/// Adds a cost to a counter when the sum stays within its limit. A counter
/// without an expiry starts a window; one that has an expiry keeps it, so the
/// window is fixed from its first spend.
static RATE_BUDGET_SCRIPT: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r"
        local key = KEYS[1]
        local max_count = tonumber(ARGV[1])
        local window = tonumber(ARGV[2])
        local cost = tonumber(ARGV[3])
        local current = tonumber(redis.call('GET', key) or '0')
        if current + cost > max_count then
            return {0, current, redis.call('TTL', key)}
        end
        local new_count = redis.call('INCRBY', key, cost)
        if redis.call('TTL', key) < 0 then
            redis.call('EXPIRE', key, window)
        end
        return {1, new_count, 0}
        ",
    )
});

/// Redis-based implementation of the rate limit port.
///
/// This adapter uses Redis to store and check rate limit counters.
/// The key is provided by the caller (already hashed), and this adapter
/// handles the Redis operations.
#[derive(Clone)]
pub struct RedisRateLimitAdapter<R> {
    /// the inner redis client
    pub redis: R,
}

/// Trait for Redis operations needed by the rate limit adapter.
///
/// This allows the adapter to work with different Redis client implementations.
pub trait RedisRateLimitOps {
    /// Atomically check the rate limit and increment if allowed.
    ///
    /// Uses a Lua script to avoid TOCTOU races between reading the count and
    /// incrementing. Returns `(allowed, current_count, ttl_seconds_if_denied)`.
    fn check_and_increment(
        &self,
        key: &str,
        max_count: u64,
        expiry_seconds: u64,
    ) -> impl std::future::Future<Output = Result<(bool, u64, Option<u64>), Report>> + Send;

    /// Decrement the counter for a key, flooring at zero.
    fn decrement(&self, key: &str) -> impl std::future::Future<Output = Result<(), Report>> + Send;
}

/// Trait for the Redis operations the token bucket needs.
pub trait RedisTokenBucketOps {
    /// Refill the bucket at `key` for the time since it last gained a token
    /// and take one token if any is left, in one script, reading the time
    /// from Redis. Returns `(taken, tokens_left, retry_after_ms)`.
    fn take_token(
        &self,
        key: &str,
        capacity: u64,
        refill_ms: u64,
    ) -> impl std::future::Future<Output = Result<(bool, u64, u64), Report>> + Send;
}

/// Every take goes over the manager's one multiplexed connection, which it
/// reconnects when it drops. A connection per take made a burst of concurrent
/// takes open a connection each and wait hundreds of milliseconds for them.
impl RedisTokenBucketOps for redis::aio::ConnectionManager {
    async fn take_token(
        &self,
        key: &str,
        capacity: u64,
        refill_ms: u64,
    ) -> Result<(bool, u64, u64), Report> {
        let mut conn = self.clone();
        let (taken, tokens, retry_after_ms): (i64, i64, i64) = TOKEN_BUCKET_SCRIPT
            .key(key)
            .arg(capacity)
            .arg(refill_ms)
            .invoke_async(&mut conn)
            .await?;

        Ok((
            taken == 1,
            u64::try_from(tokens).unwrap_or(0),
            u64::try_from(retry_after_ms).unwrap_or(0),
        ))
    }
}

impl RedisRateLimitOps for redis::Client {
    async fn check_and_increment(
        &self,
        key: &str,
        max_count: u64,
        expiry_seconds: u64,
    ) -> Result<(bool, u64, Option<u64>), Report> {
        let mut conn = self.get_multiplexed_async_connection().await?;

        let script = redis::Script::new(
            r"
            local key = KEYS[1]
            local max_count = tonumber(ARGV[1])
            local window = tonumber(ARGV[2])
            local current = tonumber(redis.call('GET', key) or '0')
            if current >= max_count then
                local ttl = redis.call('TTL', key)
                if ttl < 0 then ttl = 0 end
                return {0, current, ttl}
            end
            local new_count = redis.call('INCR', key)
            if new_count == 1 then
                redis.call('EXPIRE', key, window)
            end
            return {1, new_count, 0}
            ",
        );

        let (allowed, count, ttl): (i64, i64, i64) = script
            .key(key)
            .arg(max_count)
            .arg(expiry_seconds)
            .invoke_async(&mut conn)
            .await?;

        let ttl = if ttl > 0 { Some(ttl as u64) } else { None };
        Ok((allowed == 1, count as u64, ttl))
    }

    async fn decrement(&self, key: &str) -> Result<(), Report> {
        let mut conn = self.get_multiplexed_async_connection().await?;

        // DECR but floor at 0 to avoid negative counts
        let script = redis::Script::new(
            r"
            local key = KEYS[1]
            local current = tonumber(redis.call('GET', key) or '0')
            if current > 0 then
                redis.call('DECR', key)
            end
            return 0
            ",
        );

        script.key(key).invoke_async::<i64>(&mut conn).await?;

        Ok(())
    }
}

/// Redis operations for limits whose actions cost more than one each.
///
/// Separate from [`RedisRateLimitOps`] so clients that only count single
/// actions need not provide it.
pub trait RedisRateBudgetOps {
    /// Atomically add `cost` to the counter when the sum stays within
    /// `max_count`.
    ///
    /// Uses a Lua script to avoid TOCTOU races between reading the count and
    /// adding to it. Returns `(allowed, current_count, ttl_seconds_if_denied)`.
    fn check_and_add(
        &self,
        key: &str,
        max_count: u64,
        expiry_seconds: u64,
        cost: u64,
    ) -> impl std::future::Future<Output = Result<(bool, u64, Option<u64>), Report>> + Send;
}

impl RedisRateBudgetOps for redis::Client {
    async fn check_and_add(
        &self,
        key: &str,
        max_count: u64,
        expiry_seconds: u64,
        cost: u64,
    ) -> Result<(bool, u64, Option<u64>), Report> {
        let mut conn = self.get_multiplexed_async_connection().await?;
        check_and_add(&mut conn, key, max_count, expiry_seconds, cost).await
    }
}

/// Every spend goes over the manager's one multiplexed connection, as the
/// token bucket's takes do: a caller that spends per action (the streamed
/// sync charges every page) would otherwise open a connection per spend.
impl RedisRateBudgetOps for redis::aio::ConnectionManager {
    async fn check_and_add(
        &self,
        key: &str,
        max_count: u64,
        expiry_seconds: u64,
        cost: u64,
    ) -> Result<(bool, u64, Option<u64>), Report> {
        check_and_add(&mut self.clone(), key, max_count, expiry_seconds, cost).await
    }
}

/// [`RATE_BUDGET_SCRIPT`] over `conn`.
async fn check_and_add(
    conn: &mut impl redis::aio::ConnectionLike,
    key: &str,
    max_count: u64,
    expiry_seconds: u64,
    cost: u64,
) -> Result<(bool, u64, Option<u64>), Report> {
    let (allowed, count, ttl): (i64, i64, i64) = RATE_BUDGET_SCRIPT
        .key(key)
        .arg(max_count)
        .arg(expiry_seconds)
        .arg(cost)
        .invoke_async(conn)
        .await?;

    // `TTL` is 0 for a live key under a second from expiry, so that still
    // waits a second; -1 (no expiry) and -2 (gone) fall back to the window.
    let ttl = u64::try_from(ttl).ok().map(|ttl| ttl.max(1));
    Ok((allowed == 1, count as u64, ttl))
}

impl<R: RedisRateBudgetOps + Send + Sync + 'static> RateBudgetPort for RedisRateLimitAdapter<R> {
    async fn spend(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
        cost: u64,
    ) -> Result<Result<u64, RateLimitExceeded>, Report> {
        let (allowed, current_count, ttl) = self
            .redis
            .check_and_add(
                &redis_key(&key),
                config.max_count,
                config.window.as_secs(),
                cost,
            )
            .await?;

        if allowed {
            Ok(Ok(current_count))
        } else {
            let retry_after =
                std::time::Duration::from_secs(ttl.unwrap_or(config.window.as_secs()));
            Ok(Err(RateLimitExceeded {
                current_count,
                max_count: config.max_count,
                retry_after,
            }))
        }
    }
}

impl<R: RedisRateLimitOps + Send + Sync + 'static> RateLimitPort for RedisRateLimitAdapter<R> {
    async fn check(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitResult, Report> {
        let key_str = redis_key(&key);

        let (allowed, current_count, ttl) = self
            .redis
            .check_and_increment(&key_str, config.max_count, config.window.as_secs())
            .await?;

        if allowed {
            Ok(RateLimitResult::Ok(RateLimitOk {
                current_count,
                key,
                config,
            }))
        } else {
            let retry_after =
                std::time::Duration::from_secs(ttl.unwrap_or(config.window.as_secs()));
            Ok(RateLimitResult::Err(RateLimitExceeded {
                current_count,
                max_count: config.max_count,
                retry_after,
            }))
        }
    }

    async fn decrement(&self, key: &RateLimitKey) -> Result<(), Report> {
        let key_str = redis_key(key);
        self.redis.decrement(&key_str).await
    }
}

impl<R: RedisTokenBucketOps + Send + Sync + 'static> TokenBucketPort for RedisRateLimitAdapter<R> {
    async fn take(
        &self,
        key: RateLimitKey,
        config: TokenBucketConfig,
    ) -> Result<TokenBucketResult, Report> {
        let refill_ms = u64::try_from(config.refill_interval.as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        let (taken, remaining, retry_after_ms) = self
            .redis
            .take_token(&token_bucket_key(&key), config.capacity, refill_ms)
            .await?;

        if taken {
            Ok(TokenBucketResult::Taken { remaining })
        } else {
            Ok(TokenBucketResult::Empty {
                retry_after: Duration::from_millis(retry_after_ms),
            })
        }
    }
}
