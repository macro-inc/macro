# agent_egress

The security boundary for sandboxed coding agents. A sandbox holds only a
short-lived session token; this crate resolves it per request to the upstream
credential (MCP app, custom server, GitHub installation token) and decides
whether the request is allowed. The `src/lib.rs` doc comment maps the flow;
`outbound/src/forwarder.rs` stays a thin port so decisions test without a
socket. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- The sandbox never sees an upstream credential; every egress path goes
  through a port here, never a bypass in the harness. A new credential type
  is a port in `core/src/ports.rs`, an adapter, dispatch in
  `core/src/service.rs`, and `core/src/approval.rs` if the owner approves.
- Connected apps and custom servers resolve only through
  `connectors::McpConnectionsService`; never read a connection store, flag or
  catalog table (`integrations`, `mcp_overlays`) here.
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
- Every path that sends an `UpstreamCall` calls `settle` with the outcome
  (a 401/403, 5xx or no answer tells a source that caches the upstream, like
  Nango's agent sessions, to drop it); a new send path must too, and must
  record the exchange once through `service/audit.rs` (`with_audit`, the
  connectors' sink; `served_by` says who served it).
- Macro API tokens minted for a session sign the session's bound agent
  (`agent_session.bot_id`), never one from the request; cache credentials by
  owner, agent and session.
- Outbound clients come from `public_address::guarded` (`client_builder`,
  `check_url`): a custom server's URL is user input.
- Refusals (`EgressError::is_refusal`) log at `info` and never mark spans as
  errors; never put `err` on a route's or resolver's `#[tracing::instrument]`.
  Spans record sizes and outcomes, never MCP arguments or results.
- An event-stream `GET` answered 2xx without `text/event-stream` is returned
  as 405, or MCP clients reconnect in a loop.
- `macro-sdk` holds (agent permissions programs): only the owner approves or
  denies, from a person's own session (`NeedsPerson`); approve-for-good
  leaves no standing approval, since the gate writes the session allow.

## Checks

- `cargo test -p agent_egress_core -p agent_egress_inbound -p agent_egress_outbound` (`SQLX_OFFLINE` unset).
