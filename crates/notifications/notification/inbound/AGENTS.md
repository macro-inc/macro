# notification_inbound

Part of Notifications: the inbound adapters for `notification_core`. The HTTP routes, the AI notification tool (`ai_tool`), queue workers, the Kafka listener (`kafka`), and the PostgreSQL LISTEN adapter that forwards delete events. Family guide: [`notification`](../AGENTS.md).

## Map

- `ai_tool`: This module provides the inbound adapter for ai tools using the notifications service
- `http`: This module exposes the http adapter for inbound http requests via an axum router
- `ingress_worker`: Worker for processing notification requests from the ingress queue.
- `notification_consumer`: Independent Kafka consumer for WebSocket notification delivery requests.
- `notification_events_listener`: Listener for notification database events emitted via Postgres NOTIFY.
- `push_notification_event_worker`: Worker for processing push notification delivery events.
- `worker`: Worker for delivering notifications from the delivery queue.

## Start here

- `src/http.rs`: routes; `http/` holds devices and preferences.
- `src/worker.rs`, `src/ingress_worker.rs`, `src/push_notification_event_worker.rs`:
  the queue workers.
- `src/notification_consumer.rs`: independent Kafka listener for WebSocket delivery.
  Its `health.rs` logs backlog without committing offsets.
- `src/notification_events_listener.rs`: the LISTEN adapter.
- `src/ai_tool.rs`: the AI tool.

## Boundaries

  `agent_tools`.

## Tool contracts

- AI notification filters expose agent sessions and omit legacy chat categories and entity targets.

## Checks

- `just rust-test -p notification_inbound --all-features`

## Gotchas

- Handlers pin their OpenAPI `tag` to the path `notification_service` listed
  before the crate split (`notification_crate::inbound::http…`), so the
  generated notification client stays unchanged.
