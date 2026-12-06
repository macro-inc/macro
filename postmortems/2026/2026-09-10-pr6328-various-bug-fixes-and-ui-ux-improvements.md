---
pr: 6328
title: "fix(new-layout): various bug fixes and ui/ux improvements"
date: 2026-09-10
area: "new-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/SlimChannelsRail.tsx"
  - "apps/web/src/features/channels-view/queries.ts"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "apps/web/src/features/inbox-view/components/InboxHeader.tsx"
  - "apps/web/src/features/inbox-view/components/InboxList.tsx"
  - "apps/web/src/features/inbox-view/inbox-view.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/index.ts"
  - "apps/web/src/features/next-soup/actions/make-create-reminder-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/soup/SoupEntityContextMenu.tsx"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/features/soup/entity-notifications.ts"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
  - "apps/web/src/lib/queries/channel/message.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(new-layout): various bug fixes and ui/ux improvements

[#6328](https://github.com/macro-inc/macro/pull/6328), merged 2026-09-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ViewShell.tsx` revises the split layout sizing, and `ViewSidebar.tsx` moves padding into its sections. The mobile channel view uses the shared list controller and entity actions.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts` adds coverage for the mark-done action.

## Prior art

None found.
