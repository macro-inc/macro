# connectors

## What it is

Part of agent sessions / AI tooling. Owns Macro's integrations: the apps and
MCP servers a user connects, which connection counts for each app, and how
chat, agents, the sandbox proxy, imports, Granola sync and the web reach them.
No other crate can name a source (native servers, the GitHub account link,
Pipedream, Macro Connect) or tell which one holds a connection.

## Start here

- `src/lib.rs`: the public surface. Everything else is private.
- `src/domain/service.rs`: the three service traits, the only way in, and
  `Connectors`, their one implementation: `McpConnectionsService` (a user's
  answer, tools for in-process agents, the sandbox proxy's upstream),
  `ApiConnectionsService` (an app's REST API through the counted connection;
  `call` decodes the body as text, `call_bytes` keeps it byte for byte for
  downloads, served by Pipedream's proxy only, other sources refuse;
  `ApiHandle::downloads_bytes` and `Surfaces::api_downloads` say which, and
  an import declared `ImportSurface::DownloadApi`, Google Drive's, is
  `importAvailable` only through such a connection),
  `ConnectionManagementService` (list, connect, add a server, enable, rename,
  remove, and `remove_all`: every connection of an `AgentAccount`, for
  closing it, answering what went and any failure; served to internal callers
  only at `DELETE /internal/connectors/user/{id}`, which answers 404 for a
  person's account and which authentication_service calls when an agent
  teammate is removed).
- `src/domain/resolve.rs`: the pure function that applies the rules (which
  source counts per app and flag, disabled is not connected, one answer per
  app, `slack_v2` is `slack`, a native row is an app only at its overlay URL,
  API access from the counted connection, a failed flag read is off). Its
  tests are the rule table and the properties. Agent scope (rule 7) is
  `McpConnections::scoped`/`permit` in `domain/models.rs`;
  `permit_unconnected` permits an app in scope the user cannot use, which
  `upstream` addresses only where its counted source can reach any user
  (`Source::address_unconnected`: Pipedream, by user and slug), for the
  proxy to list its tools before they connect. A GitHub link that
  needs reauth (rule 8) is `outbound/github_link.rs`.
- `src/domain/policy.rs`: the only reader of the `macro-connect` flag, through
  one per-user cache. The string appears in no other Rust file (CI checks).
- `src/composition.rs`: `build`/`compose`, the only constructor of adapters.
  Call one once per process; the flag, overlay and Connect catalog caches
  live in what it returns. It re-exports the config types hosts fill in.
- `src/inbound/`: `axum_router.rs` (`/connectors`; each connector's
  `importAvailable` comes from the host's `dto::Importable`, where an import
  still being rolled out is `with_flagged` and read per user through
  `with_import_flags`), `managed.rs`
  (`/teammates/{account}/connectors`: the same routes for an account the
  caller manages, such as an agent teammate's for its owner; the host says
  who manages whom through `ConnectorsRouterState::with_managed_accounts`,
  anyone else's account is 404, only a person in the app manages (never an
  account manager's or scoped run's credential, or a program), and a managed
  account gets 403 changing its own connections on `/connectors`), `callbacks.rs` (the
  fixed-path routes vendors call: MCP OAuth callback and client metadata,
  Connect consent, Pipedream webhook), `toolset.rs` (`DiscoverConnectors`,
  `ConnectMcpServer`; `run` keeps refusals and outages apart for hosts that
  are not an agent loop).
- `src/outbound/`: one module per source, each one `Source`
  (`domain/ports.rs`): `native/`, `github_link.rs`, `pipedream/`,
  `macro_connect/`; `hosted_connections.rs` is the table Pipedream and Connect
  share, each bound to its own `provider`.

## Boundaries

- Depends on: `connect_client` (the only Connect crate; a pinned copy, never
  edit it, not even its `AGENTS.md`, which still names `pipedream_mcp`; its
  one user is `connectors`, in `src/outbound/macro_connect/`),
  `mcp_toolset`, `ai_toolset`, `feature_flags`,
  `authentication_service_client`, `rmcp`.
