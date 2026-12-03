#![deny(missing_docs)]

//! The GraphQL inbound adapter for live AI usage: the `aiUsageUpdates`
//! subscription, which pushes the authenticated user their own AI usage
//! position (the `GET /ai-billing/summary` body) whenever it changes.
//! Routing and recomputation live in `ai_billing::domain::realtime`.

pub mod subscriptions;

pub use subscriptions::{
    AiUsageSubscriptionRoot, AiUsageSubscriptions, GraphqlAiUsageUpdate, ai_usage_subscriptions,
};
