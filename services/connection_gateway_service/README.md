# Connection Gateway

A service responsible for managing connections, and allowing services to send messages to a specific entity over a websocket connection.

## Local Development
*runs on port 8085*

```bash
cp .env.sample .env
cargo run --features local_auth
```

## Utility Scripts

### Stale Connections

This utility scans the DynamoDB table for stale WebSocket connections using the same timeout logic as the service (60 seconds). It skips the gateway registry's items (PK `gateway_registry`), which are not connections. A build from before the registry does not, so don't run one with `DELETE_STALE=1`: it would delete every instance's registry item. Each live instance writes its item back with its next heartbeat (every 30 seconds), and peers judge an instance by the heartbeats they see, not its item: one whose item goes missing is dead only once a peer has found it missing in every read for five minutes, with reads at most 50 seconds apart and none failing in between. A live instance writes its item back within 30 seconds, so a one-off deletion costs it no rows; only a deleter that removed the item again before each of a peer's reads, for five minutes, would.

`DELETE_STALE=1` is not the way to clear rows from before the registry (rows with no `gateway_id`), which this service never deletes. It selects rows by age and deletes them by key alone, so it also deletes the row of a socket still open on a current instance once that row is 60 seconds old without a stored ping. That cleanup must select only rows with no `gateway_id`, once no instance of the old version runs, and delete each on the condition that it still has none.

#### Running the script:

```bash
# Basic usage - shows statistics only
cargo run --bin stale_connections -- your-table-name

# Using environment variable
export CONNECTION_GATEWAY_TABLE=your-table-name
cargo run --bin stale_connections

# Delete stale connections (with confirmation prompt)
DELETE_STALE=1 cargo run --bin stale_connections -- your-table-name
```
