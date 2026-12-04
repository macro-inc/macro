---
pr: 5445
title: "fix(web): preserve soup rows with a Solid store"
date: 2026-08-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/create-soup-state.test.ts"
  - "apps/web/src/features/next-soup/create-soup-state.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(web): preserve soup rows with a Solid store

[#5445](https://github.com/macro-inc/macro/pull/5445), merged 2026-08-05.

## Symptom

Unchanged Soup rows rerendered after row data was refreshed.

## Root cause

Replacing row objects in `createSoupState` changed their identities even when the logical rows matched.

## Fix

Use a Solid store and reconcile rows by `identityKey` in `apps/web/src/features/next-soup/create-soup-state.ts`. Matching rows keep their store proxies across updates.

## How it was found

_not recorded_

## Prevention

Add row identity coverage in `apps/web/src/features/next-soup/create-soup-state.test.ts`.

## Prior art

- [#5429](https://github.com/macro-inc/macro/pull/5429): earlier implementation of the same row preservation fix.
