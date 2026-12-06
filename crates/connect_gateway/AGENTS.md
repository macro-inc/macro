# connect_gateway

## What it is

The MCP gateway (`/v1/users/{external_user_id}/mcp/{app_id}`): forwards a
user's MCP traffic to the vendor's own server with their grant, refreshing once
on a 401, and hands apps whose connector is an API to `ApiConnectors`.

## Scope

- Owns: `domain` (`GatewayService`: routing, the replay-once policy, tool-call
  records; `VendorMcpPort`), `inbound` (handler, header deny lists,
  `ApiConnectors` port), `outbound::VendorMcp`.
- Not here: grants → `connect_core` `Grants`; Connect's own MCP servers →
  `connect_api_connectors`.

## Checks

- `cargo check -p connect_gateway --no-default-features`: the domain alone,
  with no HTTP crate.

## Gotchas

- Frozen: the route, status and error codes (`McpErrorResponse`), and the
  span names `connect.mcp.proxy` / `connect.mcp.vendor_http` with their
  `refresh_retry` values.
- The gateway changes nothing a client sends but `initialize` versions past
  the handshake (`domain/negotiation.rs`) and the deny-listed headers
  (`inbound/proxy/headers.rs`).
- Vendor hosts come from the registry, not `macro_service_urls`, and each
  request carries `traceparent` to the vendor.
- The customer id arrives as `Extension<Uuid>` from `customer_auth`: request
  identity, not a service, so `rust-no-axum-extension-param` warns on it.
- `VendorMcp` turns off gzip: the workspace turns on reqwest's `gzip`. Spans
  log a fixed `error_kind`, never reqwest's text (it quotes the URL).
- Whole-app tests: `connect_server` (`gateway_test`, `conformance_test`).
