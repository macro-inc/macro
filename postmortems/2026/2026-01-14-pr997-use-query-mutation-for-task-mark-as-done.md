---
pr: 997
title: "fix(soup): use query mutation for task mark-as-done"
date: 2026-01-14
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/SoupContext.tsx"
  - "js/app/packages/queries/properties/entity.ts"
severity: user-facing
source: enriched
---

# fix(soup): use query mutation for task mark-as-done

[#997](https://github.com/macro-inc/macro/pull/997), merged 2026-01-14.

## Symptom

_not recorded_

## Root cause

The mark-as-done action in `app/component/SoupContext.tsx` called the properties client directly, bypassing query invalidation for the entity's properties.

## Fix

The action now calls `useSetPropertyStatusCompleteMutation` from `queries/properties/entity.ts`. The mutation invalidates that entity's properties when the request settles.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
