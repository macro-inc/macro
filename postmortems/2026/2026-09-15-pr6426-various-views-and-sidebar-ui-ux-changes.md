---
pr: 6426
title: "fix(new-layout): various views and sidebar ui/ux changes"
date: 2026-09-15
area: "new-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/CollapsibleSection.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailSection.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/SlimChannelsRail.tsx"
  - "apps/web/src/features/channels-view/constants.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/queries.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/favorites/FavoriteIcon.tsx"
  - "apps/web/src/features/inbox-view/components/InboxHeader.tsx"
  - "apps/web/src/features/property/tags/SidebarTagsSection.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(new-layout): various views and sidebar ui/ux changes

[#6426](https://github.com/macro-inc/macro/pull/6426), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Removes split navigation from the header of each view
- Adds sort controls for channels and dms
- Updates slim rail for channels to not have separate sections for channels and dms
- Unifies UI around expand/collapsing sections
- Adds expand/collapse to the recent chats section
- Adds timestamps to the chats and channel items

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
