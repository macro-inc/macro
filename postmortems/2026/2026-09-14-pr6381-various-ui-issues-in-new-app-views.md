---
pr: 6381
title: "fix: various ui issues in new app views"
date: 2026-09-14
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailSection.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/SlimChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailState.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useOffscreenActivity.ts"
  - "apps/web/src/features/favorites/FavoriteContextMenu.tsx"
  - "apps/web/src/features/favorites/sidebar/favorites-section.tsx"
  - "apps/web/src/features/inbox-view/inbox-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/theme.ts"
severity: user-facing
source: enriched
---

# fix: various ui issues in new app views

[#6381](https://github.com/macro-inc/macro/pull/6381), merged 2026-09-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use `CONVERSATION_CARD_HEIGHT` for mobile virtual-list sizing in `ChannelsMobileView.tsx`. Update channel rail items and activity handling under `features/channels-view/components/rail/`, along with favorites and inbox presentation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
