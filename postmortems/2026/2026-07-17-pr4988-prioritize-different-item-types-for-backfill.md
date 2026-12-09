---
pr: 4988
title: "fix: prioritize different item types for backfill"
date: 2026-07-17
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix: prioritize different item types for backfill

[#4988](https://github.com/macro-inc/macro/pull/4988), merged 2026-07-17.

## Symptom

Backfilling calls and other less-used items could delay loading documents and tasks.

## Root cause

The previous shared backfill used an all-items checkpoint alongside a separate email backfill.

## Fix

Define separate item-type backfill lanes in `queries/soup/backfill.ts`, including one for core entities. Start them together through `useSoupBackfills` in `Root.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
