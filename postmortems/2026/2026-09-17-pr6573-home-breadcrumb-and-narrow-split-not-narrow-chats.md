---
pr: 6573
title: "fix(app-views): home breadcrumb and narrow split, not narrow chats rail"
date: 2026-09-17
area: "app-views"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailSection.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/SlimChannelsRail.tsx"
  - "apps/web/src/features/channels-view/constants.ts"
  - "apps/web/src/features/channels-view/persistence.ts"
  - "apps/web/src/features/channels-view/types.ts"
  - "apps/web/src/features/inbox-view/components/HomeChatStart.tsx"
  - "apps/web/src/features/inbox-view/components/InboxList.tsx"
  - "apps/web/src/features/inbox-view/inbox-view.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(app-views): home breadcrumb and narrow split, not narrow chats rail

[#6573](https://github.com/macro-inc/macro/pull/6573), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

The channels view selected a slim rail from split width, and the preview had separate navigation controls.

## Fix

`channels-view.tsx` removes its width-driven rail selection and `channels-view-context.tsx` drops the corresponding state. `PreviewPanel.tsx` uses `ViewShell.TopBar`, with split label and sidebar title spacing updates.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6426](https://github.com/macro-inc/macro/pull/6426): Changed the view header and slim channels rail.
