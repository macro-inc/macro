---
pr: 12907
title: "fix(macrod): wait for the event stream's headers past the service's keep-alive"
date: 2026-12-01
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/outbound/stream.rs"
  - "crates/coding_agent_worker/src/outbound/stream/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): wait for the event stream's headers past the service's keep-alive

[#12907](https://github.com/macro-inc/macro/pull/12907), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Since v2026.11.23.0 (#11549), macrod gives the trigger event stream's response headers `ANSWER_TIMEOUT` (10 s). Behind the gateway, a quiet stream's headers can arrive only with its first body bytes: the next heartbeat, or the first `: keep-alive` comment, sent 20 s after open. When the service's heartbeats are paused, every connect fails with `StreamStartTimeout` ("the service did not start answering the event stream in time"), restarts included. While the stream is down, @mentions never become sessions, and its replay window is only 120 s.

Customers on v2026.11.30.x report exactly this. Prod spans for Nov 26 – Dec 1 show 66 stream opens abandoned at about 10 s, across about 40 customers.

This fix ships in macrod, which auto-updates, so it unblocks them without an early service deploy. The service-side fix (an opening SSE comment) is a separate PR for the next regular deploy.

## Fix

- `src/outbound/stream.rs`: the event stream's response head gets its own `STREAM_START_TIMEOUT` (45 s), documented as having to stay above the service's 20 s keep-alive interval. Lookups keep `ANSWER_TIMEOUT` (10 s).
- Test: a server that holds the stream's headers for 20 s, as the gateway does until the first keep-alive. `connect` now opens the stream; before, it failed at 10 s.
- **Keep-alives still don't reset the stall deadline.** Decision: they come from a timer in the service's HTTP layer, so they say nothing about the event source. A replica whose consumer stopped would otherwise hold macrod forever on a stream that never delivers. The stall reconnect resumes from the cursor and loses nothing.
- `AGENTS.md` updated.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
