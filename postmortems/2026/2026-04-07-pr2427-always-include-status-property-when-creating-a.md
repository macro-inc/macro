---
pr: 2427
title: "fix: always include status property when creating a task"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/create.ts"
severity: user-facing
source: enriched
---

# fix: always include status property when creating a task

[#2427](https://github.com/macro-inc/macro/pull/2427), merged 2026-04-07.

## Symptom

A newly created task could have no status when the caller supplied none.

## Root cause

In `core/util/create.ts`, `createTask` forwarded the caller's property values without filling in a status.

## Fix

Check for `SYSTEM_PROPERTY_IDS.STATUS` in the supplied values. Add the Not Started option when the status is absent and preserve existing properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
