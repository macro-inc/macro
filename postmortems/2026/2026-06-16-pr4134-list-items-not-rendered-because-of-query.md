---
pr: 4134
title: "fix(soup): list items not rendered because of query cancellation"
date: 2026-06-16
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(soup): list items not rendered because of query cancellation

[#4134](https://github.com/macro-inc/macro/pull/4134), merged 2026-06-16.

## Symptom

The entity list could stay blank on refresh when another open split updated it optimistically on mount.

## Root cause

The normalized cache helpers canceled list queries before optimistic writes, including initial fetches with no data. Cancellation could leave the query pending and idle.

## Fix

`normalized-cache/operations.ts` limits cancellation to queries that already contain data, allowing initial fetches to finish. `soup-view-context.tsx` also uses the source's enabled flag when enabling the list query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
