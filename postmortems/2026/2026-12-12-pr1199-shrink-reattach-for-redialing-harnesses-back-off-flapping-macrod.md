---
pr: 1199
title: "fix(agent-harness): shrink reattach for redialing harnesses, back off flapping macrod"
date: 2026-12-12
area: "agent-harness"
crates:
  - "agent_harness_core"
  - "agent_harness_inbound"
  - "agent_runtime_protocol_outbound"
  - "macrod_cli"
paths:
  - "crates/ai/sessions/agent_harness/core/src/service.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/reattach.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/test/reattach.rs"
  - "crates/ai/sessions/agent_harness/inbound/src/runtime_gateway.rs"
  - "crates/ai/sessions/agent_runtime_protocol/outbound/src/websocket.rs"
  - "crates/ai/macrod/cli/src/runtime.rs"
  - "crates/ai/macrod/cli/src/runtime/test.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
severity: user-facing
source: written
---

# fix(agent-harness): shrink reattach for redialing harnesses, back off flapping macrod

[#1199](https://github.com/macro-inc/macro-internal/pull/1199).

## Symptom

A third-party agent served by macrod answered mentions with no session and
"Session disconnected". One harness logged 1,007 restore failures in a day and
dialed 139 times in 3 hours.

## Root cause

Every dial restored up to 50 sessions at once. During that burst the runtime
socket went 6 s without an inbound frame and the gateway closed it. The
connections lasted 70-100 s, past macrod's 60 s `HEALTHY_CONNECTION` (#1178),
so macrod redialed at once into another 50-session burst. The silence warning
carried no harness id, because the socket pump was spawned outside any span.

## Fix

The reattach service remembers each harness's dials on the replica for 5
minutes: a second dial restores 10 sessions eagerly, later ones 2 (work in
flight is still always restored; the rest bind on next use). macrod backs off
once three connections end within 10 minutes, whatever their length, until one
outlives 10 minutes. The server's socket pump runs in an
`agent.runtime.socket` span carrying the harness id.

## How it was found

The bug report, then the restore-failure and dial counts for the harness, read
against the reattach cap, the ping silence timeout and macrod's healthy
threshold in code.

## Prevention

Tests in `crates/ai/sessions/agent_harness/core/src/service/test/reattach.rs`
(three dials shrink the eager restore; the cap recovers a window later) and
`crates/ai/macrod/cli/src/runtime/test.rs` (three 80 s connections back off; a
15-minute one resets). The macrod half reaches users only with the next
desktop/macrod release.

## Prior art

- #1178: counted a connection healthy only after 60 s; 70-100 s flaps passed it.
- #10224: bound and back off runtime reattach (per dial, not per harness).
- #10237: rate limit runtime dials per harness (6 per minute; slower loops pass).
