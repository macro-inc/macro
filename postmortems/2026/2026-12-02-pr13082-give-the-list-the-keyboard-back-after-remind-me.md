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
source: enriched
---

# fix(row-menu): give the list the keyboard back after Remind me and Custom mute

[#13082](https://github.com/macro-inc/macro/pull/13082), merged 2026-12-02.

## Symptom

After closing Remind me or custom Mute from a row menu in Mail or Home, list navigation keys stopped working until another click.

## Root cause

The dialog tried to restore focus to the menu item that opened it, but the menu had already unmounted.

## Fix

The reminder and snooze actions return dialog handles so the row action can restore focus after closing. `EmailList.tsx` and `HomeList.tsx` provide their list focus callbacks.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/soup/createSoupEntityActions.test.ts` covers focus restoration after a row action.

## Prior art

None found.
