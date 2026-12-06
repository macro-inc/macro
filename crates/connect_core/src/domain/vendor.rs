//! What a vendor's failure means, decided once for every call Connect makes
//! to a vendor: token exchange, refresh, revoke, client registration, and the
//! API connectors' calls.
//!
//! A vendor that fails (no answer, a timeout, a 5xx, a 408 or a 429) may
//! answer the same request a moment later: it is tried again or reported as
//! "try again", and never ends a grant. A vendor that refuses (any other 4xx)
//! will refuse again: it is never tried again, and a refused grant or client
//! is the user's to reconnect. Each call site used to decide this alone, and
//! they got it wrong in turn (a 5xx ended grants, a refresh blip failed an
//! export).

use std::{future::Future, time::Duration};

/// How a vendor call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VendorFailure {
    /// The vendor failed rather than refused: no answer, a timeout, a 5xx,
    /// a 408 or a 429. The same request may work later.
    Transient,
    /// The vendor answered and refused. The same request won't work again.
    Final,
}

impl VendorFailure {
    /// A vendor's HTTP status: `None` when it succeeded (2xx), else what its
    /// failure means. A 5xx is transient whatever its body names.
    pub fn of_status(status: u16) -> Option<Self> {
        match status {
            200..=299 => None,
            408 | 429 | 500..=599 => Some(Self::Transient),
            _ => Some(Self::Final),
        }
    }

    /// Whether the same request may work later.
    pub fn is_transient(self) -> bool {
        self == Self::Transient
    }
}

/// The pauses before each new try of a transient failure: three tries in
/// all, so one blip doesn't fail the call.
#[cfg(not(any(test, feature = "test-support")))]
pub const BACKOFF: [Duration; 2] = [Duration::from_millis(250), Duration::from_secs(1)];
/// Tests count the tries, not the pauses.
#[cfg(any(test, feature = "test-support"))]
pub const BACKOFF: [Duration; 2] = [Duration::from_millis(10), Duration::from_millis(40)];
/// No new try starts this long after the first did: a vendor that times out
/// (30 seconds) isn't waited on twice.
pub const RETRY_WINDOW: Duration = Duration::from_secs(10);
/// The longest wait a vendor's Retry-After gets. Asked for longer, the call
/// fails now as "try again" rather than hold its caller past the window.
pub const MAX_VENDOR_WAIT: Duration = Duration::from_secs(5);

/// What a failed try means for the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// Final, or not safe to send again: no new try.
    Never,
    /// Transient: try again after the next [`BACKOFF`] pause.
    Backoff,
    /// Transient, and the vendor said when to come back (its Retry-After):
    /// no new try before then. Exa answers a refresh with a 429 and
    /// Retry-After: 5, and three tries inside its five seconds are three
    /// more 429s.
    After(Duration),
}

/// How long a call keeps trying a vendor that fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    /// The pause before each new try: one more try than pauses.
    pub backoff: &'static [Duration],
    /// No new try starts this long after the first one did.
    pub last_start: Duration,
    /// The longest Retry-After waited for. Asked for longer, the call fails
    /// now as "try again", since no try before it would be answered.
    pub longest_wait: Duration,
}

/// Every vendor call's patience unless it says otherwise: three tries
/// inside [`RETRY_WINDOW`].
pub const PATIENCE: Patience = Patience {
    backoff: &BACKOFF,
    last_start: RETRY_WINDOW,
    longest_wait: MAX_VENDOR_WAIT,
};

/// After a failed try: stop, or try again after a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// No new try.
    Stop,
    /// Try again after this pause.
    After(Duration),
}

/// Whether to try again after the `tries`th try failed, `elapsed` after the
/// first started. The pause is the vendor's wait when it asked for one longer
/// than the backoff; no new try starts after `last_start`.
pub fn next_try(patience: &Patience, tries: u32, elapsed: Duration, retry: Retry) -> Next {
    let asked = match retry {
        Retry::Never => return Next::Stop,
        Retry::Backoff => None,
        Retry::After(wait) if wait > patience.longest_wait => return Next::Stop,
        Retry::After(wait) => Some(wait),
    };
    let Some(backoff) = (tries as usize)
        .checked_sub(1)
        .and_then(|index| patience.backoff.get(index))
    else {
        return Next::Stop;
    };
    let pause = asked.map_or(*backoff, |wait| wait.max(*backoff));
    if elapsed + pause > patience.last_start {
        return Next::Stop;
    }
    Next::After(pause)
}

/// Runs `call`, and again after each [`BACKOFF`] pause while its error is
/// transient, until it succeeds, fails finally, runs out of pauses, or the
/// next try would start after [`RETRY_WINDOW`]. Returns the last result and
/// how many tries it took.
///
/// Only for a call that is safe to send again: a token or registration
/// request, a revocation, a read, a write with an idempotency key.
pub async fn retry_transient<T, E, F, Fut>(
    call: F,
    transient: impl Fn(&E) -> bool,
) -> (Result<T, E>, u32)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    retry_as_asked(&PATIENCE, call, |error| {
        if transient(error) {
            Retry::Backoff
        } else {
            Retry::Never
        }
    })
    .await
}

/// [`retry_transient`] for a call whose failure can say when to try again
/// ([`Retry::After`]), as long as `patience` lasts ([`next_try`]).
pub async fn retry_as_asked<T, E, F, Fut>(
    patience: &Patience,
    mut call: F,
    retry: impl Fn(&E) -> Retry,
) -> (Result<T, E>, u32)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let started = tokio::time::Instant::now();
    let mut tries = 0_u32;
    loop {
        tries += 1;
        let result = call().await;
        let Err(error) = &result else {
            return (result, tries);
        };
        match next_try(patience, tries, started.elapsed(), retry(error)) {
            Next::Stop => return (result, tries),
            Next::After(pause) => tokio::time::sleep(pause).await,
        }
    }
}

#[cfg(test)]
mod test;
