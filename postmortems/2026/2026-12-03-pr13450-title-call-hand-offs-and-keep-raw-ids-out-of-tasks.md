---
pr: 13450
title: "fix(teammate): title call hand-offs and keep raw ids out of tasks"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/brain.ts"
  - "packages/teammate/behavior/capabilities/calls/place.ts"
  - "packages/teammate/behavior/capabilities/calls/test/brain.test.ts"
  - "packages/teammate/behavior/capabilities/calls/test/session.test.ts"
  - "packages/teammate/behavior/capabilities/later/index.ts"
  - "packages/teammate/behavior/capabilities/later/task-text.ts"
  - "packages/teammate/behavior/capabilities/later/test/task-text.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): title call hand-offs and keep raw ids out of tasks

[#13450](https://github.com/macro-inc/macro/pull/13450), merged 2026-12-03.

## Symptom

Tasks created from call hand-offs could have truncated titles and show raw participant identifiers.

## Root cause

The call brain exposed raw speaker IDs, and the hand-off path derived the title from the first six words of its text.

## Fix

`calls/brain.ts` requires an explicit non-empty title and presents speakers as mentions. The shared `later/task-text.ts` helpers format task titles and bodies without exposing raw identifiers.

## How it was found

_not recorded_

## Prevention

`packages/teammate/behavior/capabilities/calls/test/brain.test.ts` and `session.test.ts` cover call hand-offs, and `packages/teammate/behavior/capabilities/later/test/task-text.test.ts` covers task text.

## Prior art

None found.
