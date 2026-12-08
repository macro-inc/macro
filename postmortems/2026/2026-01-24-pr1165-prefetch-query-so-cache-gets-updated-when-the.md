---
pr: 1165
title: "fix: prefetch query so cache gets updated when the channel name is needed"
date: 2026-01-24
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/EntityModal/RenameView.tsx"
severity: user-facing
source: enriched
---

# fix: prefetch query so cache gets updated when the channel name is needed

[#1165](https://github.com/macro-inc/macro/pull/1165), merged 2026-01-24.

## Symptom

After renaming a channel, returning to Soup and reopening the channel could show the old name.

## Root cause

The rename flow in `js/app/packages/app/component/EntityModal/RenameView.tsx` no longer invalidated the channel query, and the subsequent channel GET returned stale data.

## Fix

The rename mutation's `onSettled` handler prefetches the channel query by entity ID. This refreshes the cache used when the channel opens again.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1164](https://github.com/macro-inc/macro/pull/1164): Removed channel query invalidation to keep the renamed channel title current in the top bar.
