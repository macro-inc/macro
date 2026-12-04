# agent_egress

## What it is

Part of agent sessions: the security boundary for sandboxed coding agents.
A sandbox running model-authored code holds only a short-lived session
token; this crate resolves that token to the right upstream credential (an
MCP app, a custom server, or a GitHub installation token) on each request.

## Start here

- `src/lib.rs` doc comment: the full request flow (session token → grant →
  credential port → forward).
- `src/domain/service/actor.rs`: per-call requester/owner selection and cross-account approval policy.
- `src/outbound/actor_mcp.rs`: independent authenticated MCP sessions for tool listing/calls; credentials never share upstream session state.
- `src/outbound/budgeted_mcp.rs`: wraps the actor transport. One in-memory
  lane per account and upstream (URL plus scope headers), shared by that
  account's sessions on this instance only, so each replica grants its own
  budget: 4 in flight, starts 100 ms apart, a lane-wide `Retry-After`
  cooldown (plus jitter) after a 429, and retries until no attempt may start
  after 25 s. It wraps only `tools/call` sends, so held approvals never take a
  permit and listings never queue. The sandbox proxy shares the lanes: a
  routine's burst can make the owner's interactive agent wait up to 25 s on
  the same app, by design, since they spend one quota.
- `src/domain/service.rs`: `EgressServiceImpl` — steps 2 and 3 (token → grant,
  grant → credential).
- `src/domain/ports.rs`: `SessionAuthority`, `McpCredentials`, `GithubTokens`,
  `Forwarder`.
- `src/outbound/mcp_credentials.rs` / `macro_mcp.rs` / `github_tokens.rs`:
  the credential resolvers. Connected apps and custom servers resolve only
  through `connectors::McpConnectionsService` (`connections_to(owner,
  sought).scoped(selection).permit(key)` then `upstream`); never read a connection
  store, the flag or the overlay table here.
- The agent's selected app list (`SessionGrant::selection`, from the
  session's `AgentMcpServers`) is a permission: a destination outside it is
  `EgressError::OutOfScope` (403; a tool result on the actor path). An app
  in scope the owner cannot use is first offered to
  `permit_unconnected`: where its counted source addresses any user
  (Pipedream), it resolves `McpResolution::Unconnected` and everything but
  `tools/call` is forwarded under the owner's scoping headers, so the
  session lists the real tools from its first turn and calls flow once the
  owner connects (runtimes such as `agent_inmem` keep their first listing
  for the session). Otherwise it has no upstream: the proxy answers its MCP
  client itself (`answer_unusable`): `initialize`/`ping` succeed,
  `tools/list` offers one `how_to_connect` tool, and every `tools/call`
  answers the connect prompt. A `how_to_connect` call that reaches a
  connected app or server is answered locally too (the upstream has no
  such tool), saying its tools arrive with the next session.
- `AccountMcpExchange` (`src/domain/service/account.rs`): `tools/list`/
  `tools/call` on an account's own connected apps and custom servers, with no
  session: an agent teammate's scripts calling with its own key. It resolves
  over everything the account connected (`Selection::All`), never reaches
  Macro's own server or previews, holds nothing for approval, and shares the
  budgeted transport. `McpCaller` names who an exchange is for: a session
  (whose agent Macro's own server signs in, and whose upstream MCP sessions
  are its own) or an account (one upstream MCP session per app it calls).
- `src/inbound/axum_router.rs`: the HTTP entry point the sandbox calls.
- `SessionMcpExchange` (`src/domain/service/actor.rs`): in-process
  `tools/list`/`tools/call` on a connected app or custom server for a caller
  that authorized against the session itself (code executions'
  `macro.connectedApps`). It reads the grant by session id
  (`SessionAuthority::authorize_session`), never reaches Macro's own server or
  previews, and shares the actor path's credential resolution and
  not-connected answers. A call as the owner in a turn someone else prompted
  is held per call through `OwnerApprovals::hold_in_process`, the same
  approval record as the native tool gate. An upstream HTTP 429 on a
  `tools/call` is `EgressError::RateLimited` (with its `Retry-After`), which
  `exchange_as` returns as an error, never as an `isError` result (the
  sandbox proxy answers a tool result saying the call did not run).
