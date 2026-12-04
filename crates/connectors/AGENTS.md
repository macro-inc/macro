# connectors

## What it is

Macro's integrations: the apps and MCP servers a user connects, which
connection counts for each app, and how chat, agents, the sandbox proxy,
imports, Granola sync and the web reach them. No other crate can name a
source (native servers, the GitHub link, Pipedream, Macro Connect) or tell
which one holds a connection.

## Start here

- `src/lib.rs`: the public surface; everything else is private.
- `src/domain/service.rs`: the only way in: `McpConnectionsService`,
  `ApiConnectionsService` and `ConnectionManagementService`, all implemented
  by `Connectors`.
- `src/domain/resolve.rs`: the pure rule table (which source counts per app
  and flag); its tests are the rules.
- `src/domain/policy.rs`: the only reader of the `macro-connect` flag.
- `src/composition.rs`: `build`/`compose`, the only adapter constructor.
- `src/inbound/`: `/connectors`, managed accounts' routes, vendor callbacks
  and the AI tools.
- `src/outbound/`: one `Source` per module (`native/`, `github_link.rs`,
  `pipedream/`, `macro_connect/`).

## Scope

- Owns: connection state, source resolution, MCP and REST access through the
  counted connection, OAuth callbacks.
- Not here: the Connect client → `crates/connect_client`, a pinned copy never
  edited, used only from `src/outbound/macro_connect/`.

## Boundaries

- Depends on: `connect_client`, `mcp_toolset`, `ai_toolset`, `feature_flags`,
  `authentication_service_client`, `rmcp`.
- Used by: `agent_egress`, `agent_harness`, `agent_code_mode`, `ai_tools`,
  the import crates, `granola_sync`, `onboarding`, agent_harness_service,
  document_storage_service.

## Recipes

- Add a source: a module under `src/outbound/` implementing `Source`, a
  `SourceKind`, its column in `resolve.rs` with rule tests first, then
  `composition.rs`.
- Give consumers something new: a method on one of the three traits, served
  from `resolve`'s answer; never a new public path to a source.

## Checks

- `cargo test -p connectors --features test-fakes`, and without the feature.
- Consumers test against `fake::FakeConnectors` (feature `test-fakes`); never
  hand-write a fake store.

## Gotchas

- Every call to a user's server goes through `McpHttp`
  (`outbound/guarded_http.rs`), which refuses non-public addresses on the
  address actually connected to; the egress proxy shares it.
- Call `build`/`compose` once per process: the flag, overlay and catalog
  caches live in what it returns. The `macro-connect` string appears in no
  other Rust file (CI checks).
- Only a person in the app manages another account's connections; account
  managers, scoped runs and programs never do, and anyone else's account is
  404. `remove_all` serves internal callers only.
- Revalidate a REST credential after an async fetch with
  `ApiHandle::uses_same_credential`; Macro Connect names no account, so
  callers that must revalidate refuse that route up front.
- `pipedream_mcp_connections` is keyed `(user_id, app_slug)` for both hosted
  providers: completing through one replaces and revokes the other's row.
- GitHub's `mcp_servers` row stores only the link's toggle and name; the link
  source owns GitHub.
- Deleting an app's `mcp_overlays` row changes which source counts for it as
  soon as the migration runs; old overlay connections become custom servers.
- OAuth state lives in Redis apart from the server row: a surviving row does
  not mean its sign-in finished.
- A URL server with no grant is connected; one with a dead grant needs
  reauth. A revoked refresh token is found only when dialing.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
