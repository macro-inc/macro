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

- A send writes to sockets this instance holds directly and relays to every
  other live row through Redis, one publish per row, since its socket may be
  on any instance.
- Every subscription frame is authorized: a `user` entity only for that user,
  other types by `EntityAccessService`. Types with no check are refused, so a
  new tracked entity type needs an access check first. Grants are cached per
  connection and rechecked every 5 minutes.
- Presence counts a row active for 60 s after its last `open` or `ping`; a
  `ping` for a missing row re-creates it.
- An instance deletes the rows of the sockets it holds; a stopped or crashed
  instance deletes nothing. Each row names its instance (`gateway_id`), and
  instances heartbeat into the same table (PK `gateway_registry`). A peer is
  dead after 5 minutes of the observer's own monotonic time without a new
  heartbeat from it, never by a wall clock; missing entries, failed reads and
  the bound on watched peers follow `RegistryObserver`
  (`src/service/gateway_registry.rs`). Sends skip rows of dead peers and may
  queue some of them, within per-send and queue bounds, for one pruner
  (`src/service/orphan_pruner.rs`) that re-judges each and deletes it only if
  unchanged since the read. A row naming no instance
  predates registration and is never judged.
- An instance registers before it serves and never writes a row naming
  another. Its lease expires for good at the first check to find its heartbeat
  unrecorded for half the dead threshold, or when a heartbeat finds its entry
  deleted (a renewal never re-creates it). It then refuses upgrades (503), and
  its heartbeat drops its sockets, deletes their rows as one timeout allows and
  exits. Its replacement boots under a new id.
- Reads skip rows that don't parse, so one bad row never fails a delivery. Keep
  every write of a new attribute conditional on the row existing.
- Seen times are not presence: Redis `last_online` expires and shows who is
  online; `user_last_seen` lasts and answers the activity check. API tokens,
  agents and internal callers never mark a person seen.
- Broadcasts skip DynamoDB and receipts and cost one message per open tab; keep
  them rare (such as the platform status banner).
