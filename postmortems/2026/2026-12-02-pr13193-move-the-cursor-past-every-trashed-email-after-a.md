---
pr: 13193
title: "fix(email): move the cursor past every trashed email after a Trash of several"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
severity: user-facing
source: backfilled
---

# fix(email): move the cursor past every trashed email after a Trash of several

[#13193](https://github.com/macro-inc/macro/pull/13193), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A Trash of several emails with the cursor on the first or a middle one of them moved the list's cursor to the next row even when the Trash took that row out too, so a list without Mail's own cursor repair kept its cursor on a row that had gone, and Undo had no surviving row to return from. The cursor now moves to the first row the Trash leaves, found the way a partial delete already finds it; Mail's list, which moves its cursor off rows that leave it, behaves as before. The new unit tests on both list adapters, with the rows hidden later and at once, fail without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-delete-action.test.ts`

## Prior art

_not recorded_
