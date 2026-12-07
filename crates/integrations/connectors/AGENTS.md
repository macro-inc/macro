# connectors

The apps and MCP servers a user connects, which connection counts for each app,
and how chat, agents, the sandbox proxy, imports and the web reach them. No
other crate may name a source (native, GitHub link, the connector service)
or tell which one holds a connection. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p connectors_core -p connectors_inbound -p connectors_outbound --features test-fakes`, and without the feature.
  Consumers test against `fake::FakeConnectors`; never hand-write a fake store.

## Gotchas

- Consumers get only the three traits in `core/src/service.rs`, never a
  public path to a source. Which source counts per app and flag is the pure
  table in `core/src/resolve.rs`; a new source gets its column there, rule
  tests first.
- The connector service holds hosted grants; `connector_connections` is only
  Macro's index (by connection id), kept current by its signed events
  (`POST /connectors/events`, applied once per event id). A hosted flow is
  stored only after `complete` with the browser's `{session, confirm}`.
- Every request to the service carries a fresh connector token
  (`ConnectorTokens`); never log one. `upstream` takes the caller's
  `CallContext`: egress's token names the session's agent and session.
  Provider ids map to app slugs in `outbound/src/connector_service/apps.rs`;
  an app's MCP and REST providers answer as one connection, and a REST token
  serving its vendor's MCP server (Linear) is listed there. A connect goes
  through the MCP one unless it asks for `ConnectSurface::Api` (imports do).
- Every call to a user's server goes through `McpHttp`
  (`outbound/guarded_http.rs`), which refuses non-public addresses on the
  address actually connected to; the egress proxy shares it. The one
  exception is the service itself: its upstream is `Upstream::macro_service`,
  which egress dials pinned to exactly `ConnectorServiceUrl`'s origin.
- The catalog always offers overlaid apps and GitHub
  (`app_directory/names.rs`); the service's entry wins where it lists one.
- Call `build`/`compose` once per process: the flag, overlay and catalog
  caches live in what it returns.
- Only a person in the app manages another account's connections; account
  managers, scoped runs and programs never do, and anyone else's account is
  404. `remove_all` serves internal callers only.
- Revalidate a REST credential after an async fetch with
  `ApiHandle::uses_same_credential`.
- GitHub's `mcp_servers` row stores only the link's toggle and name; the link
  source owns GitHub.
- Deleting an app's `mcp_overlays` row changes which source counts for it as
  soon as the migration runs; old overlay connections become custom servers.
- OAuth state lives in Redis apart from the server row: a surviving row does
  not mean its sign-in finished.
- A URL server with no grant is connected; one with a dead grant needs reauth.
  A revoked refresh token is found only when dialing.
