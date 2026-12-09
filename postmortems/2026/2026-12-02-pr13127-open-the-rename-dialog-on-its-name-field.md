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
source: enriched
---

# fix(rename): open the Rename dialog on its name field

[#13127](https://github.com/macro-inc/macro/pull/13127), merged 2026-12-02.

## Symptom

Opening Rename on desktop could focus the entity chip, whose preview covered the name field.

## Root cause

The dialog's default autofocus selected the chip before the input. Focusing the input during the opening Enter key event could submit the original name.

## Fix

`BulkEditEntityModal.tsx` focuses the dialog, then focuses and selects the name after the opening keyboard event. Touch retains its existing input focus behavior.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.focus.test.tsx` checks focus on Name and that opening with Enter does not submit.

## Prior art

None found.
