---
pr: 13102
title: "fix(row-menu): restore list keys after a row menu's editor or dialog"
date: 2026-12-02
area: "row-menu"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/agents-view/components/archived-row/root.tsx"
  - "apps/web/src/features/agents-view/views/agents-sidebar/agents-sidebar.tsx"
  - "apps/web/src/features/agents-view/views/archived-conversations/archived-conversation-row.tsx"
  - "apps/web/src/features/agents-view/views/archived-conversations/archived-conversations.test.tsx"
  - "apps/web/src/features/agents-view/views/archived-conversations/archived-conversations.tsx"
  - "apps/web/src/features/agents-view/views/shared/conversation-row/focus-conversation-row.ts"
  - "apps/web/src/features/channel/Calls/ChannelCallsTab.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelRailItems.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRailContext.ts"
  - "apps/web/src/features/drive-view/views/drive-list.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/make-move-to-project-action.ts"
  - "apps/web/src/features/next-soup/actions/make-remove-from-project-action.ts"
  - "apps/web/src/features/next-soup/actions/make-rename-action.ts"
  - "apps/web/src/features/next-soup/actions/make-share-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-share-action.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
severity: user-facing
source: enriched
---

# fix(row-menu): restore list keys after a row menu's editor or dialog

[#13102](https://github.com/macro-inc/macro/pull/13102), merged 2026-12-02.

## Symptom

Closing a row menu's editor or dialog could leave Tasks, Drive, Chat, Calls or Agents keyboard shortcuts inactive until the user clicked again.

## Root cause

Non-Soup lists did not pass `EntityActionListState.restoreFocus`, and shared actions fell back to Soup-only focus restoration. Single-row Share returned no dismissal handle.

## Fix

Supply the appropriate focus callback for each list and use it before the Soup fallback. Return the Share modal handle so the row menu can restore focus when it closes.

## How it was found

_not recorded_

## Prevention

Update focus and dialog coverage in `AgentsSidebar.test.tsx`, `ChannelRailItems.test.tsx`, `make-share-action.test.ts` and `createSoupEntityActions.test.ts`.

## Prior art

- [#13082](https://github.com/macro-inc/macro/pull/13082): Introduced the row-action focus hook for Mail and Home.
