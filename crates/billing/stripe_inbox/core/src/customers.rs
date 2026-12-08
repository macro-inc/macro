//! Stripe customers as the inbox holds them: from `customer.*` events, or
//! read from Stripe once when a consumer needs one the inbox never saw.

use std::marker::PhantomData;
use std::sync::Arc;

use chrono::Utc;
use stripe_provider::StripeTypes;

use super::model::{ApplyError, CustomerFacts, ObjectKind, ObjectSnapshot, SubscriptionFacts};
use super::ports::{InboxRepo, StripeReader};
use super::translate;

/// Customer lookups for consumers.
pub struct StripeCustomers<P, Repo, Reader> {
    stripe: PhantomData<fn() -> P>,
    repo: Repo,
    reader: Arc<Reader>,
}

impl<P, Repo, Reader> StripeCustomers<P, Repo, Reader>
where
    P: StripeTypes,
    Repo: InboxRepo<P>,
    Reader: StripeReader<P>,
{
    /// Lookups over the inbox's snapshots, reading through `reader`.
    pub fn new(repo: Repo, reader: Arc<Reader>) -> Self {
        Self {
            stripe: PhantomData,
            repo,
            reader,
        }
    }

    /// Every subscription of `customer` as Stripe lists it now, for a
    /// decision the held snapshots may be behind on (an irreversible
    /// cancel). Any failure, a list Macro cannot read included, retries:
    /// the caller must not act without it.
    pub async fn live_subscriptions(
        &self,
        customer: &P::CustomerId,
    ) -> Result<Vec<SubscriptionFacts<P>>, ApplyError> {
        self.reader
            .customer_subscriptions(customer)
            .await
            .map_err(|error| ApplyError::Retry(rootcause::Report::new(error).into_dynamic()))?
            .iter()
            .map(translate::subscription_facts::<P>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ApplyError::Retry(rootcause::Report::new(error).into_dynamic()))
    }

    /// The customer as held, without calling Stripe.
    pub async fn held(
        &self,
        customer: &P::CustomerId,
    ) -> Result<Option<CustomerFacts<P>>, ApplyError> {
        let held = self
            .repo
            .customer_snapshot(customer)
            .await
            .map_err(|error| ApplyError::Retry(rootcause::Report::new(error).into_dynamic()))?;
        held.map(|(snapshot, deleted)| translate::customer_facts::<P>(&snapshot, deleted))
            .transpose()
            .map_err(|error| ApplyError::Reject(rootcause::Report::new(error).into_dynamic()))
    }

    /// The customer as held, or read from Stripe once and then held.
    pub async fn fetch(&self, customer: &P::CustomerId) -> Result<CustomerFacts<P>, ApplyError> {
        if let Some(held) = self.held(customer).await? {
            return Ok(held);
        }
        let read_at = Utc::now();
        let snapshot = self
            .reader
            .retrieve_customer(customer)
            .await
            .map_err(|error| ApplyError::Retry(rootcause::Report::new(error).into_dynamic()))?;
        let facts = translate::customer_facts::<P>(&snapshot, false)
            .map_err(|error| ApplyError::Reject(rootcause::Report::new(error).into_dynamic()))?;
        self.repo
            .store_read(
                &[ObjectSnapshot {
                    id: facts.id.to_string(),
                    kind: ObjectKind::Customer,
                    customer: Some(facts.id.to_string()),
                    snapshot,
                    deleted: facts.deleted,
                }],
                read_at,
                None,
            )
            .await
            .map_err(|error| ApplyError::Retry(rootcause::Report::new(error).into_dynamic()))?;
        // A `customer.deleted` stored during the read is newer and wins.
        Ok(self.held(customer).await?.unwrap_or(facts))
    }
}
