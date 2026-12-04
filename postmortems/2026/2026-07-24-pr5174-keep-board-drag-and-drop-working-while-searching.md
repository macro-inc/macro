---
pr: 5174
title: "fix(crm): keep board drag-and-drop working while searching"
date: 2026-07-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyKanban.tsx"
severity: user-facing
source: enriched
---

# fix(crm): keep board drag-and-drop working while searching

[#5174](https://github.com/macro-inc/macro/pull/5174), merged 2026-07-24.

## Symptom

Searching the Customers board could move matches out of their real stage columns and
make drag-and-drop appear to do nothing.

## Root cause

Search rows omitted CRM properties and bypassed the normalized Soup cache where the
stage-save mutation applied optimistic updates.

## Fix

`apps/web/src/features/next-soup/soup-view/views/companies/CompanyKanban.tsx` reads
available stage properties from the normalized cache and keeps an immediate stage
override for each dropped card. It clears an override after source state catches up and
rolls back only the matching failed drop.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
