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
source: enriched
---

# fix(notifications): give the list the keyboard back after a clear's undo

[#13139](https://github.com/macro-inc/macro/pull/13139), merged 2026-12-02.

## Symptom

Undoing a notification clear from the toast could leave keyboard focus on the page. Using the shortcut could leave it on the Clear button.

## Root cause

Clear undo did not invoke the notification list's focus restoration, and the notice action could move focus when clicked.

## Fix

Pass a return callback through `notifications-inbox/primitives/inbox-list.ts` and keep focus when activating the Undo action. Restore the list's keyboard target if its split and column are still active.

## How it was found

_not recorded_

## Prevention

`clear-undo.browser.e2e.ts`, `inbox-list.test.ts`, and `inbox-notices.test.tsx` cover toast and shortcut undo and focus boundaries.

## Prior art

None found.
