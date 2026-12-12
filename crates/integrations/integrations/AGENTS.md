# integrations

The apps and MCP servers a user connects, which connection counts for each app,
and how chat, agents, the sandbox proxy, imports and the web reach them. No
other crate may name a source (native, GitHub link, Pipedream, the connector
service, Nango, Composio) or tell which one holds a connection; the web
gets only a display `Provider` (its `key`). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).
Sources (`../sources`) are named only by `../integration_catalog`.
Consumers depend only on `core`; `outbound` is for the sources and the
catalog only, never re-exported (CS-75).

## Checks

- `cargo test` the family, `source_*` and `integration_catalog --features test-fakes`.
  Consumers use `integration_catalog::fake`.

## Gotchas

- Consumers get only the three traits in `core/src/service.rs` (the
  composed type is `core::mcp_runtime::Connectors`), and name a
  typed `served::Actor` on every call (the import job, the sync, the agent
  session, the routine, the user); it is what the audit records.
- The catalog tables decide (`core/src/serving.rs`, `resolve.rs`, rule
  tests first): a connection counts through its own source's row; new ones
  go to the integration's one serving row. Sources are registered into one
  `core::source::SourceSet` with what they can do (`Registered::holders`,
  `servers`); nothing matches on a `SourceId`.
- `source_macro_connect` (`connector_client`) keeps `connector_connections`
  and KMS-sealed `connector_grants`; its calls are DPoP-signed per request
  (`RequestSigner`), and egress sends them only to the configured origin.
- Every call to a user's server goes through `McpHttp` (`guarded_http.rs`),
  refusing non-public addresses as connected; egress shares its guard.
- Call `integration_catalog::composition::compose` once per process: the caches live in its answer.
- Only a person in the app manages another account's connections (not
  account managers, scoped runs or programs); anyone else's is 404.
  `remove_all` serves internal callers only.
- Revalidate a REST credential after an async fetch with
  `ApiHandle::uses_same_credential`; callers that must revalidate refuse a
  source that names no account up front.
- A retired source (`deprecated` whole) is read only by `previous`
  and `forget_previous`, never to list or count. Pipedream is retired.
  Old Macro Connect rows (`provider = 'connect'`) stay, unread.
- GitHub's `mcp_servers` row holds only the link toggle and name.
- `mcp_overlays` lists the built-in vendor servers, served by
  `source_native`; a server a user adds by URL is `source_custom`'s.
- A Connect product (`google/drive`) is its own row, served by its provider's
  connection (its row's `part_of`); never listed on its own.
- OAuth state lives in Redis apart from the server row: a surviving row
  doesn't mean sign-in finished.
- A URL server with no grant is connected; a dead grant needs reauth; a revoked refresh token shows only on dial.