- Used by: `agent_egress`, `agent_harness`, `agent_code_mode`, `ai_tools`,
  `import*`, `granola_sync`, `onboarding`, `services/agent_harness_service`,
  `services/document_storage_service`.

## Recipes

- Add a source: a module under `src/outbound/` implementing `Source` (and
  `McpConnection`/`ApiConnection` for what it provides), a `SourceKind`,
  its column in `resolve.rs`'s table with rule tests first, then
  `composition.rs`.
- Give consumers something new: a method on one of the three traits, served
  from `resolve`'s answer; never a new public path to a source.
- Revalidate a resolved REST credential after an asynchronous fetch with
  `ApiHandle::uses_same_credential`. Pipedream compares its opaque account ID;
  Macro Connect names none (`ApiHandle::has_credential_identity` is false), so
  a caller that must revalidate refuses that route up front. The listing says
  the same through `Surfaces::api_names_account`: an import declared
  `ImportSurface::AccountApi` (Attio's) is `importAvailable` only through a
  connection whose API names its account.

## Checks

- `cargo test -p connectors --features test-fakes` and without the feature
  (`SQLX_OFFLINE` unset; the repository tests need local MacroDB).
- Consumers test against `fake::FakeConnectors` (feature `test-fakes`): the
  real services over in-memory sources, so a test can only hold states the
  rules produce. Never hand-write a fake store.
- The sources' vendor calls are covered end to end against dev by the nightly
  connectors suite, not by tests over hand-written JSON.

## Gotchas

- Every call to a user's server (transport, OAuth discovery, registration,
  refresh) goes through `McpHttp` in `outbound/guarded_http.rs`, which refuses
  non-public addresses on the address actually connected to. The egress
  proxy uses the same guard (`connectors::guarded_http`).
- `pipedream_mcp_connections` is keyed `(user_id, app_slug)` for both hosted
  providers: completing through one replaces and revokes the other's row.
  A `connect` row keeps Connect's app id in `account_id`.
- GitHub's `mcp_servers` row only stores the link's toggle and name; the
  native source skips it and the link source owns GitHub.
- Deleting an app's `mcp_overlays` row (Attio's, in
  `20261201205532_hand_attio_back_to_pipedream`) changes which source counts
  for that app as soon as the migration runs, whatever any import flag says:
  agents' tools and API access for it come from Pipedream, or from Macro
  Connect for a user whose `macro-connect` flag is on when Connect serves the
  app (`counted_source`), so users connect it again there. A connection made
  through the old overlay is no longer the app: its native row stays a server
  added by URL at the vendor's MCP URL, listed and usable as that custom
  server until the user removes it, and never counts for the app or an import.
- OAuth state lives in Redis apart from the server row: a row surviving does
  not mean its sign-in did.
- A server added by URL with no grant is connected (anonymous servers work);
  one whose row shows a dead grant (a sign-in that never finished, an expired
  token with no refresh token) needs reauth, as the proxy would refuse it.
  A refresh token the server revoked is found only when dialing.
- A provider's outage is not ours: the Pipedream client puts an
  `upstream_error::UpstreamError` on a 5xx, 429 or unanswered call (the
  token fetch too), `outbound::reported` keeps it on top of the report, and
  `ConnectorsError::from` makes it `ConnectorsError::Upstream`, which the
  `/connectors` and `/teammates/{account}/connectors` routes answer 503 with
  `UpstreamErrorResponse`, and the agent tools as unavailable. A body that
  does not decode and a dead MCP dial are still internal. Users never see "Pipedream": the outage is named "The app
  connection service". `FakeConnectors::with_pipedream_down` stands one in.
- `FakeConnection::answering_in_turn` takes text and byte answers in one
  queue; a text call answered with non-UTF-8 bytes fails, as a decode would.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
- Skills: `cloud-storage-hexagonal-architecture`
