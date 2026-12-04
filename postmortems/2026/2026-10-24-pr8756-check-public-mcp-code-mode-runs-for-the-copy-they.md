---
pr: 8756
title: "fix(calendar): check public MCP code-mode runs for the copy they change"
date: 2026-10-24
area: "calendar"
crates:
  - "calendar_events"
  - "code_execution"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): check public MCP code-mode runs for the copy they change

[#8756](https://github.com/macro-inc/macro/pull/8756), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8754 made the calendar update, invite-guests and delete routes ask an agent run to name the copy's `inbox` when the meeting is on several of the user's inboxes. It recognized agent runs by the token's `agent_id`, which only in-app code mode mints. Public MCP clients in code mode run the same SDK under a plain user token (`UserRunCredentials`), so a Claude or Cursor client could still delete the organizer's copy of a meeting, cancelling it for everyone, without being asked which copy was meant.

## Fix

- The code-mode bootstrap (`crates/code_execution/src/outbound/deno/bootstrap.mjs`) sets `x-macro-code-execution: 1` on every authenticated SDK request, next to the trace headers it already adds. It is set for every code-mode program, in agent sessions and over public MCP alike.
- The three calendar routes count a request as an agent run when it carries that header or its token carries `agent_id`. Everything else about the check is unchanged: a request naming `inbox` is still checked whoever sends it, and the web, which sends neither, is not checked.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
