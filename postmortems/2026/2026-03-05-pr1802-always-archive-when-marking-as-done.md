---
pr: 1802
title: "fix(email): Always archive when marking as done"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/app/component/next-soup/utils.ts"
severity: user-facing
source: enriched
---

# fix(email): Always archive when marking as done

[#1802](https://github.com/macro-inc/macro/pull/1802), merged 2026-03-05.

## Symptom

In the All view, marking an already-done email as done could move it back to undone.

## Root cause

`makeMarkDoneAction` passed the entity's existing done state to `archiveEmail`, which inverted it before calling `flagArchived`.

## Fix

`make-mark-done-action.ts` passes an explicit `archive: true`. `archiveEmail` in `next-soup/utils.ts` forwards that value unchanged, making repeated Mark Done actions idempotent for email.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
