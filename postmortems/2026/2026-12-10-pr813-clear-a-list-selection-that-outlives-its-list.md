---
pr: 813
title: "fix(crm): clear a list selection that outlives its list"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/workspace-adapter.test.ts"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr813-clear-a-list-selection-that-outlives-its-list.md"
severity: user-facing
source: written
---

# fix(crm): clear a list selection that outlives its list

[#813](https://github.com/macro-inc/macro-internal/pull/813).

## Symptom

On a phone, an admin selected an archived person in People > Archived, left Customers for another view and pressed Back. Customers opened on Companies > Visible with the selection toolbar still showing "1 selected · Restore" for a person the list didn't show, and Restore there would have acted on that hidden record. Switching between Visible and Archived also kept a selection made in the other list.

## Root cause

The Customers list selection is the split's soup selection, created once per split, so it outlives the Customers view. The workspace view cleared it only when the active tab changed after mount: its effect remembered the tab it mounted on, so a selection carried in from an earlier visit was never compared with anything, and the Visible/Archived choice was not part of what it watched. A selection made in Customers also stayed on the split after leaving, where Search, Folders, Recent and Calls show it with their own selection toolbar.

## Fix

The workspace adapter, which owns the tab, the Visible/Archived choice and the soup, clears the selection when Customers mounts, when it closes, and whenever the tab or the Visible/Archived choice changes. The selection stays while the same list stays, such as while a record opens and closes in the workspace (record routes are children of the Customers route, so the workspace stays mounted). The view's tab-only effect is removed.

## How it was found

The dev walk of the phone create button change (#779) on 2026-12-10: Back from Channels returned to Companies with an archived person still selected.

## Prevention

`workspace-adapter.test.ts` builds two workspaces in a row on one split soup and checks that leaving Customers clears the selection and that mounting again on the same tab starts empty, and that Visible/Archived and tab changes clear while opening and closing a record keeps it.

## Prior art

- macro #13299 (`2026-12-03-pr13299-clear-the-list-selection-when-customers-moves-to.md`): the same shared selection leaked between Customers tabs; it added the tab-change clear but not mount, unmount or the Visible/Archived choice, which this fix adds.
- macro #1644 (`2026-02-24-pr1644-don-t-show-selection-mode-if-not-actively-viewing.md`): a panel-level selection kept the command menu in selection mode after leaving the list; a selection must go with the view that made it.
- macro #9903 (`2026-11-06-pr9903-stop-long-lived-holders-from-keeping-left-views.md`): split-level holders kept state from views that had been left, the general reason this selection survived.
