---
pr: 6839
title: "fix(channels): remove unread navigation section"
date: 2026-09-23
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts"
  - "apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailActivity.ts"
  - "apps/web/src/features/channels-view/components/rail/hooks/useChannelRailState.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): remove unread navigation section

[#6839](https://github.com/macro-inc/macro/pull/6839), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removes the separate Unread section from the Chat navigation rail. The All tab now shows Favorites, Channels, and DMs; channel unread indicators and label counts remain intact.

Deletes the section-specific rendering, keyboard navigation, persisted collapse state, and unused activity ordering. Updates the affected tests and channel agent guide.

Validation:
- All 44 channel-view tests passed.
- Frontend TypeScript checking and `just check` passed.
- Verified in the browser that the section is absent, Channels collapses and expands, and `]` navigates through Favorites → Channels → DMs.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view-context.test.tsx`
- `apps/web/src/features/channels-view/components/rail/build-channel-rail-rows.test.ts`

## Prior art

_not recorded_
