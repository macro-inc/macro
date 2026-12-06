#![deny(missing_docs)]
//! Part of `calendar_events`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound calendar adapters.

/// Calendar-service HTTP adapter for the mutation port.
#[cfg(feature = "mutation-client")]
pub mod calendar_service_mutations;
/// Connection-gateway adapter for the calendar refresh ports.
#[cfg(feature = "gateway-refresh")]
pub mod gateway_refresh;
/// Google Calendar API adapter.
#[cfg(feature = "google")]
pub mod google;
/// Notification-service calendar reminder notifier.
#[cfg(feature = "notify")]
pub mod notification_notifier;
/// PostgreSQL calendar repository.
#[cfg(feature = "postgres")]
pub mod pg;
/// PostgreSQL facts for team-calendar sharing.
#[cfg(feature = "postgres")]
pub mod pg_team;
/// SQS calendar reminder dispatch queue.
#[cfg(feature = "dispatch-sqs")]
pub mod sqs_dispatch_queue;

#[cfg(test)]
mod test_spans;
