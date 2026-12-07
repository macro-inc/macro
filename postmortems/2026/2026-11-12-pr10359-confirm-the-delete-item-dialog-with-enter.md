---
pr: 10359
title: "fix(entity): confirm the delete item dialog with Enter"
date: 2026-11-12
area: "entity"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/bulk-edit/BulkDeleteDialog.keyboard.test.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkDeleteView.tsx"
  - "apps/web/src/features/entity/bulk-edit/BulkEditEntityModal.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(entity): confirm the delete item dialog with Enter

[#10359](https://github.com/macro-inc/macro/pull/10359), merged 2026-11-12.

## Symptom

Enter in the Delete item dialog could open an item rather than confirm deletion.

## Root cause

`BulkDeleteView` stopped focusing the Delete button, and the dialog's default focus went to an item preview button earlier in tab order.

## Fix

`BulkEditEntityModal` explicitly focuses the Delete button on open. `BulkDeleteView.tsx` guards the in-flight action against repeated presses.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/entity/bulk-edit/BulkDeleteDialog.keyboard.test.tsx` exercises keyboard confirmation.

## Prior art

- [#6610](https://github.com/macro-inc/macro/pull/6610): restyled the dialog and introduced the preview button that took initial focus.
