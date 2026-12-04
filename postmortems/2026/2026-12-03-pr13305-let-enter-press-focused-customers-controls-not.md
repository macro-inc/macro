---
pr: 13305
title: "fix(crm): let Enter press focused Customers controls, not open the row"
date: 2026-12-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/member-access/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/member-access/soup-list-keys.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/components/crm-create-menu.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/components/pipeline-sidebar.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/crm-merge.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): let Enter press focused Customers controls, not open the row

[#13305](https://github.com/macro-inc/macro/pull/13305), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the Customers lists, Enter on a keyboard-focused control opened the list's highlighted row instead of pressing the control. That covered the selection toolbar's Merge, a sidebar view or section, New, Import, Export, Settings, the header's Views, Display and Visibility menus, Edit list, Close settings, Retry and the email opt-in banner. The Soup list registers Enter on the whole split and steps aside only for a button marked `data-owns-enter`, so CRM's own controls there now carry that marker, as the Companies and People column headers already do. A sidebar view picked with the mouse then focuses the list again, as a header does, so Enter after a click still opens the highlighted row.

The member-access fixture gains a `?keys` mode that runs the real Soup list keys over the real Customers workspace, with a company highlighted and the toolbar's Merge for the selection. A new test presses Enter on those controls and checks that each does what a click does. It also checks that after a sidebar view is clicked, Enter opens the row.

Left out: controls from shared components in the same split still answer Enter with the highlighted row. These are the sidebar's show/hide toggle, the header search, Filter, Sort and Group, the connector import card, and the selection toolbar's Actions and Clear. Mail and the other Soup lists behave the same way. The fix for those is a change to the Soup Enter hotkey itself, tracked as MACRO-7424.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/member-access/fixture.tsx`
- `apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/member-access/soup-list-keys.tsx`
- `apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx`

## Prior art

_not recorded_
