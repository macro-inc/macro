# notification_core

Notification models, ports and use-case policy: preferences, mute/snooze, fan-out decisions, devices, retention, active ids and bulk-action ledgers. Family guide: [`notification`](../AGENTS.md).

## Map

- `active_notification_ids`: The ids of a user's active notifications of chosen event types, for clients that act on them in bulk without r…
- `agent_session_settings`: A user's per-session choice of which agent session notifications they receive.
- `bulk_action`: Bulk actions on one user's notifications: marking many done as one durable, resumable, undoable unit.
- `channel_settings`: A user's per-channel choice of which channel notifications they receive.
- `item_preferences`: User-owned notification mute and snooze preferences.
- `models`: Domain models for the notification service.
- `opt_out`: A user's account-wide opt-outs: muting every notification, and unsubscribing their own email address from notification email.
- `ports`: Port definitions (interfaces) for the notification service.
- `retention`: Bounded, internal maintenance of notification history.
- `section_settings`: A user's own notification settings for Chat sidebar sections, and how they combine with a channel's own settin…
- `service`: Core notification service implementation.
- `trace_context`: W3C trace context carried across the ingress queue.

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
- Keep trace capture beside queue-message construction. Workers use
  `notification_core::trace_context::link`.

## Checks

- `cargo test -p notification_core --all-features --lib` (`SQLX_OFFLINE` unset).
