//! Hand-written fakes of accounts' ports, for the service's tests.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use connect_core::domain::{CustomerApiKey, Error, MailError};

use crate::domain::{
    AccountRepository, AccountsService, ApiKey, AuthenticatedKey, Customer, CustomerChanges,
    Mailer, NewCustomer, Period, UsageKind, UsageRow,
};

pub(crate) const BASE: &str = "https://connect.example";

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap()
}

/// A customer as a test sets it up.
pub(crate) fn customer(id: Uuid) -> Customer {
    Customer {
        id,
        name: "Acme".to_owned(),
        suspended: false,
        redirect_origins: vec!["https://acme.example".to_owned()],
        billing_email: Some("owner@acme.example".to_owned()),
        created_at: Utc::now(),
        active_keys: 1,
        active_users: 3,
        requests: 10,
        self_serve: false,
        email_verified_at: Some(Utc::now()),
    }
}

fn key(id: Uuid) -> ApiKey {
    ApiKey {
        id,
        name: None,
        prefix: format!("ck_{}", &id.simple().to_string()[..4]),
        created_at: Utc::now(),
        last_used_at: None,
        revoked_at: None,
    }
}

fn secret(id: Uuid) -> CustomerApiKey {
    CustomerApiKey::new(format!("ck_{id}_{}", "a".repeat(43))).unwrap()
}

/// A verification link as the repository keeps it.
pub(crate) struct Verification {
    pub(crate) customer_id: Uuid,
    pub(crate) email: String,
    pub(crate) token_hash: [u8; 32],
    pub(crate) used: bool,
}

/// An in-memory `AccountRepository`. Counts a customer over any period the
/// same way, and records every write a test asks about.
#[derive(Default)]
pub(crate) struct FakeAccounts {
    pub(crate) customers: Mutex<Vec<Customer>>,
    pub(crate) keys: Mutex<HashMap<Uuid, Vec<ApiKey>>>,
    pub(crate) verifications: Mutex<Vec<Verification>>,
    /// Self-serve signups by account email.
    pub(crate) signups: Mutex<Vec<String>>,
    /// Every storage call fails while set.
    pub(crate) failing: Mutex<bool>,
}

impl FakeAccounts {
    pub(crate) fn with(customers: Vec<Customer>) -> Arc<Self> {
        let fake = Self::default();
        for customer in &customers {
            locked(&fake.keys).insert(customer.id, vec![key(Uuid::now_v7())]);
        }
        *locked(&fake.customers) = customers;
        Arc::new(fake)
    }

    pub(crate) fn customer(&self, id: Uuid) -> Option<Customer> {
        locked(&self.customers)
            .iter()
            .find(|customer| customer.id == id)
            .cloned()
    }

