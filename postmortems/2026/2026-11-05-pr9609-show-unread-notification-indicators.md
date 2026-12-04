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
source: backfilled
---

# fix(favorites): show unread notification indicators

[#9609](https://github.com/macro-inc/macro/pull/9609), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Favorites lacked the unread notification indicators shown on other sidebar rows.

## Fix

- Show unread dots in both Chat sidebar designs and in Task, Drive, and Review favorites.
- Include off-page favorite channels without inflating channel-section counts.
- Hydrate other rendered favorites through the existing Soup entity query and read their attached notifications with the shared notification helpers.
- Reuse existing notification subscriptions and local read/done overrides without a separate notification query or refresh registry.
- Document the sidebar behavior and existing notification-system reuse.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.test.ts`

## Prior art

_not recorded_
