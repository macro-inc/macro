use anyhow::Context;

/// Increments a value in redis with the expiry
pub async fn incr_with_expiry(
    client: &redis::Client,
    key: &str,
    expiry_seconds: i64,
) -> anyhow::Result<()> {
    let mut redis_connection = client
        .get_multiplexed_async_connection()
        .await
        .context("unable to connect to redis")?;

    redis::pipe()
        .atomic()
        .incr(key, 1)
        .expire(key, expiry_seconds)
        .exec_async(&mut redis_connection)
        .await
        .with_context(|| format!("failed to increment and set expiry for key {}", key))?;

    Ok(())
}

/// Increments multiple values in redis with the provided expiry
pub async fn incr_with_expiry_bulk(
    client: &redis::Client,
    keys: &[String],
    expiry_seconds: i64,
) -> anyhow::Result<()> {
    let mut redis_connection = client
        .get_multiplexed_async_connection()
        .await
        .context("unable to connect to redis")?;

    for key in keys {
        redis::pipe()
            .atomic()
            .incr(key, 1)
            .expire(key, expiry_seconds)
            .exec_async(&mut redis_connection)
            .await
            .with_context(|| format!("failed to increment and set expiry for key {}", key))?;
    }

    Ok(())
}

/// Counts one more action in a fixed window and returns the count, this one
/// included. The first count starts the window and later ones never extend
/// it. One script, so concurrent callers each see a distinct count: compare
/// the result against the limit, never read the counter before counting.
pub async fn incr_in_window(
    client: &redis::Client,
    key: &str,
    window_seconds: i64,
) -> anyhow::Result<u64> {
    const INCR_IN_WINDOW: &str = r"
local count = redis.call('INCR', KEYS[1])
if redis.call('TTL', KEYS[1]) < 0 then
  redis.call('EXPIRE', KEYS[1], ARGV[1])
end
return count
";
    let mut redis_connection = client
        .get_multiplexed_async_connection()
        .await
        .context("unable to connect to redis")?;

    redis::Script::new(INCR_IN_WINDOW)
        .key(key)
        .arg(window_seconds)
        .invoke_async::<u64>(&mut redis_connection)
        .await
        // Keys can hold an email address: keep them out of the error.
        .context("failed to count in window")
}
