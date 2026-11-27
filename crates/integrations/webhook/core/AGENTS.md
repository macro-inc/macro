# webhook_core

## What it is

Part of `webhook` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p webhook_core --all-features --tests`

## Current source boundary

- Uses actual `agent_session_core`, `messages_core`, `channels_core`,
  `entity_access_core`, and `macro_event_broker_core` contracts with defaults disabled.
- Document events use the physically present `documents_core` declarations
  with defaults disabled; only the schema feature forwards `documents_core/schema`.
  Inbound keeps its original Documents facade requests and activation;
  the composition facade also retains the original ingestion-only request
  when inbound is disabled.
- Call notifications use `call_core` with defaults disabled. The schema
  feature forwards the producer’s `inbound` derive gate. The facade retains
  the original Call activation for ingestion without inbound.
- `agent_trigger` remains a facade dependency until its split arrives.
- Keep the blocked-address classifier single-source: outbound validation and
  connect-time resolution use the same core policy.
- Raw feed broadcasts stay private; inbound heartbeat tests observe the private
  callback rather than exposing subscriber internals.
- The flat `password_events` and `user_events` contracts use the broker core;
  retain their existing event identities. This does not establish a pure
  resolved transitive dependency graph for the webhook core.
