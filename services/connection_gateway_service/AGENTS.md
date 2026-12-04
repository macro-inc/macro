# connection_gateway

## What it is

Shared infrastructure: manages per-entity WebSocket connections so other
services can push messages to a connected entity without holding the socket.

## Start here

- `src/api/connection.rs`: the WebSocket upgrade and connection lifecycle.
- `src/api/message.rs`: HTTP endpoints services call to send to a connected
  entity, or to every open connection (`/message/broadcast`).
- `src/service/connection.rs` + `src/service/dynamodb.rs`: the connection
  registry in DynamoDB (which entity is on which instance).
- `src/service/sender.rs` + `src/service/redis.rs`: the cross-instance relay.
- `src/service/entity_grants.rs`: which entities a connection may subscribe to.
- `src/service/seen.rs`: seen times for the activity check.

## Scope

- Owns: connection tracking, delivery to a connected entity across instances,
  and authorizing subscriptions.
- Not here: payloads and who may send to whom; callers decide that first.

## Boundaries

- Depends on: `connection_gateway_models`, `macro_authorization`,
  `entity_access`, `activity`.
- Used by: nearly every service and many domain crates, through
  `connection_gateway_client`.

## Recipes

- Add a sendable message type: `src/model/message.rs` → `src/api/message.rs` →
  `connection_gateway_client`.
- Find stale connections: the `stale_connections` bin
  (`scripts/stale_connections.rs`); `README.md` has usage.

## Checks

- `cargo test -p connection_gateway` (`SQLX_OFFLINE` unset).
- `cargo run -p connection_gateway --features local_auth`, then connect on port
  8085 (`README.md`).

## Gotchas

- Every send goes through the Redis relay, never an in-process lookup, since the
  connection may be on another instance.
- Every subscription frame is authorized: a `user` entity only for that user,
  other types by `EntityAccessService`. Types with no check are refused, so a
  new tracked entity type needs an access check first. Grants are cached per
  connection and rechecked every 5 minutes.
- Presence counts a row active for 60 s after its last `open` or `ping`; a
  `ping` for a missing row re-creates it.
- Reads skip rows that don't parse, so one bad row never fails a delivery. Keep
  every write of a new attribute conditional on the row existing.
- Seen times are not presence: Redis `last_online` expires and shows who is
  online; `user_last_seen` lasts and answers the activity check. API tokens,
  agents and internal callers never mark a person seen.
- Broadcasts skip DynamoDB and receipts and cost one message per open tab; keep
  them rare (such as the platform status banner).

## Related

- Rules: `.agents/rules/config-and-service-urls.md`
- Docs: [README](README.md)
