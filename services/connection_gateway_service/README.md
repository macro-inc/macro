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

This utility scans the DynamoDB table for stale WebSocket connections: rows more than 60 seconds past their last ping, or past their creation if they have no ping (presence takes a row as inactive from 60 seconds). It skips the gateway registry's items (PK `gateway_registry`), which are not connections. A build from before the registry does not, so don't run one with `DELETE_STALE=1`: it would delete every instance's registry item. Peers may take an instance missing from the registry for dead, so an instance whose heartbeat finds its item deleted never writes it back: it drops its sockets and exits at that heartbeat (every 30 seconds), and its replacement registers afresh. Deleting the registry's items restarts every running instance, and their sockets reconnect.

`DELETE_STALE=1` is not the way to clear rows from before the registry (rows with no `gateway_id`), which the service's orphan pruning never judges or deletes. This utility selects rows by age and deletes them by key alone, so it also deletes the row of a socket still open on a current instance once that row is more than 60 seconds past its last stored ping, or past its creation if it has none. Clearing those rows needs a separate cleanup that selects only rows with no `gateway_id`, once no instance of the old version runs, and deletes each on the condition that it still has none.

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
