---
pr: 6659
title: "fix(web): use the batched agent_session_log event shape in the turn-state test"
date: 2026-09-19
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
severity: internal
source: enriched
---

# fix(web): use the batched agent_session_log event shape in the turn-state test

[#6659](https://github.com/macro-inc/macro/pull/6659), merged 2026-09-19.

## Symptom

The main branch web type-check failed on a call to `AgentSession.ingest` in a test.

## Root cause

The fixture in `AgentSession.test.ts` spread a single log row into the event even though `AgentSessionLogEvent` now required a batch in `entries`.

## Fix

Wrap `row(2)` in the event's `entries` array. The test now exercises ingestion with the new event shape.

## How it was found

The two changes merged without a textual conflict, and the TypeScript check failed at the ingest call.

## Prevention

`apps/web/src/lib/core/agent-session/AgentSession.test.ts` now sends a batched log event in the existing test.

## Prior art

- [#6633](https://github.com/macro-inc/macro/pull/6633): Added the original test call.
- [#6655](https://github.com/macro-inc/macro/pull/6655): Changed the log event to carry batched entries.
