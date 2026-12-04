---
pr: 8314
title: "fix(crm): keep split controls out of the narrow CRM navigation menu"
date: 2026-10-19
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/crm-sidebar.test.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): keep split controls out of the narrow CRM navigation menu

[#8314](https://github.com/macro-inc/macro/pull/8314), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

At narrow split widths the CRM sidebar opens as a menu under the split header, but it still carried the docked sidebar's split Close and Collapse buttons, so Close sat inside the menu and Collapse only dismissed it. The menu now renders the sidebar without either control and the split's Close stays beside the menu trigger in the header, as in other splits; the docked sidebar is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/components/crm-sidebar.test.tsx`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
