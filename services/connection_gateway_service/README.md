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

This utility scans the DynamoDB table for stale WebSocket connections using the same timeout logic as the service (60 seconds). It skips the gateway registry's items (PK `gateway_registry`), which are not connections. A build from before the registry does not, so don't run one with `DELETE_STALE=1`: it would delete every instance's registry item. Each live instance writes its item back with its next heartbeat (every 30 seconds), and peers judge an instance by the heartbeats they see, not its item: one whose item goes missing is dead only after five more minutes without a new heartbeat, so a deleted item costs a live instance no rows unless it also stops heartbeating.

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