- A hold on an agent's permissions (`SDK_PERMISSION_SLUG`, `macro-sdk`,
  `PermissionApprovals::hold_permissions`): a JS tools program that may call
  "ask" operations waits for the account it acts as (recorded as the
  approval's owner, sent as the notice's `approver`); its arguments carry
  `permission.operations`. Always allowing remembers one standing approval
  per operation for that account. Only a person's own session may approve or
  decline it (`answer`'s `by_person`); other holds ignore that.

## Scope

- Owns: resolving a session token to a scoped upstream credential and
  deciding whether a request is allowed; never names a destination itself.
- Not here: byte-shovelling the forwarded request — `src/outbound/forwarder.rs`
  is a thin port deliberately kept separate so the decision logic is testable
  without a socket.

## Boundaries

- Depends on: `agent_session` (session/owner lookup), `agent_runtime_protocol`.
- Used by: `agent_harness_service`, `preview_gateway`.

## Recipes

- Add a new upstream credential type: `src/domain/ports.rs` (new port) →
  `src/outbound/` (adapter) → `src/domain/service.rs` (dispatch) →
  `src/domain/approval.rs` if it needs owner approval.

Require `acting_as: requester | owner` on account-using session MCP calls;
resolve it before credentials, strip it before upstream dispatch, and ask for
approval only when the selected account differs from the verified requester.
Check turn authority through `TurnPrompter::acting_user()`: System turns never
inherit requester access, including malformed records retaining a user ID.
A Program turn (a program or routine prompted it for the user) acts with that
user's access, so its calls are held or not exactly as the user's own turn's.
Keep discovery on the session owner's configured catalog. Requester-only
integrations are not advertised by this version. A missing selected connection
returns an actionable tool error; never fall back to another account.
Actor selection covers executable tool calls; initialization and other non-tool
MCP methods retain their existing owner proxy behavior. Git and preview egress
retain their existing session/repository identities.

## Checks

- `cargo test -p agent_egress` (`SQLX_OFFLINE` unset).

Session-egress Macro API tokens (`MacroApiTokens::mint`) carry the session's
bound agent (`agent_session.bot_id`, read off the row as `SessionGrant.agent`) as
their signed `agent_id` claim and retain `agent_session_id` provenance, so
code mode can mint a fresh invocation correlation. Cache credentials by owner,
agent, and session. The bot
never comes from the request. `MacroApiTokenSigner::mint_for_agent` callers
(code mode) choose the claim themselves, plus an optional signed `agent_via`
client label (public MCP code mode signs the MCP client's name) and a
`SignedCorrelation`: the code-mode correlation and its session's scope, signed
as `agent_scope` so services with no database enforce it too; `mint_for`
signs none of these claims. `mint_for_routine` signs the routine whose run the
token acts for (and optionally an agent; `None` writes as the owner, and a
scope, `dry_run` for a routine's dry run).

## Telemetry

- Every upstream MCP exchange, sandbox or in-process, is one
  `connected_app.mcp_exchange` client span (`traced_exchange` in
  `domain/service/actor.rs`): `server.address`, `app.kind` / `app.key` (the
  connected-app slug or custom-server key), `mcp.method`,
  `mcp.request_bytes` / `mcp.response_bytes` (JSON lengths) and `mcp.outcome`
  (`ok`, `tool_error`, `rate_limited`, `upstream_error`). Never arguments or
  results. A new upstream session's handshake is its own
  `connected_app.mcp_connect` child, and a `tools/call`'s pacing is its
  `mcp.call_budget` child (`wait_ms`, `attempts`, `rate_limited`).
- The sandbox proxy's routes never mark a refusal as an error. A closed
  session, a missing token, an unknown server or a disallowed method
  (`EgressError::is_refusal`) is logged at `info` and leaves its spans unset,
  so error spans and error logs stay about faults (upstream, internal, an
  unreachable repository), which also mark the route's span through
  `otel.status_code`. Log a new refusal through `log_proxy_error` (or, in a
  step under the proxy, only a fault through `log_fault`), and never put `err`
  on a route's, resolver's or the session authority's
  `#[tracing::instrument]`: an event carrying the error marks the span at any
  level.

## Gotchas

- Never let the sandbox see an upstream credential directly; every egress
  path must go through a port here, not a bypass in the harness.
- `ReqwestForwarder` and `HttpActorMcpTransport` build their clients from
  `connectors::guarded_http::client_builder` and check IP-literal URLs
  before sending: a custom server's URL is whatever its owner typed.
  Their `AddressPolicy` comes from the environment, so only a local stack
  reaches private addresses.
- An MCP event-stream `GET` whose upstream answers 2xx with anything but
  `text/event-stream` (some hosted servers answer a web page) is answered 405
  with no body, as a server offering no stream would: an MCP client reads any
  2xx as a stream and, when it ends, reopens it in a loop for the session's
  life.

## Related

- Rules: `.agents/rules/rust/security.md`, `.agents/rules/rust/architecture.md`
