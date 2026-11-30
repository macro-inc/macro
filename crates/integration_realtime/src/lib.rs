#![deny(missing_docs)]
//! Delivers `macro.integrations` connect results to the user's open apps:
//! an ungrouped Kafka consumer fanned out per user, for the
//! `integrationConnectResults` GraphQL subscription.
