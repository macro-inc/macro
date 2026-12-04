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
source: enriched
---

# fix(crm): show empty states on the Customers board view

[#4893](https://github.com/macro-inc/macro/pull/4893), merged 2026-07-15.

## Symptom

The Customers board showed empty stage columns when there were no companies or no
matches for the current search or filters.

## Root cause

`CompanyKanban` selected its `EmptyState` only when CRM was unavailable.

## Fix

`apps/web/src/features/next-soup/soup-view/views/companies/CompanyKanban.tsx` uses the
list's empty-state component once a fetch settles with zero companies. It passes search
and filter state, enables clearing refinements, and honors the forced-empty debug
setting.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
