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
source: backfilled
---

# fix(tasks): forget a removed time when the task composer saves a date

[#11992](https://github.com/macro-inc/macro/pull/11992), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The task composer stored property edits with a store set by path, which merges the new value into the old one: after Add time and then Remove time (or Clear) on a date pill, the draft kept `hasTime: true` with the new midnight value, so the pill read "12:00 AM" and the created task saved the date at 12:00 AM with a time. The composer's save handler and its custom property editor now replace the property's whole value (`setPropertyValue`, a set at the store's root), as the other composer writers (the customer/contact pill, drafts restore, templates) already do. A side effect: with the plain date picker (start dates off, or a custom date property), picking a new day no longer keeps a time that came from a template or a restored draft, which is how a saved task already behaves. The project composer keeps its drafts in a map it replaces and never had the problem.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/util/taskComposerProperties.test.ts`

## Prior art

_not recorded_
