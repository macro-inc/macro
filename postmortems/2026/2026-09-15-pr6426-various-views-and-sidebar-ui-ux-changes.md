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
source: enriched
---

# fix(new-layout): various views and sidebar ui/ux changes

[#6426](https://github.com/macro-inc/macro/pull/6426), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The channels view adds independent sort controls and combines channels and direct messages in the slim rail. `AgentsSidebar.tsx` adds collapsible recent chats and timestamps, and `ViewShell.tsx` and `CollapsibleSection.tsx` update the shared view chrome.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
