---
pr: 743
title: "fix: Add more suspense boundaries"
date: 2025-12-22
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-email/component/Block.tsx"
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/core/component/BlockContainer.tsx"
  - "js/app/packages/queries/channel/channel.ts"
severity: user-facing
source: backfilled
---

# fix: Add more suspense boundaries

[#743](https://github.com/macro-inc/macro/pull/743), merged 2025-12-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds additional suspense boundaries around elements in `Layout`. Also, adds a `Suspense` around the elements in channel `Block`. 
- Reorders usage of `useHotkeyDOMScope` to fix error with missing scopeId when trying to access it in `Channel.tsx`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
