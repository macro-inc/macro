# Connection Gateway

A service responsible for managing connections, and allowing services to send messages to a specific entity over a websocket connection.

## Local Development
*runs on port 8085*

```bash
cp .env.sample .env
cargo run --features local_auth
```

## Operator CLIs

### Stale Connections (`stale_connections`)

Scans the connection gateway DynamoDB table for stale WebSocket connections using the same 60-second inactivity threshold as the service (`--timeout-ms` overrides it). Defaults to a read-only dry run.

`--env <local|dev|prod>` is required:

- `--env local` requires `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL`, or `AWS_ENDPOINT_URL_DYNAMODB` pointing to a local DynamoDB endpoint, defaults to `connection-gateway-table`, and accepts only `connection-gateway-table` or `connection-gateway-table-local`.
- `--env dev` and `--env prod` forbid `LOCAL_AWS_URL` and `AWS_ENDPOINT_URL*`, and require `--table` (or `CONNECTION_GATEWAY_TABLE`) matching the Pulumi table name (`connection-gateway-table-dev-<7-hex>` or `connection-gateway-table-prod-<7-hex>`).

Results go to stdout (`--json` prints one JSON document followed by a newline). Prompts, progress, and tracing go to stderr.

Exit codes: `0` success, `1` operational or partial deletion failure, `2` CLI argument error, `3` refused (non-TTY without `--yes`, cancelled confirmation, or blocked environment override).

```bash
# Local dry run (uses CONNECTION_GATEWAY_TABLE or connection-gateway-table)
LOCAL_AWS_URL=http://localhost:4566 cargo run -p connection_gateway --bin stale_connections -- --env local

# Dev dry run as JSON
cargo run -p connection_gateway --bin stale_connections -- \
  --env dev \
  --table connection-gateway-table-dev-f2b369a \
  --json

# Delete stale connections (prompts on stderr for 'yes')
cargo run -p connection_gateway --bin stale_connections -- \
  --env dev \
  --table connection-gateway-table-dev-f2b369a \
  --execute

# Unattended deletion
cargo run -p connection_gateway --bin stale_connections -- \
  --env dev \
  --table connection-gateway-table-dev-f2b369a \
  --execute --yes
```
