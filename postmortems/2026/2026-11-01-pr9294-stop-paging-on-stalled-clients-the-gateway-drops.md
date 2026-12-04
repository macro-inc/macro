---
pr: 9294
title: "fix(connection-gateway): stop paging on stalled clients the gateway drops on purpose"
date: 2026-11-01
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/src/service/connection.rs"
  - "services/connection_gateway/src/service/connection/test.rs"
  - "services/connection_gateway/src/service/sender.rs"
severity: user-facing
source: backfilled
---

# fix(connection-gateway): stop paging on stalled clients the gateway drops on purpose

[#9294](https://github.com/macro-inc/macro/pull/9294), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

The production queue consumer error monitor keeps paging for connection-gateway, but nothing is failing. Almost every "error" (332 of 335 in a week) is the gateway dropping a client that stopped reading from its websocket without closing it, which is how the gateway is meant to handle that. The write to the socket blocks, the 100-message outbound queue fills over a few minutes, and the gateway drops the connection so the client reconnects. That happens a few times an hour against tens of thousands of messages, but each drop was recorded as a failed `connection_gateway.redis_dispatch` consumer span. The monitor's baseline is near zero, so a handful of drops in five minutes is enough to trigger it.

## Fix

- `send_message` returns `SendOutcome::Dropped` instead of an error when a connection won't take a message, and tags the `queue_send` span with `connection.dropped`. The warning log stays and now includes the reason ("no available capacity" or "channel closed").
- An unknown connection or a failed removal still returns an error and still marks the span as failed.
- Local sends in `sender.rs` still mark a dropped connection's receipt inactive (`active: false`), as before.

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
