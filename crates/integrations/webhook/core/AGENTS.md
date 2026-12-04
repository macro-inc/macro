# webhook_core

The domain: models, ports and services. No I/O. Family guide: [`webhook`](../AGENTS.md).

## Map

- `blocked_address`: Addresses and hosts webhook endpoints must never reach.
- `delivery`: Webhook event delivery state machine and retry policy.
- `events`: Webhook lifecycle event contracts and deliverable event payloads.
- `ingestion`: Webhook event ingestion service.
- `models`: Webhook domain models.
- `ports`: Webhook ports.
- `service`: Webhook service implementation.
- `stream`: Live webhook event streaming service.

## Current source boundary

- Uses actual `agent_session_core`, `messages_core`, `channels_core`,
  `entity_access_core`, and `macro_event_broker_core` contracts with defaults disabled.
- Document events use `documents_core` declarations. Call notifications use
  `call_core`.
- Keep the blocked-address classifier single-source: outbound validation and
  connect-time resolution use the same core policy.
- Raw feed broadcasts stay private; inbound heartbeat tests observe the private
  callback rather than exposing subscriber internals.
- The flat `password_events` and `user_events` contracts use the broker core;
  retain their existing event identities. This does not establish a pure
  resolved transitive dependency graph for the webhook core.
