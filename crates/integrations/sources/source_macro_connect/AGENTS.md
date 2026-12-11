# source_macro_connect

The connector service (Macro Connect) as a source; Macro is one of its OAuth
clients through `connector_client`. Catalog: providers and
`provider/server` products.

## Gotchas

- Connect flows live in Redis; grants are KMS-sealed in `connector_grants`,
  connections in `connector_connections`; the signing key is KMS or a local PEM.
- One `/providers` entry is one OAuth client, grant and app; all its MCP
  servers are dialed. A `missing_scope` refusal marks the grant and the next
  connect merges the scopes (Grant Management `merge`).
- Proxied calls are DPoP-signed per request (`mcp_toolset::signed`);
  vendor redirects follow `integrations_outbound::redirects`.
- A product (`google/drive`) is never connected, counted or held alone: the
  catalog's `part_of` sends it to its provider, and `connect`, `finish`
  and `holders` read a product id as its provider (`provider_of_product`).
  A connection's handle and `apps` are the provider id.
- `finish(Redirect)` checks the flow's user against `may_finish` before
  anything is consumed or redeemed; another caller's flow is `Ok(None)`.
- The SET receiver and client JWKS routes are `routes::vendor_routes`,
  mounted through `integration_catalog`; `ConnectorLoginCheck` runs at
  startup. Registered with the `Holders` capability.
- Only `integration_catalog` depends on this crate.
