---
pr: 14985
title: "fix(notifications): keep e on the clicked row when the pointer moves"
date: 2026-12-09
area: "notifications"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/components/notification-stack-item.tsx"
  - "apps/web/src/features/notifications-inbox/views/condensed-notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/tests/channels-e2e/ledger/inventory.tsv"
  - "apps/web/tests/channels-e2e/notifications-inbox.spec.ts"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: written
---

# fix(notifications): keep e on the clicked row when the pointer moves

[#14985](https://github.com/macro-inc/macro/pull/14985).

## Symptom

In the Notifications inbox, after clicking or right-clicking a row, moving
the pointer over another row on its way elsewhere made `e` mark that other
row done, and left it highlighted beside the clicked one after the pointer
had gone. A notification arriving above the clicked row slid another row
under a resting pointer, and the next small pointer move handed `e` to it.

## Root cause

Rows, stack items and condensed rows set the list's focus on `mousemove` /
`mouseenter` (`list.focus.set(id, { reason: 'hover' })`), following the
hover-focuses convention of the app's other lists. The focus is what `e`,
Enter and the arrows act on and what the row highlight shows, and nothing
cleared it when the pointer left, so the last row crossed kept both.

## Fix

The rows no longer have a hover handler: only a click, a row menu or the keys
move the list's focus. Hover still tints the row and shows its Mark done
button through CSS.

## How it was found

User report, reproduced on a local stack with synthetic accounts.

## Prevention

`apps/web/tests/channels-e2e/notifications-inbox.spec.ts` NOTIF-01 to NOTIF-03
fail on the old code (clicked or menu row, then the pointer crossing another
row; an arriving notification plus a one-pixel pointer move) and pass now;
NOTIF-04 keeps Undo restoring the latest done. The feature's `AGENTS.md`
records why rows take no hover focus.

## Prior art

- #8719 added the inbox with hover setting the list's focus, as other lists did.
- #962 moved list hover from `mouseover` to `mousemove` so a row scrolled under
  a still pointer was not selected; a pointer move after the rows shift still was.
- #6003 added the list controller with its `hover` focus reason.
- #12849, #14620: focus moves to the next row after a done; unchanged here.
- #13005: the Home list keeps the open item when another row is done.
