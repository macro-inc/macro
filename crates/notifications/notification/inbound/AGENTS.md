# notification_inbound

## What it is

Part of Notifications: the inbound adapters for `notification_core`. The HTTP
routes, the AI notification tool (`ai_tool`), queue workers, the Kafka listener
(`kafka`), and the PostgreSQL LISTEN adapter that forwards delete events.

## Start here

- `src/http.rs`: routes; `http/` holds devices and preferences.
- `src/worker.rs`, `src/ingress_worker.rs`, `src/push_notification_event_worker.rs`:
  the queue workers.
- `src/notification_consumer.rs`: independent Kafka listener for WebSocket delivery.
  Its `health.rs` logs backlog without committing offsets.
- `src/notification_events_listener.rs`: the LISTEN adapter.
- `src/ai_tool.rs`: the AI tool.

## Boundaries

- Depends on: `notification_core` (domain), `macro_authorization` (axum).
- Used by: `services/document_storage_service`, `services/notification_service`, `services/agent_harness_service`,
  `agent_tools`.

## Tool contracts

- AI notification filters expose agent sessions and omit legacy chat categories and entity targets.

## Checks

- `cargo test -p notification_inbound --all-features`

## Gotchas

- Handlers pin their OpenAPI `tag` to the path `notification_service` listed
  before the crate split (`notification_crate::inbound::http…`), so the
  generated notification client stays unchanged.
