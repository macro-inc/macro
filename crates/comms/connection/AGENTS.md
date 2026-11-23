# connection

## What it is

Part of shared infrastructure: a domain port over the connection gateway,
sending realtime invalidation events and arbitrary channel messages to
users, independent of the HTTP client.

## Start here

- `src/lib.rs`: thin compatibility facade over core and outbound, no inbound.
- `core/src/ports.rs`: `ConnectionGateway` (outbound trait) and
  `ConnectionService` (the port callers depend on).
- `core/src/service.rs`: the service implementation adapting a
  `ConnectionGateway` to `ConnectionService`.
- `outbound/src/connection_gateway_client.rs`: the `ConnectionGateway` adapter
  over `connection_gateway_client`.

## Scope

- Owns: the `ConnectionService` port (invalidation events, channel messages)
  and its adapter onto `connection_gateway_client`.
- Not here: the HTTP transport and request shapes to the gateway →
  `crates/clients/connection_gateway_client`.

## Boundaries

- Core depends on `entity_access_core`; the facade retains the original
  `entity_access` activation and forwards `ports` without enabling defaults.
  The outbound adapter owns `connection_gateway_client` and `entity_kind`.
- Used by: `call`, `documents`, `agent_tools`, `document_storage_service` — a
  composition root constructs the outbound adapter; domain crates depend on
  `ConnectionService`/`ConnectionGateway`, never the client directly.

## Recipes

- Add a new message kind: `core/src/models.rs` (event/message type) →
  `core/src/ports.rs` → `core/src/service.rs` →
  `outbound/src/connection_gateway_client.rs`.

## Checks

- `cargo test -p connection_core` and `cargo test -p connection_outbound`.
- `cargo test -p connection` checks the compatibility facade.

## Related

- Rules: `.agents/rules/rust/architecture.md`
