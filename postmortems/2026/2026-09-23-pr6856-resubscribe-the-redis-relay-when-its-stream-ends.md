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
source: backfilled
---

# fix(connection-gateway): resubscribe the redis relay when its stream ends

[#6856](https://github.com/macro-inc/macro/pull/6856), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

Prod incident 2026-09-23 14:12:10Z: the connection-gateway's redis pub/sub subscriber (`poll_messages`) exited on all three prod instances and never came back. It was a bare `tokio::spawn` whose exit was a **trace**-level log, so nothing noticed. From then on every websocket message that had to cross gateway instances was dropped — ~2/3 of all realtime with 3 instances. Live agent sessions showed "Working…" forever (the fold never received the reply/turn-end frames); a reload fixed each one because `GET /log` is durable.

Evidence (Datadog, prod): `connection_gateway.redis_publish` continued at ~500 / 10 min while `connection_gateway.redis_dispatch` went from ~1175/hour to **0** after 14:12:10.826Z; fully retained publish traces after that have no dispatch children.

## Fix

- `poll_messages` now supervises the subscription: when a run ends (stream closed by Redis) or fails (connect/subscribe error) it logs at **error** level and resubscribes after an exponential backoff (1 s → 30 s, reset once a subscription has lived a minute).
- The subscribe itself logs at info so a resubscribe is visible.
- No behaviour change on the hot path; the forwarding loop is unchanged, just moved into `subscribe_and_forward`.

## How it was found

_not recorded_

## Prevention

- `cargo check -p connection_gateway` and `cargo clippy -p connection_gateway` (SQLX_OFFLINE) pass, `cargo fmt` applied.
- Not exercised against a live Redis drop; the change is a supervisor loop around the unchanged forwarding code.

## Prior art

_not recorded_
