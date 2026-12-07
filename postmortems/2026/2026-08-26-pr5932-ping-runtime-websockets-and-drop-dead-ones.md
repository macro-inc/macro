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
source: enriched
---

# fix(agent_runtime_protocol): ping runtime websockets and drop dead ones

[#5932](https://github.com/macro-inc/macro/pull/5932), merged 2026-08-26.

## Symptom

After an idle runtime connection was dropped, resuming the agent session timed out and the control endpoint returned 500.

## Root cause

The runtime WebSocket lacked liveness detection. The gateway could keep a dead connection registered, and the daemon could still treat its side as live.

## Fix

The runtime protocol adds ping-based liveness checks and closes silent sockets. `runtime_registry.rs` watches listed connections and evicts them after closure.

## How it was found

The failure was reproduced in development by leaving a self-hosted runtime idle and then resuming the session.

## Prevention

`crates/agent_harness/src/outbound/runtime_registry/test.rs` covers eviction of closed connections. `crates/agent_runtime_protocol/src/outbound/websocket/test.rs` covers WebSocket liveness behavior.

## Prior art

None found.
