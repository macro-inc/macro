# connect_gateway

## What it is

The MCP gateway (`/v1/users/{external_user_id}/mcp/{app_id}`): forwards a
user's MCP traffic to the vendor's own server with their grant, refreshing once
on a 401, and hands apps whose connector is an API to `ApiConnectors`.

## Scope

- Owns: `inbound` (proxy, header deny lists, `ApiConnectors` port, router),
  `outbound::VendorMcp`.
- Not here: grants → `connect_core::domain::ports::Grants`; Connect's own MCP
  servers → `connect_api_connectors`.

## Boundaries

- Depends on `connect_core`, `connect_registry`, `connect_client`.

## Gotchas

- The gateway changes nothing a client sends but `initialize` versions past
  the handshake and the deny-listed headers (`inbound/proxy/headers.rs`).
- `VendorMcp` turns off gzip: the workspace turns on reqwest's `gzip`.
- Whole-app tests: `connect_server` (`gateway_test`, `conformance_test`).
