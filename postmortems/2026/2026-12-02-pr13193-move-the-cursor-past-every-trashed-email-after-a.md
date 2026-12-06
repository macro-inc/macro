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
source: enriched
---

# fix(email): move the cursor past every trashed email after a Trash of several

[#13193](https://github.com/macro-inc/macro/pull/13193), merged 2026-12-02.

## Symptom

Trashing several emails could leave the selection cursor on another row that was also being removed.

## Root cause

`makeDeleteAction` accepted the immediate next row when the operation was fully successful, even if additional rows were marked for removal.

## Fix

Use the existing surviving-row search whenever there are additional removed rows. Keep direct next-row selection only when no other row will disappear.

## How it was found

_not recorded_

## Prevention

`next-soup/actions/make-delete-action.test.ts` covers both list adapters with immediate and deferred row removal.

## Prior art

- [#13026](https://github.com/macro-inc/macro/pull/13026): Addressed optimistic Trash undo in the same flow.
