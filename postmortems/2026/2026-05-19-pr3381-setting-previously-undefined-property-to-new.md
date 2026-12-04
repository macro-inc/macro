---
pr: 3381
title: "fix(soup): setting previously undefined property to new value updated normy cache"
date: 2026-05-19
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/properties/entity.ts"
severity: user-facing
source: enriched
---

# fix(soup): setting previously undefined property to new value updated normy cache

[#3381](https://github.com/macro-inc/macro/pull/3381), merged 2026-05-19.

## Symptom

Setting a previously unset property could leave the list row stale until refetch.

## Root cause

In `optimisticUpdateSoupEntityProperty` in `queries/properties/entity.ts`, the update for an existing property changed only its value. The diff records that the normalized cache did not pick up a value-only change.

## Fix

The helper constructs a replacement property with the new value and a changed definition timestamp to trigger cache normalization. It builds a property when the definition is absent and appends it only when no matching definition is in the list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2668](https://github.com/macro-inc/macro/pull/2668): Earlier optimistic property updates in the same list cache.
