---
pr: 13455
title: "fix(teammate): leave a call as soon as the last person does"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/DESIGN.md"
  - "packages/teammate/behavior/capabilities/calls/capabilities/voice.ts"
  - "packages/teammate/behavior/capabilities/calls/join.ts"
  - "packages/teammate/behavior/capabilities/calls/test/join.test.ts"
severity: user-facing
source: backfilled
---

# fix(teammate): leave a call as soon as the last person does

[#13455](https://github.com/macro-inc/macro/pull/13455), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A teammate stayed on a call for 30 s after everyone else had left, with no setting to change it, so people saw it sitting alone in the call.

## Fix

- `aloneMs` drops from 30 s to 1.5 s: long enough for a reconnect blip, and otherwise the agent leaves right away. The alone check runs every 250 ms instead of every second.
- A new join test drives it end to end: a human joins and leaves, and the join ends with `everyone left` and gives its seat back.
- `DESIGN.md` and the `joinCall` docs are updated to match.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/teammate/behavior/capabilities/calls/test/join.test.ts`

## Prior art

_not recorded_
