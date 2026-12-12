---
pr: 1285
title: "fix(agent-harness): resend PostHog captures cut off by a closed connection"
date: 2026-12-12
area: "analytics"
crates:
  - "analytics_client"
paths:
  - "crates/clients/vendors/analytics_client/Cargo.toml"
  - "crates/clients/vendors/analytics_client/src/providers/posthog.rs"
  - "crates/clients/vendors/analytics_client/src/providers/posthog/test.rs"
  - "postmortems/2026/2026-12-12-pr1285-resend-posthog-captures-cut-off-by-a-closed-connection.md"
severity: internal
source: written
---

# fix(agent-harness): resend PostHog captures cut off by a closed connection

[#1285](https://github.com/macro-inc/macro-internal/pull/1285).

## Symptom

The agent harness logged about 260 failed PostHog captures a day, all
"error sending request" (`kind: Request`), from the PostHog provider (ERROR)
and the public MCP analytics path that calls it (WARN). Each one was a lost
analytics event.

## Root cause

PostHog's edge closes reused HTTP/2 connections with
`GoAway(too_many_data_frames, ENHANCE_YOUR_CALM)`. A capture in flight on
that connection fails before PostHog reads it, and `PostHogProvider::capture`
sent each event exactly once.

## Fix

`capture` resends an event up to twice, after 100 ms and then 200 ms, when
the request failed on its connection (connect, reset, closed). An HTTP status
from PostHog or a timeout is final. The capture span records `attempts`.
Capture still runs in the background sender, off the request path.

## How it was found

Production logs of the agent harness over 24 hours: 263 failures, all
request-level errors naming GOAWAY, none with an HTTP status.

## Prevention

Unit tests against a local fake PostHog that closes connections without
answering: one closed connection is resent and succeeds, three give up after
three requests, and a 400 is sent once.

## Prior art

None found: no earlier postmortem covers PostHog capture failures or GOAWAY
from any vendor client.
