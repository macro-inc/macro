---
pr: 1981
title: "Fix notification-triggered search reloads and sidebar flicker"
date: 2026-03-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# Fix notification-triggered search reloads and sidebar flicker

[#1981](https://github.com/macro-inc/macro/pull/1981), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Narrowed soup query invalidation on notifications**: Channel and document notification handlers now use `refetchSoupEntity` + `invalidateSoupEntity` (per-entity) instead of invalidating all soup queries via `soupKeys._def`. This prevents incoming notifications from retriggering unrelated search requests.
- **Stabilized unread channel ordering in sidebar**: The unread channels list now maintains a stable order — channels only reposition when they enter/leave the unread set, not when notification counts update during refetches.
- **Filtered out currently-viewed channels from unread list**: Channels open in any split are excluded from the unread widget, preventing the brief flash of unread 1 when receiving a notification in a channel you are already viewing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
