# agent_egress

## What it is

Part of agent sessions: the security boundary for sandboxed coding agents.
A sandbox holds only a short-lived session token; this crate resolves it to
the right upstream credential (MCP app, custom server, GitHub installation
token) per request and decides whether the request is allowed.

## Start here

- `src/lib.rs` doc comment: the request flow (token → grant → credential →
  forward).
- `src/domain/service.rs`: `EgressServiceImpl`; `src/domain/ports.rs`:
  `SessionAuthority`, `McpCredentials`, `GithubTokens`, `Forwarder`.
- `src/domain/service/actor.rs`: per-call requester/owner selection, approval
  policy, `SessionMcpExchange`, and `traced_exchange` telemetry.
- `src/domain/service/account.rs`: `AccountMcpExchange` (an account's own
  apps, no session).
- `src/outbound/budgeted_mcp.rs`: per-instance call budget lanes per account
  and upstream (`tools/call` only).
- `src/inbound/axum_router.rs`: the HTTP entry point the sandbox calls.

## Scope

- Not here: forwarding bytes; `src/outbound/forwarder.rs` stays a thin port
  so the decision logic is testable without a socket.

## Boundaries

- Depends on: `agent_session`, `agent_runtime_protocol`, `connectors`.
- Used by: `agent_harness_service`, `preview_gateway`.

## Recipes

- New upstream credential type: port in `src/domain/ports.rs` → adapter in
  `src/outbound/` → dispatch in `src/domain/service.rs` →
  `src/domain/approval.rs` if it needs owner approval.

## Checks

- `cargo test -p agent_egress` (`SQLX_OFFLINE` unset).

## Gotchas

- The sandbox never sees an upstream credential; every egress path goes
  through a port here, never a bypass in the harness.
- Connected apps and custom servers resolve only through
  `connectors::McpConnectionsService`; never read a connection store, flag or
  overlay table here.
- The session's selected app list is a permission: anything outside it is
  `EgressError::OutOfScope` (403). An in-scope app the owner hasn't connected
  is answered locally (`how_to_connect`) or forwarded unconnected, never with
  another account's credential.
- Account-using calls carry `acting_as: requester | owner`, resolved before
  credentials and stripped before dispatch; approval is needed only when the
  account differs from the verified requester. System turns never inherit
  requester access (`TurnPrompter::acting_user()`).
- An upstream 429 on `tools/call` is `EgressError::RateLimited`, returned as
  an error, never an `isError` result.
- Macro API tokens minted for a session sign the session's bound agent
  (`agent_session.bot_id`), never one from the request; cache credentials by
  owner, agent and session.
- Outbound clients come from `connectors::guarded_http::client_builder` and
  check IP-literal URLs: a custom server's URL is user input.
- Refusals (`EgressError::is_refusal`) log at `info` and never mark spans as
  errors; never put `err` on a route's or resolver's `#[tracing::instrument]`.
  Spans record sizes and outcomes, never MCP arguments or results.
- An event-stream `GET` answered 2xx without `text/event-stream` is returned
  as 405, or MCP clients reconnect in a loop.

## Related

- Rules: `.agents/rules/rust/security.md`, `.agents/rules/rust/architecture.md`
