---
pr: 1156
title: "fix(mail): let j and k take the keyboard back so Enter opens the highlighted email"
date: 2026-12-12
area: "mail"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/list/README.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/tests/email-e2e/ways-list2-cursor.spec.ts"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-12-pr1156-let-j-and-k-take-the-keyboard-back-so-enter-opens-the-highlighted-email.md"
severity: user-facing
source: written
---

# fix(mail): let j and k take the keyboard back so Enter opens the highlighted email

[#1156](https://github.com/macro-inc/macro-internal/pull/1156).

## Symptom

In Mail, j and k kept moving the highlighted email, but Enter stopped opening
it. Clicking an email and backing out made Enter work again. It shows where a
click focuses the button it lands on, as in the desktop app and Chromium.

## Root cause

A click on a Mail sidebar item (Inbox, a folder) or on a header control (Filter,
once its menu closed with Escape) leaves browser focus on that button. j and k
are hotkeys of the split, so they still moved the highlight. Enter goes through
Mail's own rule (`emailListHandlesKeyEvent`), which leaves Enter to any focused
button or link, so it pressed the button again. Re-pressing Inbox shows nothing,
and re-pressing Filter reopens its menu. The shared list hook brings the keyboard
back into the list when the highlight moves, but only for a list that passes its
own element (`element`). `EmailList` never passed one, so focus stayed on the
button until a row was clicked.

## Fix

`EmailList` passes its grid as `element` to `useListInteractions`. Moving the
highlight with j, k, the arrows, Home or End now focuses the grid, so the next
Enter opens the highlighted email. Mail's own Enter rule is unchanged: a focused
header button, row action or link still answers Enter until the highlight moves.
The shared list hook is unchanged.

## How it was found

A user report. Reproduced on dev with a test account in Chromium: after a click
on the sidebar's Inbox, `document.activeElement` stayed on that button through
j, k and Escape.

## Prevention

`apps/web/tests/email-e2e/ways-list2-cursor.spec.ts` clicks the sidebar's Inbox
item, and opens and closes the Filter menu. Each time it moves the cursor with
j/k and checks that Enter opens the row the cursor is on. Without the fix it
fails.

## Prior art

- [#12423](https://github.com/macro-inc/macro/pull/12423): added
  `emailListHandlesKeyEvent`, which leaves Enter to focused Mail buttons. Nothing
  brought the keyboard back after that.
- [#13258](https://github.com/macro-inc/macro/pull/13258): added the shared
  list's `element` boundary, under which moving the highlight brings the keyboard
  back into the list. Mail never adopted it.
- [#13237](https://github.com/macro-inc/macro/pull/13237): Mail after Trash and
  Undo. Any step that strands focus outside the list has to hand it back.
- [#13139](https://github.com/macro-inc/macro/pull/13139): the same lesson in
  Notifications, where Clear and the Undo notice held focus.
