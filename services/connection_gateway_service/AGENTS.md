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
- An instance deletes the rows of the sockets it holds; a stopped or crashed
  instance deletes nothing. Each row names its instance (`gateway_id`), and
  instances heartbeat into the same table (PK `gateway_registry`). A peer is
  dead once an instance has gone 5 minutes of its own monotonic time without
  seeing a new heartbeat from it; wall clocks never decide it. A missing entry
  counts only across reads at most 50 s apart with none failing: the count
  restarts at the read that finds it missing and at the first read after a gap
  or a failed read. Dead holds until a new heartbeat, an unreadable entry, or a
  day missing (a row naming it is then heard of afresh). An instance watches at
  most 8,192 peers; at the bound, registry entries take the places of dead peers
  gone from it, and rows of unwatched peers are relayed to. Sends skip rows of
  dead instances and queue them for one background pruner
  (`src/service/orphan_pruner.rs`) that re-judges each at its turn and deletes
  it only if unchanged since the read (owner, `created_at`, `last_ping`).
  Nothing is judged from a stale read or for a row written or pinged around the
  read (`src/service/gateway_registry.rs`). A row naming no instance predates
  registration and is never judged: nothing says its writer stopped.
- An instance registers before it serves and never writes a row naming
  another. The first check (heartbeat round or socket handler) to find its
  heartbeat unrecorded for half the dead threshold expires its lease for good:
  it refuses upgrades (503) and a closing socket leaves its row. The next
  round drops its sockets, deletes their rows as one timeout allows (peers
  delete the rest) and exits, waiting a bounded time for background tasks;
  `/health` passes meanwhile. Its replacement boots under a new id.
- Reads skip rows that don't parse, so one bad row never fails a delivery. Keep
  every write of a new attribute conditional on the row existing.
- Seen times are not presence: Redis `last_online` expires and shows who is
  online; `user_last_seen` lasts and answers the activity check. API tokens,
  agents and internal callers never mark a person seen.
- Broadcasts skip DynamoDB and receipts and cost one message per open tab; keep
  them rare (such as the platform status banner).
