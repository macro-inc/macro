//! A service-wide ceiling on new accounts made by email code.
//!
//! `POST /login/passwordless` makes the account as soon as a code is asked for
//! (unless the request is `existing_account_only`), so a client that rotates
//! addresses and client IPs makes accounts as fast as it can send requests:
//! every per-address and per-IP limit sees each request once. This counts every
//! request that would make an account, across the service, and refuses new
//! addresses while the count runs far above normal sign-up traffic. Addresses
//! FusionAuth already knows, which is every account that can sign in, never
//! reach the count and always get their code.
//!
//! Refused requests are counted too, so a burst keeps the ceiling shut until
//! it stops, and the ceiling opens on its own once the windows slide past it.

#[cfg(test)]
mod test;

use std::future::Future;

use chrono::{DateTime, Utc};

/// New addresses in the trailing five minutes above which more are refused.
pub(crate) const FIVE_MINUTE_CEILING: u64 = 10;

/// New addresses in the trailing hour above which more are refused.
pub(crate) const HOUR_CEILING: u64 = 35;

/// New addresses asked for in each trailing window, the current one included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NewAddressCounts {
    /// The current minute and the four before it.
    pub last_five_minutes: u64,
    /// The current minute and the 59 before it.
    pub last_hour: u64,
}

/// Counts new addresses asked for by email code across the service.
pub(crate) trait NewAddressCounter {
    /// Counts one new address at `at` and returns each window's count, this
    /// one included. Concurrent calls each see a distinct count.
    fn count_new_address(
        &self,
        at: DateTime<Utc>,
    ) -> impl Future<Output = anyhow::Result<NewAddressCounts>> + Send;
}

/// The window whose ceiling refused an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum CeilingWindow {
    FiveMinutes,
    Hour,
}

/// Whether a new address may have an account made for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(crate) enum Admission {
    /// Under both ceilings.
    Admitted,
    /// The counter failed; admitted, since a ceiling that cannot count must
    /// not close sign-up.
    Uncounted,
    /// Over a ceiling: make no account and send no code.
    Refused(CeilingWindow),
}

impl Admission {
    /// Whether the address must be turned away.
    pub(crate) fn is_refused(self) -> bool {
        matches!(self, Self::Refused(_))
    }
}

/// Counts a new address asked for at `at` and decides whether it may have an
/// account made for it.
#[tracing::instrument(
    name = "auth.email_code_signup.ceiling",
    skip_all,
    fields(
        last_five_minutes = tracing::field::Empty,
        last_hour = tracing::field::Empty,
        outcome = tracing::field::Empty,
    )
)]
pub(crate) async fn admit_new_address<C: NewAddressCounter>(
    counter: &C,
    at: DateTime<Utc>,
) -> Admission {
    let admission = match counter.count_new_address(at).await {
        Ok(counts) => {
            let span = tracing::Span::current();
            span.record("last_five_minutes", counts.last_five_minutes);
            span.record("last_hour", counts.last_hour);
            judge(counts)
        }
        Err(error) => {
            tracing::error!(error = ?error, "email_code_signup_ceiling_uncounted");
            Admission::Uncounted
        }
    };

    tracing::Span::current().record("outcome", <&'static str>::from(admission));
    if let Admission::Refused(window) = admission {
        tracing::warn!(
            window = <&'static str>::from(window),
            "email_code_signup_ceiling_reached"
        );
    }
    admission
}

fn judge(counts: NewAddressCounts) -> Admission {
    if counts.last_five_minutes > FIVE_MINUTE_CEILING {
        Admission::Refused(CeilingWindow::FiveMinutes)
    } else if counts.last_hour > HOUR_CEILING {
        Admission::Refused(CeilingWindow::Hour)
    } else {
        Admission::Admitted
    }
}
