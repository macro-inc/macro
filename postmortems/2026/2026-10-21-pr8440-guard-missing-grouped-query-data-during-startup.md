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
source: backfilled
---

# fix(soup): guard missing grouped query data during startup

[#8440](https://github.com/macro-inc/macro/pull/8440), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Opening the app can crash with `Cannot read properties of undefined (reading 'data')` before a grouped Soup query has an input or result. In `currentInitial`, both `query.data?.inputKey` and `JSON.stringify(input())` can be `undefined`, so the equality succeeds and the next expression dereferences missing query data. This reproduces on dev and also blocks browser validation in #8435.

## Fix

- Read the current query result once and safely return no initial data while it is absent.
- Add a regression test that clears the grouped input before the first result and checks that data stays absent and pagination stays unavailable.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/graphql/create-grouped-soup-live-query.test.ts`

## Prior art

_not recorded_
