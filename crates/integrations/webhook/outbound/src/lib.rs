#![deny(missing_docs)]
//! Part of `webhook`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters.

mod address_guard;
pub mod http_delivery;
mod http_mcp_endpoint;
pub mod http_validator;
pub mod pg_delivery_repository;
pub mod pg_mcp_subscription_repository;
pub mod pg_repository;
pub mod rate_limited_mcp_verifications;
pub mod sqs_queue;

pub use http_delivery::ReqwestWebhookDeliveryClient;
pub use http_validator::ReqwestWebhookValidationClient;
pub use pg_delivery_repository::PgWebhookDeliveryRepository;
pub use pg_mcp_subscription_repository::PgMcpSubscriptionRepository;
pub use pg_repository::PgRepository;
pub use rate_limited_mcp_verifications::RateLimitedMcpVerifications;
pub use sqs_queue::SqsWebhookQueue;
#[cfg(feature = "flags")]
pub mod flagged_mcp_events;
#[cfg(feature = "flags")]
pub use flagged_mcp_events::FlaggedMcpEvents;
#[cfg(feature = "kms")]
pub mod kms_mcp_secret_cipher;
#[cfg(feature = "kms")]
pub use kms_mcp_secret_cipher::KmsMcpSecretCipher;
