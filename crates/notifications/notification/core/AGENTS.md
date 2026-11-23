# notification_core

## What it is

Notification models, ports and use-case policy: preferences, mute/snooze,
fan-out decisions, devices, retention, active ids and bulk-action ledgers.
The facade re-exports the same types as `notification::domain`.

## Start here

- `src/service.rs` and sibling use-case modules: policy and port orchestration.
- `src/models.rs`: `UserNotificationRow` and the canonical shared
  `notification_state` types, re-exported without copies.
- `src/models/queue_message.rs`, `src/trace_context.rs`: ingress envelope and
  crate-private current-span capture; only traceparent/tracestate cross the queue.

## Boundaries

- Persistence, queues, HTTP and delivery implementations remain adapters.
- Broker and rate-limit ports/models come from `macro_event_broker_core` and
  `rate_limit_core`, preserving the same nominal types without their adapters.
- Producers use `models::SendNotificationRequestBuilder` and
  `service::NotificationIngress`; neither requires a named feature.
- Trace capture stays beside queue-message construction; the facade retains
  the public `trace_context::link` path for workers.
- Original ai_tool/schema/docs/clear_ios_push features remain independent of
  adapter activation; the facade has no default adapter.

## Checks

- `cargo test -p notification_core --all-features --lib` (`SQLX_OFFLINE` unset).
