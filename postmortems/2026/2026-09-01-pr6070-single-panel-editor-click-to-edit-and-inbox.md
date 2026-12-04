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
source: enriched
---

# fix(reminders): single-panel editor, click-to-edit, and inbox cleanup

[#6070](https://github.com/macro-inc/macro/pull/6070), merged 2026-09-01.

## Symptom

A reminder's Copy Link action could produce a link that did not open.

## Root cause

`make-copy-link-action.ts` allowed all entity types, even though reminders have no shareable block URL.

## Fix

The copy action and split file menu check whether a link is supported before exposing the action. Existing reminders open in `ReminderEditorSplit` with an entity preview, and new reminders use the shared form in a modal.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/actions/make-edit-reminder-action.test.ts` and the reminder composer and schedule tests under `apps/web/src/features/reminders` changed with the editor flow.

## Prior art

- [#5758](https://github.com/macro-inc/macro/pull/5758): moved reminders into the inbox, where this change updates editing and display.