    fn check(&self) -> Result<(), Error> {
        if *locked(&self.failing) {
            let error = std::io::Error::other("storage failed for owner@acme.example");
            return Err(Error::Storage(rootcause::Report::new(error).into_dynamic()));
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl AccountRepository for FakeAccounts {
    async fn authenticate_key(&self, _key: &str) -> Result<AuthenticatedKey, Error> {
        unimplemented!("not used by the service")
    }

    async fn record_usage(
        &self,
        _customer_id: Uuid,
        _key_id: Uuid,
        _kind: UsageKind,
        _user_id: Option<&str>,
    ) -> Result<(), Error> {
        unimplemented!("not used by the service")
    }

    async fn record_active_user(&self, _customer_id: Uuid, _user_id: &str) -> Result<(), Error> {
        unimplemented!("not used by the service")
    }

    async fn customers(&self, id: Option<Uuid>, _period: Period) -> Result<Vec<Customer>, Error> {
        self.check()?;
        Ok(locked(&self.customers)
            .iter()
            .filter(|customer| id.is_none_or(|id| customer.id == id))
            .cloned()
            .collect())
    }

    async fn signups_since(&self, _since: DateTime<Utc>) -> Result<u64, Error> {
        self.check()?;
        Ok(locked(&self.signups).len() as u64)
    }

    async fn signups_by_email_since(
        &self,
        email: &str,
        _since: DateTime<Utc>,
    ) -> Result<u64, Error> {
        self.check()?;
        Ok(locked(&self.signups)
            .iter()
            .filter(|signed| signed.eq_ignore_ascii_case(email))
            .count() as u64)
    }

    async fn create_account(&self, new: &NewCustomer) -> Result<(Uuid, CustomerApiKey), Error> {
        self.check()?;
        let id = Uuid::now_v7();
        let customer = Customer {
            name: new.name.clone(),
            redirect_origins: new.redirect_origins.clone(),
            billing_email: new.billing_email.clone(),
            self_serve: new.self_serve,
            email_verified_at: (!new.self_serve).then(Utc::now),
            active_users: 0,
            requests: 0,
            ..customer(id)
        };
        locked(&self.customers).push(customer);
        if new.self_serve
            && let Some(email) = &new.billing_email
        {
            locked(&self.signups).push(email.clone());
        }
        let first = key(Uuid::now_v7());
        locked(&self.keys).insert(id, vec![first]);
        Ok((id, secret(id)))
    }

    async fn update_customer(&self, id: Uuid, changes: &CustomerChanges) -> Result<bool, Error> {
        self.check()?;
        let mut customers = locked(&self.customers);
        let Some(customer) = customers.iter_mut().find(|customer| customer.id == id) else {
            return Ok(false);
        };
        if let Some(name) = &changes.name {
            customer.name.clone_from(name);
        }
        if let Some(origins) = &changes.redirect_origins {
            customer.redirect_origins.clone_from(origins);
        }
        if let Some(email) = &changes.billing_email {
            let changed = !customer
                .billing_email
                .as_deref()
                .zip(email.as_deref())
                .is_some_and(|(old, new)| old.eq_ignore_ascii_case(new));
            if changed && customer.self_serve {
                customer.email_verified_at = None;
            }
            customer.billing_email.clone_from(email);
        }
        if let Some(suspended) = changes.suspended {
            customer.suspended = suspended;
        }
        if let Some(self_serve) = changes.self_serve {
            customer.self_serve = self_serve;
        }
        Ok(true)
    }

    async fn keys(&self, customer_id: Uuid) -> Result<Vec<ApiKey>, Error> {
        self.check()?;
        Ok(locked(&self.keys)
            .get(&customer_id)
            .cloned()
            .unwrap_or_default())
    }

    async fn create_key(
        &self,
        customer_id: Uuid,
        name: Option<&str>,
    ) -> Result<(ApiKey, CustomerApiKey), Error> {
        self.check()?;
        let key = ApiKey {
            name: name.map(str::to_owned),
            ..key(Uuid::now_v7())
        };
        locked(&self.keys)
            .entry(customer_id)
            .or_default()
            .insert(0, key.clone());
        Ok((key, secret(customer_id)))
    }

    async fn revoke_key(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        keep_last: bool,
    ) -> Result<ApiKey, Error> {
        self.check()?;
        let mut keys = locked(&self.keys);
        let keys = keys.get_mut(&customer_id).ok_or(Error::NotFound)?;
        let others_active = keys
            .iter()
            .any(|key| key.id != key_id && key.revoked_at.is_none());
        let key = keys
            .iter_mut()
            .find(|key| key.id == key_id)
            .ok_or(Error::NotFound)?;
        if key.revoked_at.is_none() && keep_last && !others_active {
            return Err(Error::Conflict("last_key"));
        }
        key.revoked_at.get_or_insert_with(Utc::now);
        Ok(key.clone())
    }

    async fn usage(&self, _customer_id: Uuid, _period: Period) -> Result<Vec<UsageRow>, Error> {
        self.check()?;
        Ok(Vec::new())
    }

    async fn create_email_verification(
        &self,
        customer_id: Uuid,
        email: &str,
        token_hash: &[u8; 32],
        _expires_at: DateTime<Utc>,
    ) -> Result<(), Error> {
        self.check()?;
        locked(&self.verifications).push(Verification {
            customer_id,
            email: email.to_owned(),
            token_hash: *token_hash,
            used: false,
        });
        Ok(())
    }

    async fn email_verifications_since(
        &self,
        customer_id: Uuid,
        _since: DateTime<Utc>,
    ) -> Result<u64, Error> {
        self.check()?;
        Ok(locked(&self.verifications)
            .iter()
            .filter(|verification| verification.customer_id == customer_id)
            .count() as u64)
    }

    async fn verify_email(&self, token_hash: &[u8; 32]) -> Result<Option<Uuid>, Error> {
        self.check()?;
        let mut verifications = locked(&self.verifications);
        let Some(verification) = verifications
            .iter_mut()
            .find(|verification| &verification.token_hash == token_hash && !verification.used)
        else {
            return Ok(None);
        };
        verification.used = true;
        let customer_id = verification.customer_id;
        let mut customers = locked(&self.customers);
        let customer = customers
            .iter_mut()
            .find(|customer| customer.id == customer_id)
            .ok_or(Error::NotFound)?;
        customer.email_verified_at = Some(Utc::now());
        Ok(Some(customer_id))
    }
}

/// Records each link it mails, or fails every delivery with an error text
/// that quotes the address and the link, as a provider's might.
#[derive(Default)]
pub(crate) struct FakeMailer {
    pub(crate) sent: Mutex<Vec<(String, String)>>,
    pub(crate) fail: bool,
}

impl FakeMailer {
    pub(crate) fn failing() -> Arc<Self> {
        Arc::new(Self {
            fail: true,
            ..Self::default()
        })
    }

    pub(crate) fn links(&self) -> Vec<(String, String)> {
        locked(&self.sent).clone()
    }
}

#[async_trait::async_trait]
impl Mailer for FakeMailer {
    async fn deliver_verification(&self, to: &str, link: &str) -> Result<(), MailError> {
        if self.fail {
            return Err(MailError(format!("refused {to}: {link}")));
        }
        locked(&self.sent).push((to.to_owned(), link.to_owned()));
        Ok(())
    }
}

/// The service over these fakes.
pub(crate) fn service(
    accounts: &Arc<FakeAccounts>,
    mailer: Option<&Arc<FakeMailer>>,
) -> AccountsService {
    AccountsService::new(
        accounts.clone(),
        mailer.map(|mailer| mailer.clone() as Arc<dyn Mailer>),
        BASE.to_owned(),
    )
}
