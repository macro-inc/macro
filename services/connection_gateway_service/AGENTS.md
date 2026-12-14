# connection_gateway

Per-entity WebSocket connections, so other services can push to a connected
entity without holding the socket: a DynamoDB registry of which entity is on
which instance, a Redis cross-instance relay, and subscription authorization.
Payloads and who may send to whom are the callers' decision. A sendable message
type goes through `src/model/message.rs`, `src/api/message.rs` and
`connection_gateway_client`. `README.md` covers the `stale_connections` bin.

## Checks

- `just rust-test -p connection_gateway`.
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
- Reads skip rows that don't parse, so one bad row never fails a delivery. Keep
  every write of a new attribute conditional on the row existing.
- Rows expire by DynamoDB TTL on `expires_at` (`CONNECTION_ROW_TTL`); reads
  skip expired rows, and legacy rows missing `expires_at` expire by
  `last_ping`/`created_at` and are conditionally retired in the background. A
  socket's first frame each `EXPIRY_REFRESH_INTERVAL` refreshes its rows, and
  on SIGTERM the instance closes its sockets so each deletes its rows. A new
  row write stamps `expires_at`.
- Remote sends pipeline `PUBLISH` commands onto `REDIS_CHANNEL` in chunks
  (`post_messages`), preserving the `MessageWithConnection` wire format.
- Seen times are not presence: Redis `last_online` expires and shows who is
  online; `user_last_seen` lasts and answers the activity check. API tokens,
  agents and internal callers never mark a person seen.
- Broadcasts skip DynamoDB and receipts and cost one message per open tab; keep
  them rare (such as the platform status banner).
