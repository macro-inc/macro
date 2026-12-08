# connectors

The apps and MCP servers a user connects, which connection counts for each app,
and how chat, agents, the sandbox proxy, imports and the web reach them. No
other crate may name a source (native, GitHub link, Pipedream, the connector
service, Nango)
or tell which one holds a connection. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p connectors_core -p connectors_inbound -p connectors_outbound --features test-fakes`, and without the feature.
  Consumers test against `fake::FakeConnectors`; never hand-write a fake store.

## Gotchas

- Consumers get only the three traits in `core/src/service.rs`, never a
  public path to a source. Which source counts per app and `connect-v2` flag
  is the pure table in `core/src/resolve.rs`; a new source gets its column
  there, rule tests first.
- `outbound/src/connect_v2_flag.rs` alone reads the `connect-v2` flag (ast-grep
  `rust-connect-v2-flag-in-policy`; web: `useConnectV2Enabled`). Off, failed
  or no `CONNECTOR_CLIENT_ID`: exactly the pre-flag sources. On: the
  connector, Nango, the GitHub link and URL servers; Pipedream is not read
  (`resolve::reads`) and its rows stay.
- The connector source (`connector_client`) keeps `connector_connections`
  and KMS-sealed `connector_grants`; its calls are DPoP-signed per request
  (`RequestSigner`), and egress sends them only to the configured origin.
- Nango (`outbound/src/nango`, runbook `docs/runbooks/nango.md`) counts
  only flag on, for its static allowlist (`NangoApps`, from `NANGO_APPS` or
  the defaults); each app is over or under the connector, applied only in
  `resolve.rs`. Its rows live in `nango_connections`, never in
  `pipedream_mcp_connections`, so flag-on connects never replace a
  Pipedream row. Agent sessions are cached per process until 10 minutes
  before expiry; the proxy refuses any URL outside the app's `api_base`.
- Every call to a user's server goes through `McpHttp`
  (`outbound/guarded_http.rs`), which refuses non-public addresses on the
  address actually connected to; the egress proxy shares it.
- Call `build`/`compose` once per process: the flag, overlay and connector
  catalog caches live in what it returns.
- Only a person in the app manages another account's connections; account
  managers, scoped runs and programs never do, and anyone else's account is
  404. `remove_all` serves internal callers only.
- Revalidate a REST credential after an async fetch with
  `ApiHandle::uses_same_credential`; callers that must revalidate refuse a
  source that names no account up front.
- `pipedream_mcp_connections` is keyed `(user_id, app_slug)` across hosted
  providers: completing through Pipedream replaces any other provider's row.
  Rows the original Macro Connect left (`provider = 'connect'`) are no
  longer read; their data stays.
- GitHub's `mcp_servers` row stores only the link's toggle and name; the link
  source owns GitHub.
- Deleting an app's `mcp_overlays` row changes which source counts for it as
  soon as the migration runs; old overlay connections become custom servers.
- OAuth state lives in Redis apart from the server row: a surviving row does
  not mean its sign-in finished.
- A URL server with no grant is connected; one with a dead grant needs reauth.
  A revoked refresh token is found only when dialing.
