---
pr: 5758
title: "fix: move reminders from sidebar to inbox"
date: 2026-08-19
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/tab-lists.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/reminders/ReminderComposerModal.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
severity: user-facing
source: enriched
---

# fix: move reminders from sidebar to inbox

[#5758](https://github.com/macro-inc/macro/pull/5758), merged 2026-08-19.

## Symptom

Scheduled reminders were accessed through their own sidebar entry.

## Root cause

`sidebar.tsx` exposed a dedicated Reminders link, and Inbox had no equivalent tab.

## Fix

The sidebar removes the Reminders link. `soup-filter-presets.ts` adds an Inbox tab for scheduled reminders, and the view gates it behind the reminders flag. `make-mark-done-action.ts` allows cancellation from that tab.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
