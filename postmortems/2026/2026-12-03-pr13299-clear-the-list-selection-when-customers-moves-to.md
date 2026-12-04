---
pr: 13299
title: "fix(crm): clear the list selection when Customers moves to another list"
date: 2026-12-03
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/browser-test/member-access/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): clear the list selection when Customers moves to another list

[#13299](https://github.com/macro-inc/macro/pull/13299), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Companies, People and the other Customers lists share one list selection, so companies selected in Companies stayed selected after moving to People, and their selection toolbar (with Merge for those companies) stayed over the People list. The Customers workspace now clears the selection whenever its tab changes, as Mail, Tasks and Home already do when theirs does; reselecting the tab you're on keeps it. The member-access browser fixture gains a selection so its suite covers this on desktop and phone, and the customer docs and agent guide say a selection belongs to its list.

Left out: the shared soup view itself doesn't clear a selection on a tab change, so this stays in the Customers workspace rather than changing every soup-based view.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/member-access/fixture.tsx`
- `apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx`

## Prior art

_not recorded_
