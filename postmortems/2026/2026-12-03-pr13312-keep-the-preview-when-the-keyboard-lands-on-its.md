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
source: enriched
---

# fix(notifications): keep the preview when the keyboard lands on its row

[#13312](https://github.com/macro-inc/macro/pull/13312), merged 2026-12-03.

## Symptom

In Notifications, pressing Home or End while a thread control had focus could drop keyboard focus on the next keypress.

## Root cause

Keyboard selection of the already shown row re-aimed its preview in the same way as a click, disturbing focus inside the thread.

## Fix

`inbox-selection.ts` suppresses a new aim request when keyboard following lands on the same row and notification. `notifications-view.tsx` still re-aims on click or Enter.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications-inbox/primitives/inbox-selection.test.ts` adds cases for follow behavior on the displayed row.

## Prior art

- [#13302](https://github.com/macro-inc/macro/pull/13302): Applied the same keyboard-follow behavior in Home.
