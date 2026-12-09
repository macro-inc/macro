---
pr: 3413
title: "fix(styling): toolbar dropdown and unread messages"
date: 2026-05-20
area: "styling"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/NewCallButton.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/create-button-style.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitFileMenu.tsx"
severity: user-facing
source: enriched
---

# fix(styling): toolbar dropdown and unread messages

[#3413](https://github.com/macro-inc/macro/pull/3413), merged 2026-05-20.

## Symptom

The unread-channel rows and Soup toolbar controls used inconsistent sizing or menu styling.

## Root cause

The expanded unread row lacked a fixed height, call and create buttons had separate class definitions, and the split file dropdown lacked the shared menu class.

## Fix

Set an explicit expanded row height in `channels-unread-widget.tsx`. Share `CREATE_BUTTON_CLASS` across the create and call controls and apply `MENU_CONTENT_CLASS` in `SplitFileMenu.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
