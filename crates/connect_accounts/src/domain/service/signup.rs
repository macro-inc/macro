//! Self-serve signup: a company makes its own account and first key from an
//! email address alone, then proves the address by the mailed link. Signup
//! is limited per client IP, per email and per day.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration as StdDuration, Instant},
};

use chrono::{Duration, Utc};
use tracing::field::{Empty, display};

use connect_core::domain::{CustomerApiKey, Error, models::validate_origin};

use super::AccountsService;
use crate::domain::{
    models::{ApiKey, Customer, NewCustomer, Period},
    validation,
};

/// Accounts one client IP may create per rolling hour.
pub const ACCOUNTS_PER_IP_PER_HOUR: usize = 5;
/// The rolling window [`ACCOUNTS_PER_IP_PER_HOUR`] counts over.
pub const IP_WINDOW: StdDuration = StdDuration::from_secs(60 * 60);
/// Self-serve accounts one account email may have created in the last 24
/// hours.
pub const ACCOUNTS_PER_EMAIL_PER_DAY: u64 = 3;

/// The accounts each client IP created within the last [`IP_WINDOW`], in
/// memory. Only IPs that created an account are kept, and old entries are
/// pruned on every record, so it holds at most a window's worth of signups.
#[derive(Default)]
pub struct IpLimiter {
    created: Mutex<HashMap<String, Vec<Instant>>>,
}

impl IpLimiter {
    /// Whether `ip` may create another account now.
    pub fn allows(&self, ip: &str) -> bool {
        let created = self
            .created
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        created.get(ip).is_none_or(|times| {
            times
                .iter()
                .filter(|time| time.elapsed() < IP_WINDOW)
                .count()
                < ACCOUNTS_PER_IP_PER_HOUR
        })
    }

    /// Counts an account `ip` created.
    pub fn record(&self, ip: &str) {
        let mut created = self
            .created
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        created.retain(|_, times| {
            times.retain(|time| time.elapsed() < IP_WINDOW);
            !times.is_empty()
        });
        created
            .entry(ip.to_owned())
            .or_default()
            .push(Instant::now());
    }
}

/// What a signup asks for, as typed.
pub struct Signup {
    /// The account email: the only field required.
    pub email: String,
    /// The account's name; the email when blank.
    pub name: Option<String>,
    /// Origins its users may be sent back to; none is fine.
    pub redirect_origins: Vec<String>,
}

/// The account a signup made. Its `Debug` redacts the key's secret but
/// shows the customer, account email included: never log it.
#[derive(Debug)]
pub struct SignedUpAccount {
    /// The new customer.
    pub customer: Customer,
    /// Its first key.
    pub key: ApiKey,
    /// The first key's secret, shown this once.
    pub secret: CustomerApiKey,
}

/// Why a signup made no account.
#[derive(Debug, thiserror::Error)]
pub enum SignupError {
    /// The IP, the email or the day is over its limit: 429 `signup_limit`.
    #[error("signup limit reached")]
    Limited,
    /// The request was invalid, or storage failed: answered as the error.
    #[error(transparent)]
    Failed(#[from] Error),
}

impl AccountsService {
    /// Signs a company up: validates, applies the limits (`ip`'s hourly one,
    /// then the email's and the day's `daily_limit`), creates the account,
    /// and mails the link that proves the email. The account stands when
    /// the link can't be sent: it stays unproven, and its key asks for
    /// another.
    #[tracing::instrument(
        name = "accounts.signup",
        skip_all,
        fields(customer_id = Empty, outcome = Empty)
    )]
    pub async fn sign_up(
        &self,
        signup: Signup,
        ip: &str,
        limiter: &IpLimiter,
        daily_limit: u32,
    ) -> Result<SignedUpAccount, SignupError> {
        let result = self.create_signup(signup, ip, limiter, daily_limit).await;
        tracing::Span::current().record(
            "outcome",
            match &result {
                Ok(_) => "created",
                Err(SignupError::Limited) => "signup_limit",
                Err(SignupError::Failed(error)) => super::error_kind(error),
            },
        );
        result
    }

    async fn create_signup(
        &self,
        signup: Signup,
        ip: &str,
        limiter: &IpLimiter,
        daily_limit: u32,
    ) -> Result<SignedUpAccount, SignupError> {
        let email = validation::valid_billing_email(&signup.email)?;
        let name = validation::valid_name(
            signup
                .name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or(&email),
        )?;
        signup
            .redirect_origins
            .iter()
            .try_for_each(|origin| validate_origin(origin))?;

        if !limiter.allows(ip) {
            return Err(SignupError::Limited);
        }
        let since = Utc::now() - Duration::hours(24);
        if self.accounts.signups_by_email_since(&email, since).await? >= ACCOUNTS_PER_EMAIL_PER_DAY
        {
            return Err(SignupError::Limited);
        }
        if self.accounts.signups_since(since).await? >= u64::from(daily_limit) {
            return Err(SignupError::Limited);
        }

        let customer = NewCustomer {
            name,
            redirect_origins: signup.redirect_origins,
            billing_email: Some(email),
            self_serve: true,
        };
        let (id, secret) = self.provision(&customer).await?;
        tracing::Span::current().record("customer_id", display(id));
        limiter.record(ip);
        if let Some(email) = &customer.billing_email
            && let Err(error) = self.send_verification(id, email).await
        {
            tracing::warn!(
                error.kind = super::error_kind(&error),
                customer_id = %id,
                "signup verification link was not sent"
            );
        }
        let created = self.customer(id, Period::containing(Utc::now())).await?;
        let key = self
            .accounts
            .keys(id)
            .await?
            .into_iter()
            .next()
            .ok_or(Error::NotFound)?;
        Ok(SignedUpAccount {
            customer: created,
            key,
            secret,
        })
    }
}

#[cfg(test)]
mod test;
