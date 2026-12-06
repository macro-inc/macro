# connect_api_connectors

## What it is

Connect's own MCP servers for apps whose connector is an API (Google Drive,
Tasks, Meet, Forms, YouTube, Slack, Autodesk, HighLevel), their vendor REST
clients, and Slack App Homes with their disconnect pages.

## Scope

- Owns: `domain` (one module per vendor's tools, `Connector`,
  `ApiConnectorsService`, `SlackHomes`, the vendor ports), `inbound` (JSON-RPC
  server, disconnect pages), `outbound` (one REST client per vendor host).
- Not here: grants and disconnects → `connect_core` ports, implemented by
  `connect_connections`; storage → `connect_store`.

## Checks

- `cargo check -p connect_api_connectors --no-default-features`: the domain
  alone. Tool tests run `wiremock` against the real adapters.

## Gotchas

- A new connector: a `domain/<vendor>.rs` tool module, a port and adapter
  only for a new host, a `Connector` arm, and the registry entry.
- Tools never log or record their arguments or results; a Home shows only
  the tool's name. Spans carry the catalog's tool name, never client text.
- Every REST attempt goes through `outbound/rest.rs`'s `send` (trace context,
  `connect.vendor.request`); vendor hosts come from the adapters'
  constructors, not `macro_service_urls`. No GenAI spans: no model runs here.
- Whole-app tests: `connect_server` (`api_connector_test`, `slack_home_test`).
