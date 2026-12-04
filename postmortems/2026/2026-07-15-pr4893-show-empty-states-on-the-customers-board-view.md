---
pr: 4893
title: "fix(crm): show empty states on the Customers board view"
date: 2026-07-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyKanban.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): show empty states on the Customers board view

[#4893](https://github.com/macro-inc/macro/pull/4893), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Customers kanban board only mirrored the list view's no-team / CRM-disabled empty states. With CRM enabled and no companies, it rendered a row of bare stage columns instead of the `No customers yet` panel the list shows.

The board now routes through the same `EmptyState` component as the list whenever the source resolves with zero companies, so it also picks up the list's other empty states:

- **No customers yet** — CRM enabled, no companies
- **No results** — an active search matched nothing
- **No items matching the filters** — active refinements (stage/owner filters) excluded everything, with the clear-filters banner
- The existing no-team / CRM-disabled states, unchanged

The empty-state gate waits for `source.isFetching()` to settle so the panel doesn't flash during refetches, and honors the `FORCE_EMPTY_STATES` debug setting like the list view does.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
