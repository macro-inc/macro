---
pr: 8440
title: "fix(soup): guard missing grouped query data during startup"
date: 2026-10-21
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.ts"
severity: user-facing
source: enriched
---

# fix(soup): guard missing grouped query data during startup

[#8440](https://github.com/macro-inc/macro/pull/8440), merged 2026-10-21.

## Symptom

App startup could crash with “Cannot read properties of undefined (reading 'data')” before a grouped Soup query had input.

## Root cause

In `currentInitial`, the missing query key and serialized missing input both evaluated to `undefined`, leading to a dereference on the equality branch.

## Fix

Read `query.data` once in `create-grouped-soup-live-query.ts` and safely access its data. No result is returned while the initial query is absent.

## How it was found

The PR body records reproducing the crash on development startup.

## Prevention

`apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts` checks missing input before the first result and unavailable pagination.

## Prior art

None found.
