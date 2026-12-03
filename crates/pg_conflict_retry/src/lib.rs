//! Retry a Postgres transaction that the server aborted to break a deadlock
//! or a serialization conflict.
//!
//! Foreign-key cascades of unrelated deletes (a profile, a table, a
//! database) lock rows in an order Postgres decides, and can cross. The
//! server then aborts one transaction (SQLSTATE `40P01`, or `40001` under
//! serializable isolation), and the standard remedy is to run that
//! transaction again. Wrap a whole transaction, never part of one: the
//! aborted attempt rolled back, so the retry starts clean.

#[cfg(test)]
mod test;

use std::future::Future;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tokio_retry::RetryIf;
use tokio_retry::strategy::{ExponentialBackoff, jitter};

/// Attempts in all, the first included.
pub const ATTEMPTS: usize = 3;

/// Whether Postgres aborted the transaction to break a deadlock or a
/// serialization conflict, so running it again may succeed.
pub fn is_conflict(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database| database.code())
        .is_some_and(|code| is_conflict_code(&code))
}

/// Whether `error`, or anything in its `source()` chain, is a Postgres
/// abort [`is_conflict`] would retry. Adapters wrap the driver's error in
/// their own types, some transparently (whose `source()` then skips the
/// `sqlx::Error` and yields the boxed server error it holds), so both the
/// driver's error and the server's are recognised wherever they sit.
pub fn caused_by_conflict(error: &(dyn std::error::Error + 'static)) -> bool {
    std::iter::successors(Some(error), |error| error.source()).any(|link| {
        if let Some(error) = link.downcast_ref::<sqlx::Error>() {
            return is_conflict(error);
        }
        link.downcast_ref::<Box<dyn sqlx::error::DatabaseError>>()
            .and_then(|database| database.code())
            .is_some_and(|code| is_conflict_code(&code))
    })
}

fn is_conflict_code(code: &str) -> bool {
    code == "40P01" || code == "40001"
}

/// Run `transaction` again, up to [`ATTEMPTS`] in all with a short
/// jittered backoff, while it fails with an error `conflict` calls a
/// [`is_conflict`] abort. When it was retried, records how many times on
/// the current span's `conflict_retries` field, which the caller declares
/// `tracing::field::Empty`.
pub async fn retry_conflicts<Value, Error, Transaction, Attempt>(
    conflict: impl Fn(&Error) -> bool,
    mut transaction: Transaction,
) -> Result<Value, Error>
where
    Transaction: FnMut() -> Attempt,
    Attempt: Future<Output = Result<Value, Error>>,
{
    let attempts = AtomicU32::new(0);
    let backoff = ExponentialBackoff::from_millis(2)
        .factor(10)
        .max_delay(Duration::from_millis(200))
        .map(jitter)
        .take(ATTEMPTS - 1);
    let result = RetryIf::start(
        backoff,
        || {
            attempts.fetch_add(1, Ordering::Relaxed);
            transaction()
        },
        |error: &Error| conflict(error),
    )
    .await;
    let retries = attempts.load(Ordering::Relaxed).saturating_sub(1);
    if retries > 0 {
        tracing::Span::current().record("conflict_retries", retries);
    }
    result
}
