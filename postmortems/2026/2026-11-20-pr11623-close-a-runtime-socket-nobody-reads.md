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
source: backfilled
---

# fix(agent-runtime): close a runtime socket nobody reads

[#11623](https://github.com/macro-inc/macro/pull/11623), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

When a harness redials the same replica, the registry evicts the old runtime connection. Evicting aborted the connection's router but left the socket open while any bound session still held its sender. The server pump kept pinging and answering pings, so macrod's 6 s silence timer never fired and macrod kept reporting itself connected for minutes after the server had recorded the close. Separately, a socket write blocked on a dead path stalled the pump's reads and silence check until TCP gave up.

## Fix

- The runtime WebSocket pump closes the socket once nothing reads it any more, however many senders are still held. A caller that drops its whole channel (macrod's bridge ending) has no senders left, so its queue drains fully, however long the writes take, before the close. Only a socket whose sender is still held (an evicted connection a session still holds) closes after a one-ping-interval grace.
- The channel's inbound forwarder exits as soon as its caller stops reading, so evicting a connection reaches the pump at once and the runtime sees a Close frame and redials.
- Every socket write is bounded by the silence timeout; a write that does not complete in that time ends the pump.
- Tests: an unread socket closes while its sender is held; a redial closes the displaced socket while a session still holds it; a write that never completes ends the pump; frames queued just before the channel is dropped all reach the peer, including when each write is slow.



Behavior to expect: two runtimes dialing with one harness credential used to leave the displaced one connected but unserved. Now the displaced one sees its socket close and redials, displacing the other, bounded by the gateway's dial budget, so such harnesses log "a redialed runtime replaced this harness's connection" repeatedly. A single frame that takes longer than the 6 s silence timeout to write now ends the connection.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
