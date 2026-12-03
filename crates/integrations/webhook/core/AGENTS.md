# webhook_core

## What it is

Part of `webhook` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p webhook_core --all-features --tests`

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
