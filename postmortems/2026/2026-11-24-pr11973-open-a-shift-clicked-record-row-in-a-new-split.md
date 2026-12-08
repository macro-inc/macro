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
source: enriched
---

# fix(crm): open a shift-clicked record row in a new split

[#11973](https://github.com/macro-inc/macro/pull/11973), merged 2026-11-24.

## Symptom

Shift-clicking an item on a CRM record could replace the Customers split. A plain click in an unfocused information panel could replace another split.

## Root cause

The workspace declined modified clicks, and the fallback lost the Shift modifier and opened from the active split.

## Fix

The CRM `openEntity` adapter accepts `newSplit` and opens from the Customers split handle. The record item list forwards Shift so the new-split request reaches the adapter.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/navigation-adapter.test.ts` and `views/record-item-list.test.tsx` cover modifier forwarding and the originating split.

## Prior art

- [#9298](https://github.com/macro-inc/macro/pull/9298): Addressed linked item navigation within Customers.
