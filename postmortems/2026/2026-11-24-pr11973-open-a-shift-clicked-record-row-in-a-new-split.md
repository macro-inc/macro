---
pr: 11973
title: "fix(crm): open a shift-clicked record row in a new split"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/navigation-adapter.test.ts"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/views/record-item-list.test.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): open a shift-clicked record row in a new split

[#11973](https://github.com/macro-inc/macro/pull/11973), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Shift-click on a row in a record's Files, Emails or Calls list, or in its information panel, replaced the Customers pane with the item's own view: the workspace declines modified clicks, and the fallback opened the row without the modifier, from whichever split happened to be active. CRM navigation's `openEntity` now takes `{ newSplit }` and opens the row from the Customers split's own handle, and the record list sends the click's Shift key, as Tasks rows and the contact and company links already do; passing the handle also keeps a plain click on an information-panel row (which never takes focus) from replacing a different, previously active split.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/navigation-adapter.test.ts`
- `apps/web/src/features/crm/views/record-item-list.test.tsx`

## Prior art

_not recorded_
