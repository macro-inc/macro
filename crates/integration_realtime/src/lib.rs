#![deny(missing_docs)]
//! Delivers `macro.integrations` connect results to the user's open apps:
//! an ungrouped Kafka consumer fanned out per user, for the
//! `integrationConnectResults` GraphQL subscription.

pub mod domain;
#[cfg(feature = "consumer")]
pub mod outbound;

pub use domain::ports::{
    ConnectResultSource, ConnectResultStream, ConnectResultSubscriptions, ConnectResultsMissed,
};
pub use domain::service::ConnectResultFanOut;
pub use integration_events::{ConnectFinishedMetadata, ConnectOutcome};
#[cfg(feature = "consumer")]
pub use outbound::kafka_consumer::IntegrationTopicConsumer;
