#![deny(missing_docs)]
//! Binds [`stripe_provider::StripeTypes`] to the `async-stripe` SDK's own
//! types. Facades pin their cores to [`StripeSdk`], so callers see exactly
//! the SDK types and every parse, serde and error path is the SDK's.

use stripe_provider::StripeTypes;

#[cfg(test)]
mod test;

/// The `async-stripe` SDK's ids and subscription status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StripeSdk;

impl StripeTypes for StripeSdk {
    type CheckoutSessionId = stripe::CheckoutSessionId;
    type CreditNoteId = stripe::CreditNoteId;
    type CustomerId = stripe::CustomerId;
    type EventId = stripe::EventId;
    type InvoiceId = stripe::InvoiceId;
    type PriceId = stripe::PriceId;
    type ProductId = stripe::ProductId;
    type RefundId = stripe::RefundId;
    type SubscriptionId = stripe::SubscriptionId;
    type SubscriptionItemId = stripe::SubscriptionItemId;
    type SubscriptionScheduleId = stripe::SubscriptionScheduleId;
    type SubscriptionStatus = stripe::SubscriptionStatus;

    const ACTIVE: stripe::SubscriptionStatus = stripe::SubscriptionStatus::Active;
    const INCOMPLETE: stripe::SubscriptionStatus = stripe::SubscriptionStatus::Incomplete;
    const TRIALING: stripe::SubscriptionStatus = stripe::SubscriptionStatus::Trialing;
}
