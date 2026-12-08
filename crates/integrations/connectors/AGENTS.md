# connectors

The apps and MCP servers a user connects, which connection counts for each app,
and how chat, agents, the sandbox proxy, imports and the web reach them. No
other crate may name a source (native, GitHub link, connector)
or tell which one holds a connection. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p connectors_core -p connectors_inbound -p connectors_outbound --features test-fakes`, and without the feature.
  Consumers test against `fake::FakeConnectors`; never hand-write a fake store.

## Gotchas

- Consumers get only the three traits in `core/src/service.rs`, never a
  public path to a source. Which source counts per app and flag is the pure
  table in `core/src/resolve.rs`; a new source gets its column there, rule
  tests first.
- `outbound/src/macro_connect_flag.rs` alone reads the `macro-connect`
  flag; the string is in no other Rust file (CI checks). On, an app the
  connector service lists goes through it; off, only the GitHub account link
  and servers added by URL remain. GitHub always uses its account link.
- Macro is an OAuth client of the connector service (closed source, never
  here; `outbound/src/connector/`). A connection is a `connector_connections` row
  (`grant_id`) plus `connector_grants`; a row without a grant
  needs reconnecting. Only the flow's account redeems a redirect.
- Every call to a user's server goes through `McpHttp`
  (`outbound/guarded_http.rs`), which refuses non-public addresses on the
  address actually connected to; the egress proxy shares it.
- Call `build`/`compose` once per process: the flag and catalog
  caches live in what it returns.
- Only a person in the app manages another account's connections; account
  managers, scoped runs and programs never do, and anyone else's account is
  404. `remove_all` serves internal callers only.
- Revalidate a REST credential after an async fetch with
  `ApiHandle::uses_same_credential`; Macro Connect names no account, so callers
  that must revalidate refuse that route up front.
- `connector_connections` is keyed `(user_id, app_slug)`; completing a flow
  updates its grant pointer without revoking another grant. Only reconnects
  of `needs_reauth` grants ask the connector to replace that grant.
- GitHub's `mcp_servers` row stores only the link's toggle and name; the link
  source owns GitHub.
- Never read `mcp_overlays`: catalog apps come from the connector. Historical
  migrations and connection rows remain; native rows are always URL servers.
- OAuth state lives in Redis apart from the server row: a surviving row does
  not mean its sign-in finished.
- A URL server with no grant is connected; one with a dead grant needs reauth.
  A revoked refresh token is found only when dialing.
- Local connector: `MACRO_LOCAL_CONNECTOR=<checkout> just run_local`
  ([running locally](../../../docs/development/running-locally.md#the-connector-service-macro-connect)).
