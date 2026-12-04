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
source: backfilled
---

# fix(web): use the batched agent_session_log event shape in the turn-state test

[#6659](https://github.com/macro-inc/macro/pull/6659), merged 2026-09-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

One-line fix for main's red Typecheck.

#6633 (`fb84e63c5e`) added `AgentSession.ingest({ agentSessionId, ...row(2) })` in `AgentSession.test.ts` while #6655 changed `AgentSessionLogEvent` to carry `entries: [...]`. They merged without a textual conflict, so `tsc` fails on main at line 391.

Verified: `vitest` agent-session 23 passed, `tsc --noEmit` 0 errors.

Unblocks #6658, which has no web changes and fails only on this.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/agent-session/AgentSession.test.ts`

## Prior art

_not recorded_
