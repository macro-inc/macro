---
pr: 13153
title: "fix(teammate): a new agent always says hello in its owner's DM"
date: 2026-12-02
area: "teammate"
crates:
  - "teammate"
paths:
  - "docs/design/agent-teammates.md"
  - "packages/teammate/PROMPTS.md"
  - "packages/teammate/behavior/capabilities/heartbeat/schedules.ts"
  - "packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback-named.md"
  - "packages/teammate/behavior/capabilities/identity/introduce-fallback.md"
  - "packages/teammate/behavior/capabilities/identity/prompt.ts"
  - "packages/teammate/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/teammate/behavior/events/handlers/heartbeat.ts"
  - "packages/teammate/behavior/events/handlers/identity.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): a new agent always says hello in its owner's DM

[#13153](https://github.com/macro-inc/macro/pull/13153), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

A new teammate's first wake is meant to DM its owner hello. It could end "done" without posting anything, and because the introduction is a one-shot schedule that never fires twice, the owner never got a hello.

## Fix

- The introduction's schedule now says its wake owes the owner a DM (`owesOwnerDm` in the schedule's data: the fallback line, 3 tries, and the current try).
- The scheduled-wake handler reads the wake's own send receipts. The wake is done only when one is a post in the owner's DM. Otherwise the next try fires a minute later, and after the last try the owner gets a fixed hello (`introduce-fallback.md`) sent with no model.
- The next try is set before each wake runs, for after any wake could have ended. A restart mid-wake, or a failed Macro call in the check after it, still leaves a try. A fallback that can't be sent re-arms itself.
- Spans: `agent.scheduled_wake` keeps the wake's own outcome and adds `agent.schedule.owner_dm` (`posted` or `none`) and `agent.schedule.attempt`. A failed check or fallback send fails the span with its category (`owner_dm_check`, `owner_fallback_send`). The fallback has its own `agent.schedule.owner_fallback` span.
- Docs: the first-wake row in `PROMPTS.md` and the boot step in `docs/design/agent-teammates.md`.

Only a DM the first wake itself sends counts. If the owner is answered some other way during that wake, for example by a reply run, the owner can get a second hello.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/heartbeat/test/handlers.test.ts`
- `packages/teammate/behavior/capabilities/identity/test/identity.test.ts`

## Prior art

_not recorded_
