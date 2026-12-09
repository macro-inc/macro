---
pr: 11981
title: "fix(tasks): keep the due when picking a start time beside a no-time date"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: enriched
---

# fix(tasks): keep the due when picking a start time beside a no-time date

[#11981](https://github.com/macro-inc/macro/pull/11981), merged 2026-11-24.

## Symptom

Picking a start time could move the due date when either end had been saved without a time.

## Root cause

`pickTime` computed a duration from the stored dates even when one end used a whole-day timestamp.

## Fix

`start-due.ts` skips duration preservation for a whole-day range. The due value stays in place unless the selected start is past it.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/utils/start-due.test.ts` covers whole-day start and due values.

## Prior art

- [#11974](https://github.com/macro-inc/macro/pull/11974): handled choosing a start time after a due time.
