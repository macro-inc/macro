---
pr: 13077
title: "fix(email): give the list the keyboard back after Undo of a Trash"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: backfilled
---

# fix(email): give the list the keyboard back after Undo of a Trash

[#13077](https://github.com/macro-inc/macro/pull/13077), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pressing Undo in Mail's "Moved to Trash" notice took focus out of the list and left it on the page body, so j/k and # did nothing until the list was clicked. A click on Undo now leaves the keyboard where it was (the notice action's `keepFocus`, as Mark done's Undo has), and Undo gives the list the keyboard back at once and, once the row it was on before the Trash is listed again, focuses that row, unless the list or the keyboard was moved on meanwhile. Desktop click and Enter, the only row and phone (no focus ring) were checked in a browser, and the new unit tests and the extended e2e test fail without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-delete-action.test.ts`
- `apps/web/tests/email-e2e/organise-state.spec.ts`

## Prior art

_not recorded_
