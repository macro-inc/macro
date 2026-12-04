---
pr: 11989
title: "fix(crm): bring up the split already showing a clicked file"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): bring up the split already showing a clicked file

[#11989](https://github.com/macro-inc/macro/pull/11989), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a file in a record's Files tab that another split already shows left Customers active whenever that other split was the active one: the router brings up the split holding the file, but activating an already-active split changes nothing, so the split focus tracker handed activation back to Customers, where the click had moved focus. `openItem` now activates the Customers split before it navigates, the same activate-before-replace `openWithSplit` uses (#9114), so the router's hand-off is the last activation and the file's split stays active whichever split was active before; `createCrmRoute` takes the pane's `captureEntryState` and `activate` together.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/route-adapter.test.tsx`

## Prior art

_not recorded_
