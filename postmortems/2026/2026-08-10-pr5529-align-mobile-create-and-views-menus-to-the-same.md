---
pr: 5529
title: "fix: align mobile create and views menus to the same order"
date: 2026-08-10
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDock.tsx"
severity: user-facing
source: enriched
---

# fix: align mobile create and views menus to the same order

[#5529](https://github.com/macro-inc/macro/pull/5529), merged 2026-08-10.

## Symptom

The mobile Create and Views menus had inconsistent ordering. Create showed Message and Channel entries that ran the same action.

## Root cause

Mobile `CreateMenu` reversed the full creatable block list, which included two entries with the same channel block name.

## Fix

Define the mobile create order in `MobileDock.tsx` and resolve only the first entry for each block type. Reorder the Views menu to match the bottom-first layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
