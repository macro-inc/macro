//! Webhook lifecycle events (`macro.webhooks`) and the public event union.
//!
//! The lifecycle event types live in `event_stream_core` with every other
//! public topic; they are re-exported here for the webhook service that
//! publishes them.

pub use event_stream_core::webhook_lifecycle::{
    WebhookCreatedMetadata, WebhookDeletedMetadata, WebhookMacroEvent, WebhookTopicEvent,
    WebhookUpdatedMetadata, WebhookValidatedMetadata,
};

/// The public event union delivered by webhook and stream, generated from
/// the event registry in `event_stream_core::catalog`.
pub use event_stream_core::catalog::WebhookEvent;
