---
pr: 11992
title: "fix(tasks): forget a removed time when the task composer saves a date"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/util/taskComposerProperties.test.ts"
  - "apps/web/src/features/block-md/util/taskComposerProperties.ts"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): forget a removed time when the task composer saves a date

[#11992](https://github.com/macro-inc/macro/pull/11992), merged 2026-11-24.

## Symptom

Removing a task composer's date time could leave “12:00 AM” on the pill and save the task as a timed date.

## Root cause

A nested store update merged the new property into the previous one, preserving the omitted `hasTime` field.

## Fix

Use `setPropertyValue` in `taskComposerProperties.ts` to replace the whole property value at the store root. Removed time fields now disappear from the draft.

## How it was found

_not recorded_

## Prevention

Cover time removal in `apps/web/src/features/block-md/util/taskComposerProperties.test.ts`.

## Prior art

None found.
