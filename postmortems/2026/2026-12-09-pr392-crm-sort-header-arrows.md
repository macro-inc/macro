---
pr: 392
title: "fix(crm): align Companies and People sort header arrows with the Sort menu"
date: 2026-12-09
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/views/list-sort-header.tsx"
severity: user-facing
source: written
---

# fix(crm): align Companies and People sort header arrows with the Sort menu

[#392](https://github.com/macro-inc/macro-internal/pull/392).

## Symptom

On CRM Companies and People lists, sorting by name showed opposing arrows in the column header and the Sort menu: sorting Z to A showed an up arrow on the Customer or Person column header while the Sort menu marked Z to A with a down-arrow icon and A to Z with an up-arrow icon.

## Root cause

`CrmSortHeader` (`apps/web/src/features/crm/views/list-sort-header.tsx`) rotated `ArrowDownIcon` whenever `reversed()` was true instead of reflecting the sort's actual direction (`asc` vs `desc`). Because `name` starts ascending (A to Z) while `updated_at` starts descending (newest first), the header showed a down arrow for A to Z and an up arrow for Z to A, inverting Macro's ascending-up / descending-down convention used by Drive (`drive-redesign-list.tsx`, `drive-redesign-header.tsx`), Database tables (`database-column-header.tsx`), Spreadsheets (`TableColumnMenu.tsx`, `SpreadsheetActionMenus.tsx`), and the CRM Sort menu (`sort-options.tsx`).

## Fix

Compute `ascending = (props.sortId === 'name') !== reversed()` in `CrmSortHeader` and apply `rotate-180` when `ascending()` is true, so the column header arrow points up for ascending order (A to Z, oldest interaction first) and down for descending order (Z to A, newest interaction first) in both active and inactive hover/focus states.

## How it was found

Caught during visual verification of desktop and narrow-pane Companies/People Sort menu screenshots after the Sort menu was added to the header.

## Prevention

Extended `apps/web/tests/functional/crm-list-sort.spec.ts` to assert computed arrow rotation on active and inactive Customer, Person, Last Interaction, and Last contacted column headers alongside the Sort menu and phone Filters drawer icons across Companies, People, and reload.

## Prior art

- `postmortems/2026/2026-05-14-pr3266-add-single-click-header-logic.md` (#3266) — introduced `reversed` flag and `rotate-180` on `ArrowDownIcon` in `TaskListHeader.tsx`, which `CrmSortHeader` later copied in #12535.
- `postmortems/2026/2026-12-09-pr274-preserve-list-sort-direction-and-add-crm-sort-menu.md` (macro-internal#274) — exposed `SoupViewContextSort` next to CRM column headers, surfacing the opposing arrow directions.
