#![deny(missing_docs)]
//! Facade over the split `stripe_inbox` crates, kept so imports such as
//! `stripe_inbox::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `stripe_inbox_core`: the domain: models, ports and services. No I/O.
//! - `stripe_inbox_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `stripe_inbox_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// The domain: models, ports and services. No I/O (`stripe_inbox_core`).
///
/// The core is generic over the Stripe types it names; here every generic
/// type is pinned to the SDK's (`StripeSdk`), so callers keep `stripe::`
/// ids and status. Port traits take the parameter: implement
/// `InboxRepo<StripeSdk>` and so on.
pub mod domain {
    pub use stripe_inbox_core::*;

    /// The daily audit.
    pub mod audit {
        pub use stripe_inbox_core::audit::*;

        use stripe_sdk_types::StripeSdk;

        /// [`stripe_inbox_core::audit::AuditService`] over the SDK's types.
        pub type AuditService<Repo, Reader, Domains> =
            stripe_inbox_core::audit::AuditService<StripeSdk, Repo, Reader, Domains>;

        /// [`stripe_inbox_core::audit::snapshot_drifted`] over the SDK's types.
        pub fn snapshot_drifted(
            stripe: &super::model::SubscriptionFacts,
            held: &super::model::SubscriptionFacts,
        ) -> bool {
            stripe_inbox_core::audit::snapshot_drifted(stripe, held)
        }
    }

    /// Customer lookups.
    pub mod customers {
        use stripe_sdk_types::StripeSdk;

        /// [`stripe_inbox_core::customers::StripeCustomers`] over the SDK's types.
        pub type StripeCustomers<Repo, Reader> =
            stripe_inbox_core::customers::StripeCustomers<StripeSdk, Repo, Reader>;
    }

    /// What the inbox stores, orders by, and hands to consumers.
    pub mod model {
        pub use stripe_inbox_core::model::*;

        use stripe_sdk_types::StripeSdk;

        /// [`stripe_inbox_core::model::BillingInboxEvent`] over the SDK's types.
        pub type BillingInboxEvent = stripe_inbox_core::model::BillingInboxEvent<StripeSdk>;
        /// [`stripe_inbox_core::model::CheckoutFacts`] over the SDK's types.
        pub type CheckoutFacts = stripe_inbox_core::model::CheckoutFacts<StripeSdk>;
        /// [`stripe_inbox_core::model::ClaimedCursor`] over the SDK's types.
        pub type ClaimedCursor = stripe_inbox_core::model::ClaimedCursor<StripeSdk>;
        /// [`stripe_inbox_core::model::CustomerFacts`] over the SDK's types.
        pub type CustomerFacts = stripe_inbox_core::model::CustomerFacts<StripeSdk>;
        /// [`stripe_inbox_core::model::Delivery`] over the SDK's types.
        pub type Delivery = stripe_inbox_core::model::Delivery<StripeSdk>;
        /// [`stripe_inbox_core::model::InvoiceFacts`] over the SDK's types.
        pub type InvoiceFacts = stripe_inbox_core::model::InvoiceFacts<StripeSdk>;
        /// [`stripe_inbox_core::model::InvoiceLine`] over the SDK's types.
        pub type InvoiceLine = stripe_inbox_core::model::InvoiceLine<StripeSdk>;
        /// [`stripe_inbox_core::model::ItemFacts`] over the SDK's types.
        pub type ItemFacts = stripe_inbox_core::model::ItemFacts<StripeSdk>;
        /// [`stripe_inbox_core::model::Position`] over the SDK's types.
        pub type Position = stripe_inbox_core::model::Position<StripeSdk>;
        /// [`stripe_inbox_core::model::PreviousAttributes`] over the SDK's types.
        pub type PreviousAttributes = stripe_inbox_core::model::PreviousAttributes<StripeSdk>;
        /// [`stripe_inbox_core::model::PreviousItem`] over the SDK's types.
        pub type PreviousItem = stripe_inbox_core::model::PreviousItem<StripeSdk>;
        /// [`stripe_inbox_core::model::ReceivedEvent`] over the SDK's types.
        pub type ReceivedEvent = stripe_inbox_core::model::ReceivedEvent<StripeSdk>;
        /// [`stripe_inbox_core::model::StoredEvent`] over the SDK's types.
        pub type StoredEvent = stripe_inbox_core::model::StoredEvent<StripeSdk>;
        /// [`stripe_inbox_core::model::SubscriptionChange`] over the SDK's types.
        pub type SubscriptionChange = stripe_inbox_core::model::SubscriptionChange<StripeSdk>;
        /// [`stripe_inbox_core::model::SubscriptionFacts`] over the SDK's types.
        pub type SubscriptionFacts = stripe_inbox_core::model::SubscriptionFacts<StripeSdk>;
    }

