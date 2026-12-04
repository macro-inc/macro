---
pr: 1718
title: "fix(ai): clear notifications"
date: 2026-02-27
area: "ai"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/block-chat/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(ai): clear notifications

[#1718](https://github.com/macro-inc/macro/pull/1718), merged 2026-02-27.

## Symptom

Chat notifications could stay unread after opening a chat or marking it done.

## Root cause

`makeMarkDoneAction` cleared notifications for email and channel entities only. `ChatBlock` did not mount a read marker.

## Fix

`js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts` adds chats to notification clearing. `js/app/packages/block-chat/component/Block.tsx` mounts `DebouncedNotificationReadMarker` with the current chat ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
