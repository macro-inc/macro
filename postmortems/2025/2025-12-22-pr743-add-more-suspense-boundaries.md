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
source: enriched
---

# fix: Add more suspense boundaries

[#743](https://github.com/macro-inc/macro/pull/743), merged 2025-12-22.

## Symptom

The channel could encounter a missing scope ID when reading its hotkey scope.

## Root cause

In `core/component/BlockContainer.tsx`, the hotkey scope was registered after code that could access it from the channel.

## Fix

Move `useHotkeyDOMScope` and `setHotkeyScope` earlier in `BlockContainer.tsx`. Add Suspense boundaries around app layout controls and block content, including in the channel block.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
