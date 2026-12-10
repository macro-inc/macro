---
pr: 500
title: "fix(notifications-inbox): keep list focus off the hovered row"
date: 2026-12-10
area: "notifications-inbox"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-stack-item.tsx"
  - "apps/web/src/features/notifications-inbox/views/condensed-notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: written
---

# fix(notifications-inbox): keep list focus off the hovered row

[#500](https://github.com/macro-inc/macro-internal/pull/500).

## Symptom

In the Notifications inbox, pressing `e` (Mark done) completed the row under
the mouse instead of the row the reader had focused with the keyboard or a
click. The hovered row kept the focused tint after the pointer left, so two
rows could look focused and it was unclear which one `e` would act on.

## Root cause

Every notification row, unfolded notification and condensed row called
`list.focus.set(id, { reason: 'hover' })` on mouse move or enter, so the list's
keyboard focus followed the pointer and stayed on the last hovered row. The
highlight separately read the list's focus or the shown row, so the two could
disagree and two rows looked focused.

## Fix

Removed the hover handlers; rows keep their own lighter CSS hover tint. One
current card (the list's focused card, else the shown card) drives both the
highlight and `e`, and `e` focuses the shown card before completing it so focus
moves on. Folding a stack from its row moves focus to the row.

## How it was found

User report of `e` acting on the wrong notification.

## Prevention

None added: the fix removes the hover path, and the interaction needs a browser
suite with a signed-in inbox, which no CI-wired suite has today. The same
`reason: 'hover'` pattern remains in other lists (email, tasks, drive,
projects, channel calls) and is left for separate fixes.

## Prior art

- [#5893](https://github.com/macro-inc/macro/pull/5893): Tab committed the
  hovered guest in the calendar guests picker because the highlight followed
  the mouse; same class of bug.
- [#5564](https://github.com/macro-inc/macro/pull/5564): set the two-tier row
  style (keyboard highlight vs lighter pointer hover) this fix relies on.
- [#8228](https://github.com/macro-inc/macro/pull/8228): treats `list.focus` as
  keyboard-owned state restored per split, which hover writes also overwrote.
