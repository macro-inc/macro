---
pr: 6070
title: "fix(reminders): single-panel editor, click-to-edit, and inbox cleanup"
date: 2026-09-01
area: "reminders"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/next-soup/actions/make-copy-link-action.ts"
  - "apps/web/src/features/next-soup/actions/make-edit-reminder-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-edit-reminder-action.ts"
  - "apps/web/src/features/next-soup/filters/configs/entity.ts"
  - "apps/web/src/features/next-soup/filters/configs/index.ts"
  - "apps/web/src/features/next-soup/filters/predicates.ts"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-create-button.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/reminders/ReminderComposerModal.tsx"
  - "apps/web/src/features/reminders/ReminderEditorSplit.tsx"
  - "apps/web/src/features/reminders/ReminderForm.tsx"
  - "apps/web/src/features/reminders/TimezoneSelect.tsx"
  - "apps/web/src/features/reminders/reminder-composer.test.ts"
  - "apps/web/src/features/reminders/reminder-composer.ts"
  - "apps/web/src/features/reminders/reminder-schedule.test.ts"
  - "apps/web/src/features/reminders/reminder-schedule.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
severity: user-facing
source: backfilled
---

# fix(reminders): single-panel editor, click-to-edit, and inbox cleanup

[#6070](https://github.com/macro-inc/macro/pull/6070), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reworks the reminders UI. Editing a reminder now opens in its own split view that previews into the Viewer — with the entity it's about shown as a preview card — instead of a modal over the list; creating one (the inbox "New reminder" button or "Remind me" on an entity) still uses a compact modal, and both share one form. The inbox card titles with the reminder's own name and shows its firing time or recurrence cadence, and the broken Copy Link option is removed for reminders in both the hotkey and right-click menus. Mark-done-vs-delete clarity and the empty-state documentation link are left as follow-ups.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-edit-reminder-action.test.ts`
- `apps/web/src/features/reminders/reminder-composer.test.ts`
- `apps/web/src/features/reminders/reminder-schedule.test.ts`

## Prior art

_not recorded_
