---
pr: 7309
title: "fix(web): let H remind on grouped entity rows"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/list/use-list-interactions.test.ts"
  - "apps/web/src/components/list/use-list-interactions.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: backfilled
---

# fix(web): let H remind on grouped entity rows

[#7309](https://github.com/macro-inc/macro/pull/7309), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

H on an entity inside an expanded group previously collapsed its parent and moved focus to the header, preventing direct reminder creation. H now falls through to Remind me on entity rows and collapses only a focused group header. Left Arrow retains item/parent collapse behavior. H on an already-collapsed header is consumed so a selection elsewhere cannot accidentally open a reminder.

Applies to the native shared list controller and the legacy soup list; task/project/channel disclosure adapters identify their structural headers. Updates the Tasks keyboard guide.

Validation: 29 targeted navigation/reminder tests, TypeScript, and `just check` passed. Real-browser verification passed on the isolated local stack: H opens the focused grouped task reminder and keeps the group open; Left Arrow collapses the parent and focuses its header; H on expanded/collapsed headers never opens a reminder. The local browser loaded the actual bundled JavaScript from disk to bypass recurring ERR_NETWORK_CHANGED failures; API requests used the real local backend.

[Browser screenshot](https://gab-dev.tail90e751.ts.net/email-reminders/grouped-task-h-reminder.png). The Gmail notice belongs to the synthetic local fixture, not the task flow.

Follow-up to merged #7292.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/use-list-interactions.test.ts`
- `apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts`

## Prior art

_not recorded_
