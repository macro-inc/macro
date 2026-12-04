---
pr: 1287
title: "fix: force mount hover card open"
date: 2026-02-03
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/HoverCard.tsx"
severity: user-facing
source: enriched
---

# fix: force mount hover card open

[#1287](https://github.com/macro-inc/macro/pull/1287), merged 2026-02-03.

## Symptom

A parent hover card could close while a nested card stayed open.

## Root cause

`HoverCard.tsx` kept the parent mounted when `nestedOpenCount()` was positive but still accepted a delayed transition to closed.

## Fix

Reject close transitions when the parent has open children. Use the nested count for `forceMount` so both mount state and open state track the child lifecycle.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1282](https://github.com/macro-inc/macro/pull/1282): Moved item previews onto the shared hover card used here.
