---
pr: 13052
title: "fix(previews): keep list keys working on items open in another split"
date: 2026-12-02
area: "previews"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "apps/web/src/features/home/home-view-context.test.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(previews): keep list keys working on items open in another split

[#13052](https://github.com/macro-inc/macro/pull/13052), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

In Home, Chat, Mail and Tasks, a keyboard move onto an item another split already showed ("Content already open") made that split active while keyboard focus stayed in the list. A list's keys only work while its split is active, and the split layout switches the active split only when focus moves, so the arrows or `j`/`k` stopped until the person clicked into the list again. Notifications had the same problem and now keeps its list active.

## Fix

`createPreviewSelectionGuard` already has an opt-in yield option, `keepActive`, that leaves the current split active instead of bringing forward the split that shows the item. The guard still says "Content already open". Each host now passes it for the selections that follow the keyboard:

- Home: every preview except a click or Enter, i.e. the debounced follow after a cursor move and moving on from a done.
- Chat: the rail's debounced follow after a cursor move.
- Mail: the reading pane's follow after a cursor move or a done, and stepping from an open thread (`j`/`k` or the header's arrows, beside the list or full width), including moving on from a done or a saved reminder there.
- Tasks: stepping from a task in the Tasks view. The Tasks list itself has no keyboard-follow preview, so arrowing there was never affected.

Each host's route effect (Back/Forward) passes it too. The split router already skips history entries open in another split, so this only matters for an item held where the router can't see it, such as a Notifications preview; it follows the Notifications change for the same effect.

Mail's `openThread`, Tasks' `openTask` and Chat's `setSelectedChannel` gain a `keepActive` option for this; Home maps it from its existing `activate` flag. Stepping takes it whether it came from a key or the header's arrows, as Notifications does for moving on from a done.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/channels-view-context.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts`
- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`
- `apps/web/src/features/home/home-view-context.test.tsx`
- `apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx`

## Prior art

_not recorded_
