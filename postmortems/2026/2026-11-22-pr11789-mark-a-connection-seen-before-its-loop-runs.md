---
pr: 11789
title: "fix(connection_gateway): mark a connection seen before its loop runs"
date: 2026-11-22
area: "connection_gateway"
crates:
  - "connection_gateway"
  - "email_e2e"
paths:
  - "crates/email_e2e/tests/focus.rs"
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/src/api/connection.rs"
  - "services/connection_gateway/src/main.rs"
  - "services/connection_gateway/src/service/seen.rs"
  - "services/connection_gateway/src/service/seen/test.rs"
severity: user-facing
source: backfilled
---

# fix(connection_gateway): mark a connection seen before its loop runs

[#11789](https://github.com/macro-inc/macro/pull/11789), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Review follow-ups to https://github.com/macro-inc/macro/pull/11660, which added seen times to `connection_gateway` and an away-owner scenario to the Focus end-to-end tests:

- A connection's first seen mark ran on the first poll of the marking future inside the connection's `select!`. A socket whose stream or sender ended on that first poll could end the `select!` before the mark, so a short connection was never seen.
- The comment after `axum::serve` said the gathered seen times are written before exiting. `serve` has no graceful shutdown, so that code runs only when serving fails.
- The away-owner scenario took its log mark after `opens_macro()` returned, so a backfill pass that finished in between would not be counted and the test would time out waiting for it.

## Fix

- `SeenRecorder::mark_while_open` (`services/connection_gateway/src/service/seen.rs`) marks the user when it is called and returns the future that marks them again every hour. `handle_websocket_connection` calls it before the `select!`. The new test `a_connection_that_closes_at_once_is_still_seen` drops that future without polling it and expects a write. The hourly interval now starts from that mark rather than from the future's first poll (`the_hourly_mark_counts_from_the_open_mark_not_the_first_poll`). A connection that fails to register in DynamoDB returns before the mark and is not counted, as before; the gateway's `AGENTS.md` says so.
- `main.rs`: the comment now says the drain after `serve` runs only when serving fails, and that a stopped instance loses at most one 30 s round of marks, which its clients' reconnects make again. The gateway's `AGENTS.md` says the same. Graceful shutdown is left out: it changes how the gateway stops for a gain of one round of marks.
- `crates/email_e2e/tests/focus.rs`: the away scenario takes its log mark before `opens_macro()`. No pass covered the inbox while the owner was away (the test asserts that just before), so every pass counted from the mark is after the return.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/focus.rs`

## Prior art

_not recorded_
