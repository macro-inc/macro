---
pr: 723
title: "fix: empty state drawer"
date: 2025-12-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/core/component/Toast/Toast.tsx"
severity: user-facing
source: enriched
---

# fix: empty state drawer

[#723](https://github.com/macro-inc/macro/pull/723), merged 2025-12-18.

## Symptom

The help drawer for an empty unified list appeared after a two-second delay.

## Root cause

`UnifiedListEmptyState.tsx` used `EMPTY_STATE_HELP_DRAWER_TIMEOUT_MS = 2000`.

## Fix

`UnifiedListEmptyState.tsx` sets the delay to zero. `Dock.tsx` also returns focus through the global split manager after the updated action.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#109](https://github.com/macro-inc/macro/pull/109): Fixed the visibility condition for the same help drawer when the view contained items.
