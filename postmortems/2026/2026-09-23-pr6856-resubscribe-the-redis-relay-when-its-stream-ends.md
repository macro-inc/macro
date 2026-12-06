---
pr: 6856
title: "fix(connection-gateway): resubscribe the redis relay when its stream ends"
date: 2026-09-23
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/src/service/redis.rs"
severity: user-facing
source: enriched
---

# fix(connection-gateway): resubscribe the redis relay when its stream ends

[#6856](https://github.com/macro-inc/macro/pull/6856), merged 2026-09-23.

## Symptom

Cross-instance realtime messages stopped reaching websocket clients. Live agent sessions could remain at Working until reloaded.

## Root cause

The Redis subscriber in `connection_gateway/src/service/redis.rs` was a one-shot task. When its stream closed, the task exited and logged at trace level without reconnecting.

## Fix

The subscriber runs under a loop that logs failures and retries with exponential backoff from one to 30 seconds. A long-lived subscription resets the backoff.

## How it was found

Production traces showed Redis publishes continuing while dispatch dropped to zero.

## Prevention

No new regression test added.

## Prior art

None found.
