//! Accounts' use cases over its ports: reading and changing customers and
//! their keys, provisioning, email verification (`verification`) and signup
//! (`signup`). The inbound adapter parses and answers; every rule lives here.

use std::sync::Arc;

use chrono::Utc;
use uuid::Uuid;

use connect_core::domain::{CustomerApiKey, Error};

use super::{
    models::{ApiKey, Customer, CustomerChanges, NewCustomer, Period, UsageRow},
    ports::{AccountRepository, Mailer},
    validation,
};

mod signup;
mod verification;

pub use signup::{
    ACCOUNTS_PER_EMAIL_PER_DAY, ACCOUNTS_PER_IP_PER_HOUR, IP_WINDOW, IpLimiter, SignedUpAccount,
    Signup, SignupError,
};
pub use verification::{LINKS_PER_HOUR, ResendError};

/// Accounts' use cases. Built once per router from the ports the deployment
/// has: `mailer` is `None` where it has no mail.
pub struct AccountsService {
    accounts: Arc<dyn AccountRepository>,
    mailer: Option<Arc<dyn Mailer>>,
    /// The deployment's public URL, without a trailing slash: links in mail
    /// and on pages start with it.
    public_base: String,
}

impl AccountsService {
    /// The service over these ports.
    pub fn new(
        accounts: Arc<dyn AccountRepository>,
        mailer: Option<Arc<dyn Mailer>>,
        public_base: String,
    ) -> Self {
        Self {
            accounts,
            mailer,
            public_base,
        }
    }

    /// The customer, counted over `period`; `NotFound` when there is none.
    pub async fn customer(&self, id: Uuid, period: Period) -> Result<Customer, Error> {
        self.accounts
            .customers(Some(id), period)
            .await?
            .pop()
            .ok_or(Error::NotFound)
    }

    /// Every customer by creation time, counted over `period`.
    pub async fn customers(&self, period: Period) -> Result<Vec<Customer>, Error> {
        self.accounts.customers(None, period).await
    }

    /// The customer's keys, newest first, revoked ones included.
    pub async fn keys(&self, id: Uuid) -> Result<Vec<ApiKey>, Error> {
        self.accounts.keys(id).await
    }

    /// The customer and its usage rows for `period`.
    pub async fn usage(
        &self,
        id: Uuid,
        period: Period,
    ) -> Result<(Customer, Vec<UsageRow>), Error> {
        let customer = self.customer(id, period).await?;
        let rows = self.accounts.usage(id, period).await?;
        Ok((customer, rows))
    }

    /// A customer changes its own account. A new account email that leaves a
    /// self-serve customer unproven is mailed a link (see
    /// [`AccountsService::email_changed`]); the change stands either way.
    pub async fn update_account(
        &self,
        id: Uuid,
        changes: &CustomerChanges,
    ) -> Result<Customer, Error> {
        let period = Period::containing(Utc::now());
        let previous_email = match changes.billing_email {
            Some(_) => Some(self.customer(id, period).await?.billing_email),
            None => None,
        };
        self.update_customer(id, changes).await?;
        let updated = self.customer(id, period).await?;
        if let Some(previous) = previous_email {
            self.email_changed(&updated, previous.as_deref()).await;
        }
        Ok(updated)
    }

    /// Applies `changes`; `NotFound` when there is no such customer.
    pub async fn update_customer(&self, id: Uuid, changes: &CustomerChanges) -> Result<(), Error> {
        if self.accounts.update_customer(id, changes).await? {
            Ok(())
        } else {
            Err(Error::NotFound)
        }
    }

    /// A new key for the customer the request authenticated as, with an
    /// optional label (`invalid_key_name` when unfit).
    pub async fn create_key(
        &self,
        id: Uuid,
        name: Option<&str>,
    ) -> Result<(ApiKey, CustomerApiKey), Error> {
        let name = validation::valid_key_name(name)?;
        self.accounts.create_key(id, name.as_deref()).await
    }

    /// A new key for a customer the operator names: `NotFound` before the
    /// label is looked at when there is no such customer.
    pub async fn create_key_for(
        &self,
        id: Uuid,
        name: Option<&str>,
    ) -> Result<(ApiKey, CustomerApiKey), Error> {
        self.customer(id, Period::containing(Utc::now())).await?;
        self.create_key(id, name).await
    }

    /// Revokes the customer's key. With `keep_last` (a customer revoking its
    /// own), refuses the only active one.
    pub async fn revoke_key(
        &self,
        id: Uuid,
        key_id: Uuid,
        keep_last: bool,
    ) -> Result<ApiKey, Error> {
        self.accounts.revoke_key(id, key_id, keep_last).await
    }

    /// Creates the customer with its first key. The fields are taken as
    /// already validated.
    #[tracing::instrument(
        name = "accounts.provision",
        skip_all,
        fields(customer_id = tracing::field::Empty)
    )]
    pub async fn provision(&self, customer: &NewCustomer) -> Result<(Uuid, CustomerApiKey), Error> {
        let (id, secret) = self.accounts.create_account(customer).await?;
        tracing::Span::current().record("customer_id", tracing::field::display(id));
        Ok((id, secret))
    }
}

/// An error's code, for a span or a log: the code it is answered with, or
/// its kind where that says more.
pub(crate) fn error_kind(error: &Error) -> &'static str {
    match error {
        Error::NotFound => "not_found",
        Error::NeedsReauth => "needs_reauth",
        Error::InvalidKey => "invalid_key",
        Error::InvalidRequest(code) | Error::Conflict(code) => code,
        Error::InvalidState => "invalid_state",
        Error::OAuth => "oauth_failed",
        Error::Storage(_) => "storage",
        Error::Cipher => "cipher",
    }
}

#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod test;
