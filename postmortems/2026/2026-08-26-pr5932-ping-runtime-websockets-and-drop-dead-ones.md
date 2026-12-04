---
pr: 5932
title: "fix(agent_runtime_protocol): ping runtime websockets and drop dead ones"
date: 2026-08-26
area: "agent_runtime_protocol"
crates:
  - "agent_harness"
  - "agent_runtime_protocol"
  - "agent_session"
paths:
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_runtime_protocol/Cargo.toml"
  - "crates/agent_runtime_protocol/src/outbound/websocket.rs"
  - "crates/agent_runtime_protocol/src/outbound/websocket/test.rs"
  - "crates/agent_session/src/domain/connection.rs"
severity: user-facing
source: backfilled
---

# fix(agent_runtime_protocol): ping runtime websockets and drop dead ones

[#5932](https://github.com/macro-inc/macro/pull/5932), merged 2026-08-26.

## Symptom

_not recorded_

## Root cause

A runtime websocket had no liveness check in either direction, and both ends could believe a dead socket was live indefinitely.

Reproduced end to end against dev with a self-hosted daemon (`macrod` + claude-agent-acp):

- A session works, then goes idle. ~65s later the ALB drops the socket.
- The gateway keeps its half and writes `session/resume` into it. The write "succeeds" in ~20ms; nothing ever arrives at the daemon. 30s later the handshake times out, the actor is stopped, and `POST /agent-sessions/{id}/control` returns 500.
- The daemon keeps `Runtime.live` set, because `bridge()` only ends when *it* writes and fails. So `ensure_connected` short-circuits and it never redials.
- Every later attempt binds onto the same closed connection and fails in tens of milliseconds with "the connection is closed".

Net effect: a session died about a minute after its last message and only a daemon restart recovered it. Because the daemon notices death only when it writes, mentions alternated fail/succeed — the failing one is what finally tore the bridge down so the next one could dial.

Worth stating what this is *not*: the ACP layer was healthy throughout. A fresh claude-agent-acp resumed the affected session in 1.04s, and `session/load` in 0.01s. Nothing here needed a resume→load fallback.

## Fix

**Pings + a silence deadline in the shared frame pump** (`agent_runtime_protocol::outbound::websocket`). `run_pump` backs both the axum server side and the dialed client side, so one change covers the gateway and every daemon. Each peer pings every 2s and closes a socket that has had no inbound frame for 6s (three missed pings; a pong counts, which is the point).

Symmetric by design: keepalive needs only one side, since any frame resets an idle proxy's timer, but *detection* is per-endpoint — the gateway must notice a daemon that vanished and the daemon must notice a gateway that did. Pinging from both ends also means neither depends on the other being new enough to ping, which matters for daemons already deployed.

The daemon side needs nothing further: the pump ending closes the channel `run_runtime` reads, which ends the bridge, and `serve` already clears the claim.

**The registry unlists closed connections** (`RuntimeRegistry`). A connection now signals when its transport ends, and the registry drops the entry — guarded on identity, so a redial that already displaced it keeps the live socket. Without this, `bind` hands out a corpse and the session fails its handshake writing into nothing.

## How it was found

_not recorded_

## Prevention

- Idle pump pings rather than sitting silent; a peer that stops answering gets closed (paused clock, so no 6s waits — this is also why the deadline uses tokio's `Instant`).
- A closed connection is unlisted and cannot be bound onto.
- A redial's connection survives the eviction of the one it displaced.

`cargo test` green for `agent_runtime_protocol` (34), `agent_session` (105), `agent_harness` (87), `coding_agent_worker` (19). `cargo fmt` + clippy clean.

## Prior art

_not recorded_
