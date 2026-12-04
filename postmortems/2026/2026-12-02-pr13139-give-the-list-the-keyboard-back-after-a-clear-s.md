---
pr: 13139
title: "fix(notifications): give the list the keyboard back after a clear's undo"
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/browser-test/clear-undo.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-list.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-notices.test.tsx"
  - "apps/web/src/features/notifications-inbox/views/inbox-notices.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
severity: user-facing
source: backfilled
---

# fix(notifications): give the list the keyboard back after a clear's undo

[#13139](https://github.com/macro-inc/macro/pull/13139), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After clearing notifications by kind, Undo on the Cleared notice left the keyboard on the page, and Cmd+Z left it on the Clear menu's button, so the list's keys stopped working until a click (or Enter reopened the menu). The notice's Undo now keeps the keyboard where it was, and as a clear's undo starts, from either route, the list takes the keyboard back as it does for a done's undo, unless the person has moved to another split or out of the list's column. The browser harness gains a `?notices` mode (notices, a clear that hides rows, and the Cmd+Z hotkey) for the new tests.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/browser-test/clear-undo.browser.e2e.ts`
- `apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx`
- `apps/web/src/features/notifications-inbox/primitives/inbox-list.test.ts`
- `apps/web/src/features/notifications-inbox/views/inbox-notices.test.tsx`

## Prior art

_not recorded_
