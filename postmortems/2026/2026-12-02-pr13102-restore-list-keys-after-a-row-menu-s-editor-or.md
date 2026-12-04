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
source: backfilled
---

# fix(row-menu): restore list keys after a row menu's editor or dialog

[#13102](https://github.com/macro-inc/macro/pull/13102), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`EntityActionListState.restoreFocus` is the hook #13082 added. A list supplies it to get the keyboard back once something the row menu opened has closed. Without it the menu falls back to `restoreSoupFocus`, which only finds a Soup view. None of the lists that build their state with `toEntityActionListState` is a Soup view, so each now passes the restore it already gives its hotkeys:

- Tasks, Drive and channel Calls focus their grid.
- The Chat sidebar focuses its list on the row the list already points at, through a new `focusList` on the rail context. It doesn't re-target the menu's own channel, because Delete has already moved the list to the next row by the time it restores.
- The touch Agents sidebar focuses its keyboard list.
- The desktop Agents sidebar and Archived conversations have no list keyboard, so they focus the open button of the row the menu came from, or the first row when that one is gone or in a collapsed section. Archived rows now carry the same `data-agent-session-row` attribute as sidebar rows, so one helper finds both.

The shared actions that open a dialog (Share, Rename, Move to folder, Remove from folder, Delete) restored focus with `restoreSoupFocus` directly. They now go through the list's own restore first, as Remind me and Custom mute do. Single-row Share never restored focus at all: it opened the share modal and returned. It now returns the modal's handle, and the row menu restores the list once the modal is dismissed, as it does for Remind me.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`
- `apps/web/src/features/agents-view/views/archived-conversations/archived-conversations.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelRailItems.test.tsx`
- `apps/web/src/features/next-soup/actions/make-share-action.test.ts`
- `apps/web/src/features/soup/createSoupEntityActions.test.ts`

## Prior art

_not recorded_
