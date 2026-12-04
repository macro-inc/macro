---
pr: 13082
title: "fix(row-menu): give the list the keyboard back after Remind me and Custom mute"
date: 2026-12-02
area: "row-menu"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-create-reminder-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mute-action.ts"
  - "apps/web/src/features/notifications/SnoozeNotificationsDialog.tsx"
  - "apps/web/src/features/reminders/reminder-composer.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
severity: user-facing
source: backfilled
---

# fix(row-menu): give the list the keyboard back after Remind me and Custom mute

[#13082](https://github.com/macro-inc/macro/pull/13082), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

In Mail and on Home, Remind me and Mute's Custom choice open a dialog from a row's menu. A dialog returns focus to whatever had it when it opened. Here that is the menu item, which is gone once the menu closes, so focus fell to the page. The arrows, j/k and E then did nothing until a click on the list, whether the dialog was saved or cancelled. The `h` hotkey opens the same reminder dialog from the list itself, so it already returned focus to the list.

## Fix

- `openReminderComposer` and `openSnoozeNotifications` return their dialog handle (`makeMuteAction().snooze` passes it on). Callers that ignore it are unchanged.
- The row menu (`createSoupEntityActions`) waits for that dialog to close. When the close reason is `dismissed` (a save or a cancel), it gives the list the keyboard back two frames later, after the dialog's own focus restore has run. Other close reasons leave focus alone.
- `EntityActionListState` gains an optional `restoreFocus`, which `toEntityActionListState` passes through. Mail and Home set it to the function their list hotkeys already use (Mail's grid, Home's list root). Lists without one are Soup views, which `restoreSoupFocus` finds by their split, as before.
- The row menu's property editors now restore focus the same way. Before this change they always called `restoreSoupFocus`, which finds nothing in Mail or Home.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/soup/createSoupEntityActions.test.ts`

## Prior art

_not recorded_
