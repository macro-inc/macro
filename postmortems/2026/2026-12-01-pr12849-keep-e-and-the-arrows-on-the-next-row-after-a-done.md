---
pr: 12849
title: "fix(notifications): keep e and the arrows on the next row after a done"
date: 2026-12-01
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/browser-test/keyboard-done.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep e and the arrows on the next row after a done

[#12849](https://github.com/macro-inc/macro/pull/12849), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In Notifications, marking the focused row done with `e` moved the preview to the next row but left the list's keyboard focus on the row that had just left, so pressing `e` again did nothing and Down started over at the first row of the list. A done now moves the list's focus to where the preview goes (the next row, the stack's next notification, or the stack's row once one notification is left), and first settles a preview that is still catching up with Down, so `e` pressed right after Down no longer leaves the preview on the removed row. A backend-free browser test (`keyboard-done.browser.e2e.ts`) presses `e` repeatedly on rows and unfolded stacks, with and without a preview, and the Notifications agent guide now describes where focus goes.


Unrelated to this change: CI on 4c464a0 hit a 5 s timeout in `apps/web/src/features/block-pr/queries/pr-links-query.test.ts` ("sends no Soup request for a kind with no ids"); it passes locally and passed on the previous head, so only that job was re-run.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/browser-test/keyboard-done.browser.e2e.ts`
- `apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx`

## Prior art

_not recorded_
