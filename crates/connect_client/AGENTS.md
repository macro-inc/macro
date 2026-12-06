# Connect client

## What it is

The public Rust surface for Macro Connect customers. API changes here are breaking for customers.

## Start here

- `src/lib.rs`: authenticated async client, error mapping, and MCP gateway address.
- `catalog_icon` fetches public SVG icons so customer apps do not call the Connect API directly from the browser.
- `src/wire.rs`: shared request and response types used by the client and
  Connect's crates.
- Catalog entries expose an optional typed `oauth_client` label; API-key entries
  omit it.
- Catalog entries list `pipedream_app_slugs`, the Pipedream apps each one
  replaces, so customers can map migrated connections.
- `list_connections(ConnectionsQuery)` returns a customer-scoped page;
  `all_connections` follows every cursor; `connections_summary` returns counts.
- `list_users(UsersQuery)` returns complete connected users in a customer-scoped
  page; `all_users` follows every cursor.
- `account`, `update_account`, `list_keys`, `create_key`, `revoke_key`, and
  `usage` are the customer's own `/v1/account*` calls. The operator API
  (`/v1/operator/*`) has wire types here and no client methods: it isn't a
  customer's to call.

## Scope

- Owns: customer-facing Rust API and HTTP wire contract.
- Not here: Connect server policy or storage → the Connect crates
  (`connect_server` composes them).

## Boundaries

- Depends on: `macro_tower_layers` for trace injection and third-party crates;
  never on another Connect crate, so Macro crates can depend on it alone.
- Used by: Macro (`crates/connectors`) and other Connect customers;
  Connect's crates import only `wire`. A breaking change here breaks Macro's
  build in the same PR: fix `crates/connectors` with it.

## Gotchas

- `mcp_upstream`'s `.expect` holds because `ConnectClient::new` accepts only
  hierarchical http(s) base URLs; removing it would change a public signature.

## Checks

- `cargo nextest run --all-features -p connect_client`
- `cargo clippy -p connect_client --all-features --all-targets -- -D warnings`
