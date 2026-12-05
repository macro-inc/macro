# connection_gateway

Per-entity WebSocket connections, so other services can push to a connected
entity without holding the socket: a DynamoDB registry of which entity is on
which instance, a Redis cross-instance relay, and subscription authorization.
Payloads and who may send to whom are the callers' decision. A sendable message
type goes through `src/model/message.rs`, `src/api/message.rs` and
`connection_gateway_client`. `README.md` covers the `stale_connections` bin.

## Checks

- `cargo test -p connection_gateway`.
- `cargo run -p connection_gateway --features local_auth`, then connect on port
  8085 ([README](README.md)).

## Gotchas

- Every send goes through the Redis relay, never an in-process lookup, since
  the connection may be on another instance.
- Every subscription frame is authorized: a `user` entity only for that user,
  other types by `EntityAccessService`. Types with no check are refused, so a
  new tracked entity type needs an access check first. Grants are cached per
  connection and rechecked every 5 minutes.
- Presence counts a row active for 60 s after its last `open` or `ping`; a
  `ping` for a missing row re-creates it.
- Only the instance holding a socket deletes its rows, so a stopped or crashed
  instance leaves its rows behind. Each row names its instance (`gateway_id`),
  and instances heartbeat into the same table (PK `gateway_registry`). Sends
  skip and delete rows of an instance the registry shows dead
  (`src/service/gateway_registry.rs`), and judge nothing when their registry
  read is stale. An instance registers before it serves, never writes a row
  naming another, and never deletes registry items by hand: a live instance
  missing from the registry reads as dead.
- Reads skip rows that don't parse, so one bad row never fails a delivery. Keep
  every write of a new attribute conditional on the row existing.
- Seen times are not presence: Redis `last_online` expires and shows who is
  online; `user_last_seen` lasts and answers the activity check. API tokens,
  agents and internal callers never mark a person seen.
- Broadcasts skip DynamoDB and receipts and cost one message per open tab; keep
  them rare (such as the platform status banner).
