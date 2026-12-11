use anyhow::Context;

#[cfg(test)]
mod test;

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

/// Counts one more action at `now_unix_seconds` and returns how many actions
/// each of `windows_minutes` holds, this one included, in the order given.
///
/// Unlike [`incr_in_window`], the windows slide: a window of `n` minutes is
/// the current minute and the `n - 1` before it, so a burst straddling a
/// window's start is still counted together. Counts live in one-minute
/// buckets of one hash at `key`, which keeps at most the longest window's
/// minutes and expires once that long passes with no action. One script, so
/// concurrent callers each see a distinct count: compare the result against
/// the limit, never read the counter before counting.
///
/// The caller's clock picks the minute; callers sharing a key need clocks
/// that agree to well within a minute.
pub async fn incr_in_sliding_windows(
    client: &redis::Client,
    key: &str,
    now_unix_seconds: u64,
    windows_minutes: &[u32],
) -> anyhow::Result<Vec<u64>> {
    const INCR_IN_SLIDING_WINDOWS: &str = include_str!("incr/sliding_windows.lua");

    anyhow::ensure!(
        !windows_minutes.is_empty() && !windows_minutes.contains(&0),
        "sliding windows need at least one window, each a minute or longer"
    );

    let mut redis_connection = client
        .get_multiplexed_async_connection()
        .await
        .context("unable to connect to redis")?;

    let script = redis::Script::new(INCR_IN_SLIDING_WINDOWS);
    let mut invocation = script.key(key);
    invocation.arg(now_unix_seconds / 60);
    for window in windows_minutes {
        invocation.arg(window);
    }

    invocation
        .invoke_async::<Vec<u64>>(&mut redis_connection)
        .await
        .context("failed to count in sliding windows")
}
