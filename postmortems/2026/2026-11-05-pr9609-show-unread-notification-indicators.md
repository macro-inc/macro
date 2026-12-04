---
pr: 9609
title: "fix(favorites): show unread notification indicators"
date: 2026-11-05
area: "favorites"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/ChannelFavoriteRows.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.test.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailState.ts"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/favorites/FavoriteUnreadIndicator.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsSidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(favorites): show unread notification indicators

[#9609](https://github.com/macro-inc/macro/pull/9609), merged 2026-11-05.

## Symptom

Sidebar favorites lacked unread notification indicators.

## Root cause

Favorite rows did not receive the channel activity or entity notification state used by other sidebar rows.

## Fix

Include favorite channels in the rail activity lookup without adding them to section counts. Use `FavoriteUnreadIndicator.tsx` and existing entity queries for task, drive, and review favorites.

## How it was found

_not recorded_

## Prevention

Extend `ChannelsRail.test.tsx` and `useChannelRailActivity.test.ts` for favorite-channel coverage.

## Prior art

None found.
