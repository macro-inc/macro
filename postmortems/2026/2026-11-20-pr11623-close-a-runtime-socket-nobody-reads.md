---
pr: 11623
title: "fix(agent-runtime): close a runtime socket nobody reads"
date: 2026-11-20
area: "agent-runtime"
crates:
  - "agent_harness"
  - "agent_runtime_protocol"
paths:
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_runtime_protocol/src/domain/channel.rs"
  - "crates/agent_runtime_protocol/src/outbound/websocket.rs"
  - "crates/agent_runtime_protocol/src/outbound/websocket/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-runtime): close a runtime socket nobody reads

[#11623](https://github.com/macro-inc/macro/pull/11623), merged 2026-11-20.

## Symptom

A redial could leave the old runtime websocket open, even after the connection router was evicted.

## Root cause

Bound sessions still held outbound senders, so the websocket pump stayed alive after no consumer was reading inbound frames.

## Fix

The channel forwarder stops when its reader goes away, and the websocket pump closes abandoned connections even while senders remain. Individual writes have a silence timeout.

## How it was found

_not recorded_

## Prevention

`agent_runtime_protocol/src/outbound/websocket/test.rs` and `agent_harness/src/outbound/runtime_registry/test.rs` cover closure and eviction.

## Prior art

- [#5932](https://github.com/macro-inc/macro/pull/5932): Added the runtime socket keepalive and dead connection handling.
