---
pr: 13312
title: "fix(notifications): keep the preview when the keyboard lands on its row"
date: 2026-12-03
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-selection.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep the preview when the keyboard lands on its row

[#13312](https://github.com/macro-inc/macro/pull/13312), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In Notifications, Home on the first row (or End on the last) with a thread's button focused, then n, dropped the keyboard to the page until a click, because the keyboard follow re-selected the row the preview already showed and re-aimed it as a click does. A keyboard follow onto the shown row and notification now leaves the preview as it is, while a click or Enter still re-aims it, the same rule as Home's fix (#13302), kept in Notifications' own selection rather than the shared preview frame. New cases in the existing inbox-selection test cover the selection, and the first fails without the fix; the view's part (only a click or Enter passes the focus yield) has no unit seam and the backend-free harness has no thread to press n in, so it was walked on the preview instead. A calendar event's preview still re-aims on a keyboard follow, as on Home.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts`

## Prior art

_not recorded_
