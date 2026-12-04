---
pr: 13149
title: "fix(agent-egress): stop pooled MCP sessions holding call spans open"
date: 2026-12-04
area: "agent-egress"
crates:
  - "agent_egress"
paths:
  - ".agents/rules/observability.md"
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/src/domain/service/test/telemetry.rs"
  - "crates/agent_egress/src/lib.rs"
  - "crates/agent_egress/src/outbound/actor_mcp.rs"
  - "crates/agent_egress/src/outbound/actor_mcp/test.rs"
  - "crates/agent_egress/src/test_spans.rs"
severity: internal
source: written
---

# fix(agent-egress): stop pooled MCP sessions holding call spans open

[#13149](https://github.com/macro-inc/macro/pull/13149), merged 2026-12-04.

## Symptom

A connected-app call that opened a new upstream MCP session never finished its trace. In Tempo the call's child spans showed missing parents, and `routine.connected_app_call` never appeared at all. Session code-mode exchanges through the same transport had the same gap.

## Root cause

`HttpActorMcpTransport` pools rmcp client sessions. rmcp's `serve_inner` is `#[instrument]`ed and spawns the session loop under the current span, so the loop, which lives as long as the pool keeps the session, became a child of `connected_app.mcp_connect`. A span stays open while any child is open, so `mcp_connect`, `connected_app.mcp_exchange`, `routine.connected_app_call` and the inbound `http.request` stayed open and unexported until the session was evicted, which might never happen.

## Fix

`actor_mcp.rs` runs `serve(...)` under a new root span, `connected_app.mcp_session` (`parent: None`, recording only the opaque `McpCaller`), linked by `follows_from` to `connected_app.mcp_connect`. The handshake span stays a short child of the call and closes with it.

## How it was found

Reading traces of routine connected-app calls in Tempo, where the parents of the exchange spans were missing.

## Prevention

`outbound/actor_mcp/test.rs` checks that once a call that opened a pooled session returns, the caller's span and `connected_app.mcp_connect` are closed while `connected_app.mcp_session` is an open root span; it fails on the old code. Span tests in the crate share one global recorder (`test_spans.rs`), since a thread-local subscriber can lose the callsite-interest race with parallel tests. The observability rule now says a loop that outlives its request indefinitely gets its own root span that `follows_from` the request.

## Prior art

- [#11712](https://github.com/macro-inc/macro/pull/11712) `postmortems/2026/2026-11-21-pr11712-keep-emails-out-of-spans-and-close-the-worker.md`: a worker's `#[instrument]`ed never-ending loop opened a span that never closed; the same failure, here reached through a library's instrumented spawn rather than our own.
