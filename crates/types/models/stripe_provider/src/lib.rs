#![deny(missing_docs)]
//! The Stripe ids and subscription status a domain core carries, named
//! without depending on a Stripe SDK.
//!
//! A core is generic over `P: StripeTypes` and uses `P::CustomerId` and so
//! on. The SDK binding (`stripe_sdk_types::StripeSdk`) sets each associated
//! type to the SDK's own type, so parsing, serde and errors are the SDK's,
//! and a family's facade pins `P` to that binding so callers keep the SDK
//! types.

use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::str::FromStr;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// A Stripe object id: compared, hashed, ordered, printed, parsed and
/// (de)serialized exactly as its SDK type does.
pub trait StripeId:
    Clone
    + Debug
    + Display
    + Eq
    + Hash
    + Ord
    + AsRef<str>
    + FromStr
    + Serialize
    + DeserializeOwned
    + Send
    + Sync
    + 'static
{
}

impl<Id> StripeId for Id where
    Id: Clone
        + Debug
        + Display
        + Eq
        + Hash
        + Ord
        + AsRef<str>
        + FromStr
        + Serialize
        + DeserializeOwned
        + Send
        + Sync
        + 'static
{
}

/// The Stripe types a core names. Implemented once, by the SDK binding.
pub trait StripeTypes:
    Copy + Clone + Debug + Default + PartialEq + Eq + Hash + Send + Sync + 'static
{
    /// `cs_…`
    type CheckoutSessionId: StripeId;
    /// `cn_…`
    type CreditNoteId: StripeId;
    /// `cus_…`
    type CustomerId: StripeId;
    /// `evt_…`
    type EventId: StripeId;
    /// `in_…`, with the SDK's null/empty handling.
    type InvoiceId: StripeId;
    /// Any string: prices can carry custom ids.
    type PriceId: StripeId;
    /// Any string: products can carry custom ids.
    type ProductId: StripeId;
    /// `re_…` or `pyr_…`
    type RefundId: StripeId;
    /// `sub_…`
    type SubscriptionId: StripeId;
    /// `si_…`
    type SubscriptionItemId: StripeId;
    /// `sub_sched_…`
    type SubscriptionScheduleId: StripeId;
    /// A subscription's `status`.
    type SubscriptionStatus: Copy
        + Debug
        + Display
        + Eq
        + AsRef<str>
        + Serialize
        + DeserializeOwned
        + Send
        + Sync
        + 'static;

    /// `active`
    const ACTIVE: Self::SubscriptionStatus;
    /// `incomplete`
    const INCOMPLETE: Self::SubscriptionStatus;
    /// `trialing`
    const TRIALING: Self::SubscriptionStatus;
}
