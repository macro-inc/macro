---
pr: 8639
title: "fix(calendar): prompt to enable calendar only for your own inboxes"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/CalendarPermissionPrompt.test.tsx"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx"
  - "apps/web/src/lib/core/component/Toast/tests/fake-toast.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): prompt to enable calendar only for your own inboxes

[#8639](https://github.com/macro-inc/macro/pull/8639), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Gab's dev session kept showing "Enable calendar · Grant calendar access for gabtest2@macro.com", and on a phone the toast covered most of the event details drawer, although gabtest2 is a separate Macro user. The cause is the links list the toast reads: `GET /email/links` returns every inbox the viewer can open, which includes inboxes other Macro users delegated to them through `macro_user_links`. On dev, Gab connected gabtest2's Gmail from Gab's account on June 17, which created such an edge, so gabtest2's inbox (no calendar scope) is a Shared inbox in Gab's list and the toast asked Gab to enable its owner's calendar.

## Fix

- `CalendarPermissionPrompt` only prompts for the viewer's own inboxes (`link.macro_id === userId()`). This follows the calendar code's existing rule: `toCalendarAccounts`, `useCalendarConnectedInboxes` and Settings → Calendar already drop delegated inboxes, because whether a person's calendar syncs is theirs to decide.
- The toast now waits for the viewer's id as well as the flag and the links before it treats an empty list as resolved, so a stored dismissal is not forgotten during startup.
- Settings → Email is unchanged: a Shared inbox still offers its explicit Enable calendar button, which is the documented way to opt in for any inbox.
- The calendar agent guide says which inboxes the toast covers.
- The call prompt's fake toaster moved to `lib/core/component/Toast/tests` and now renders each toast's body, so the prompt test clicks the Grant access button a viewer would see.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/CalendarPermissionPrompt.test.tsx`
- `apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx`
- `apps/web/src/lib/core/component/Toast/tests/fake-toast.tsx`

## Prior art

_not recorded_
