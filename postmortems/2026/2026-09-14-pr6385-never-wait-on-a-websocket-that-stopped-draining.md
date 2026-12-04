---
pr: 6385
title: "fix(connection_gateway): never wait on a websocket that stopped draining"
date: 2026-09-14
area: "connection_gateway"
crates:
  - "connection_gateway"
  - "connection_gateway_client"
paths:
  - "crates/connection_gateway_client/src/client.rs"
  - "services/connection_gateway/src/service/connection.rs"
  - "services/connection_gateway/src/service/connection/test.rs"
  - "services/connection_gateway/src/service/sender.rs"
severity: user-facing
source: backfilled
---

# fix(connection_gateway): never wait on a websocket that stopped draining

[#6385](https://github.com/macro-inc/macro/pull/6385), merged 2026-09-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A websocket consumer that stops reading fills its 100-slot outbound queue, and `send_message` then waited on `Sender::send` with no bound. That wait is not ours to take — every publisher shares that queue, so one wedged browser tab holds up whoever is sending to it.

Prod, last 30 days: **12 connections** saturated their queue (depth 100/100), blocking publishers for a **median of 13 minutes** and a **maximum of 57**. Affected message types include `agent_session_log`, `stream`, `refresh_email` and `notification_status_updated` — this is not specific to one feature.

The 1s `SLOW_WEBSOCKET_OPERATION_THRESHOLD` warning added in #5982 was diagnostic only: it logs and then re-awaits the same send, unbounded.

## How it was found

_not recorded_

## Prevention

- `cargo test -p connection_gateway --lib` — 14/14 pass. A connection with capacity still takes the message; a saturated one is refused with **zero elapsed time** (asserted under `start_paused`) and dropped.
- `cargo fmt --all -- --check`, `cargo clippy` on both packages, `cargo x deps --check`, `cargo x kafka-topics --check` — clean.
- Tests needed `SQLX_OFFLINE=true` to compile a dependency (the devshell's `DATABASE_URL` points at a dead port); these tests use a stub repo and touch no database.
- Not exercised against a live stalled socket — covered by unit tests, not a browser repro. The fan-out change in particular has no direct test.

## Prior art

_not recorded_
