---
pr: 13127
title: "fix(rename): open the Rename dialog on its name field"
date: 2026-12-02
area: "rename"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.focus.test.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.tsx"
severity: user-facing
source: backfilled
---

# fix(rename): open the Rename dialog on its name field

[#13127](https://github.com/macro-inc/macro/pull/13127), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Rename dialog lists the item's chip before its name field, so the dialog's default autofocus put the keyboard on the chip, whose preview card then opened over the field about to be edited. On desktop, Rename now focuses the dialog and, once the keystroke that opened it has finished (a menu item chosen with Enter opens it mid-keydown, and a field focused then would save the name unchanged), its name field with the name selected, as other Rename dialogs open; the Delete view in the same dialog already skips the chips the same way. Touch keeps the field focus its opening tap already gives it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.focus.test.tsx`

## Prior art

_not recorded_
