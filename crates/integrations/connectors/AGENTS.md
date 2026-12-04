# connectors

## What it is

Part of agent sessions / AI tooling. Owns Macro's integrations: the apps and
MCP servers a user connects, which connection counts for each app, and how
chat, agents, the sandbox proxy, imports, Granola sync and the web reach them.
Only the `connectors_*` crates name a source (native servers, the GitHub
account link, Pipedream, Macro Connect); no consumer can tell which one holds
a connection.

## Start here

- `outbound/src/composition.rs` pins the core's MCP session parameter to
  rmcp: `Connectors`, `McpHandle`, `McpConnections` and `Permitted<'a>` are
  the production bindings over `McpServer`; callers name them there.
- `core/` (`connectors_core`): models, ports, the rules, the services and the
  tool request/response types (`tools.rs`). No I/O: the live MCP session is
  the `McpRuntime::Server` parameter and toolsets are `McpRuntime::Tools`.
- `core/src/service.rs`: the three service traits, the only way in, and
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
- `core/src/resolve.rs`: the pure function that applies the rules (which
  source counts per app and flag, disabled is not connected, one answer per
  app, `slack_v2` is `slack`, a native row is an app only at its overlay URL,
  API access from the counted connection, a failed flag read is off). Its
  tests are the rule table and the properties. Agent scope (rule 7) is
  `McpConnections::scoped`/`permit` in `core/src/models.rs`;
  `permit_unconnected` permits an app in scope the user cannot use, which
  `upstream` addresses only where its counted source can reach any user
  (`Source::address_unconnected`: Pipedream, by user and slug), for the
  proxy to list its tools before they connect. A GitHub link that
  needs reauth (rule 8) is `outbound/src/github_link.rs`.
- `outbound/src/macro_connect_flag.rs`: the only reader of the `macro-connect`
  flag, through one per-user cache. The string appears in no other Rust file (CI checks).
- `outbound/src/composition.rs` (re-exported as `connectors::composition`):
  `build`/`compose`, the only constructor of adapters.
  Call one once per process; the flag, overlay and Connect catalog caches
  live in what it returns. It re-exports the config types hosts fill in.
- `inbound/src/`: `axum_router.rs` (`/connectors`; each connector's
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
  `ConnectMcpServer`, whose request type is in `connectors_core::tools`;
  `DiscoverConnectors::run` and `connect_mcp_server` keep refusals and
  outages apart for hosts that are not an agent loop).
- `outbound/src/mcp_runtime.rs`: `RmcpRuntime`, the core's MCP runtime over
  rmcp, and `UserMcpTools`, the toolset over a user's dialed sessions.
- `outbound/src/fake.rs`: `FakeConnectors` (feature `test-fakes`, re-exported
  as `connectors::fake`) and the service tests that run over it.
- `outbound/src/`: one module per source, each one `Source<McpServer>`
  (`core/src/ports.rs`): `native/`, `github_link.rs`, `pipedream/`,
  `macro_connect/`; `hosted_connections.rs` is the table Pipedream and Connect
  share, each bound to its own `provider`.

## Boundaries

- `connectors_core` depends only on pure crates (`ai_tool_annotations`,
  `macro_user_id`, `http`, `url`, serde/schemars/utoipa); never `mcp_toolset`,
  `ai_toolset`, `feature_flags`, `rmcp` or HTTP clients.
- `connectors_outbound` depends on: `connect_client` (the only Connect crate;
  a pinned copy whose source stays unchanged; its one user is `connectors`, in
  `outbound/src/macro_connect/`), `mcp_toolset`, `ai_toolset`,
  `feature_flags`, `authentication_service_client`, `rmcp`.
- Used by: `agent_egress`, `agent_harness`, `agent_code_mode`, `agent_tools`,
  `import*`, `granola_sync`, `onboarding`, `services/agent_harness_service`,
  `services/document_storage_service`.

## Recipes

- Add a source: a module under `outbound/src/` implementing `Source` (and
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

- `cargo test -p connectors_core` (pure: the rules, models and their
  properties), `cargo test -p connectors_inbound`, and `cargo test -p
  connectors_outbound` (the sources and the service tests over the fake;
  `SQLX_OFFLINE` unset, the repository tests need local MacroDB).
- `cargo check -p connectors_core` alone: its normal graph must stay free of
  `mcp_toolset`, `ai_toolset`, `feature_flags`, `rmcp` and HTTP clients.
- Consumers test against `fake::FakeConnectors` (feature `test-fakes`): the
  real services over in-memory sources, so a test can only hold states the
  rules produce. Never hand-write a fake store.
- The sources' vendor calls are covered end to end against dev by the nightly
  connectors suite, not by tests over hand-written JSON.

## Gotchas

- Generic code over `S: McpConnectionsService` that needs the concrete rmcp
  types binds them: `S: McpConnectionsService<Server = McpServer>` to name a
  handle or answer, `Tools = UserMcpTools` to run the tools. A core keeps both
  opaque.
- The core's generic types write `Clone`/`Debug` by hand: a derive would
  require `McpServer: Clone + Debug`, which it is not.

- Every call to a user's server (transport, OAuth discovery, registration,
  refresh) goes through `McpHttp` in `outbound/src/guarded_http.rs`, which refuses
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
- `FakeConnection::answering_in_turn` takes text and byte answers in one
  queue; a text call answered with non-UTF-8 bytes fails, as a decode would.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
- Skills: `cloud-storage-hexagonal-architecture`
