---
pr: 10708
title: "fix(agents): fold programs whose saved records have not loaded"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): fold programs whose saved records have not loaded

[#10708](https://github.com/macro-inc/macro/pull/10708), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A run of code executions and the thoughts between them (write SDK code, think, write more) folded into one row only once each program's saved record loaded. Until then, which is every time a session is reopened, or for good when a record can't be read, each program counted zero steps. The run then rendered as loose **Thought** rows and empty program rows, and only folded after the records arrived.

## Fix

- A program without a loaded record counts the fold's rows from its tool receipt, along with their failures, so the run folds the same before and after its records load.
- A unit test covers programs separated by thoughts and a blank line, with no records loaded.

Follow-up to #10702.

Macro agent session: https://macro.com/app/agent/83462655-dc53-5f2c-bb2b-9d094c292956

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`

## Prior art

_not recorded_
