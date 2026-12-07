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
source: enriched
---

# fix(macrod): wait for the event stream's headers past the service's keep-alive

[#12907](https://github.com/macro-inc/macro/pull/12907), merged 2026-12-01.

## Symptom

A quiet macrod event stream could repeatedly time out before opening, leaving mentions unable to start sessions.

## Root cause

The gateway could hold response headers until the first body bytes. The ten-second `ANSWER_TIMEOUT` expired before the service's twenty-second keep-alive.

## Fix

Give stream startup its own 45-second deadline in `coding_agent_worker/src/outbound/stream.rs`. Keep the shorter lookup deadline and distinguish stream startup from later stall detection.

## How it was found

User reports and production spans recorded repeated `StreamStartTimeout` failures.

## Prevention

`coding_agent_worker/src/outbound/stream/test.rs` covers delayed headers and a connection that never starts.

## Prior art

- [#11549](https://github.com/macro-inc/macro/pull/11549): Applied the original ten-second startup deadline.