    /// What the inbox needs from storage, from Stripe, and from its consumers.
    pub mod ports {
        pub use stripe_inbox_core::ports::*;

        use stripe_sdk_types::StripeSdk;

        /// [`stripe_inbox_core::ports::CursorFailure`] over the SDK's types.
        pub type CursorFailure = stripe_inbox_core::ports::CursorFailure<StripeSdk>;
        /// [`stripe_inbox_core::ports::DeadLetter`] over the SDK's types.
        pub type DeadLetter = stripe_inbox_core::ports::DeadLetter<StripeSdk>;
    }

    /// Receiving and applying events.
    pub mod service {
        pub use stripe_inbox_core::service::*;

        use stripe_sdk_types::StripeSdk;

        /// [`stripe_inbox_core::service::InboxService`] over the SDK's types.
        pub type InboxService<Repo, Reader, Consumers> =
            stripe_inbox_core::service::InboxService<StripeSdk, Repo, Reader, Consumers>;
    }

    /// Reading Stripe JSON.
    pub mod translate {
        pub use stripe_inbox_core::translate::*;

        use stripe_sdk_types::StripeSdk;

        /// [`stripe_inbox_core::translate::ListedEvent`] over the SDK's types.
        pub type ListedEvent = stripe_inbox_core::translate::ListedEvent<StripeSdk>;
        /// [`stripe_inbox_core::translate::Translated`] over the SDK's types.
        pub type Translated = stripe_inbox_core::translate::Translated<StripeSdk>;

        use super::model::{
            CustomerFacts, EventType, ItemFacts, Period, ReceivedEvent, SubscriptionFacts,
        };
        use serde_json::Value;

        /// [`stripe_inbox_core::translate::received_event`] over the SDK's types.
        pub fn received_event(payload: &str) -> Result<ReceivedEvent, TranslateError> {
            stripe_inbox_core::translate::received_event(payload)
        }

        /// [`stripe_inbox_core::translate::translate`] over the SDK's types.
        pub fn translate(
            event_type: EventType,
            payload: &Value,
        ) -> Result<Translated, TranslateError> {
            stripe_inbox_core::translate::translate(event_type, payload)
        }

        /// [`stripe_inbox_core::translate::subscription_facts`] over the SDK's types.
        pub fn subscription_facts(object: &Value) -> Result<SubscriptionFacts, TranslateError> {
            stripe_inbox_core::translate::subscription_facts(object)
        }

        /// [`stripe_inbox_core::translate::subscription_items`] over the SDK's types.
        pub fn subscription_items(
            items: &[Value],
            subscription_period: Option<Period>,
        ) -> Result<Vec<ItemFacts>, TranslateError> {
            stripe_inbox_core::translate::subscription_items(items, subscription_period)
        }

        /// [`stripe_inbox_core::translate::listed_event`] over the SDK's types.
        pub fn listed_event(event: &Value) -> Result<ListedEvent, TranslateError> {
            stripe_inbox_core::translate::listed_event(event)
        }

        /// [`stripe_inbox_core::translate::customer_facts`] over the SDK's types.
        pub fn customer_facts(
            object: &Value,
            deleted: bool,
        ) -> Result<CustomerFacts, TranslateError> {
            stripe_inbox_core::translate::customer_facts(object, deleted)
        }
    }
}

/// The SDK binding the facade pins the core to.
pub use stripe_sdk_types::StripeSdk;

/// The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core (`stripe_inbox_inbound`).
pub use stripe_inbox_inbound as inbound;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`stripe_inbox_outbound`).
pub use stripe_inbox_outbound as outbound;

pub use stripe_inbox_core::telemetry;
