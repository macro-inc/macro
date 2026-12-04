---
pr: 13596
title: "fix(mail): leave a thread opened from Search back to Search"
date: 2026-12-04
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/block-email/EmailThreadHostView.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.test.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/views/email-detail.tsx"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr13596-leave-a-thread-opened-from-search-back-to-search.md"
severity: user-facing
source: written
---

# fix(mail): leave a thread opened from Search back to Search

[#13596](https://github.com/macro-inc/macro/pull/13596), merged 2026-12-04.

## Symptom

Trashing or marking unread an email thread opened from Search opened the Mail
list instead of returning to Search, and its j/k and Done stepped through Mail's
list, so the person landed in Mail.

## Root cause

`EmailDetailView` treated every thread as part of Mail's list. Trash, Mark
unread and an offline send called `closeThread`, which opens the Mail list, and
the view always handed the thread Mail's list navigation. Only the back arrow
and Escape (#13521) looked at where the thread came from.

## Fix

A thread is reached from Mail when Mail's list opened it (`openedFromList`,
read once as the thread mounts and kept on its history entry, since the reading
pane's cursor replaces Mail's entry and the list also records threads it opens
beside), or when Mail or nothing came before it: its split's previous entry, or in the
native app, whose Back closes the front pane, the pane behind it (as
`EmailBlockAdapter` reads it). Only such a thread gets Mail's list navigation
and closes to the list. Any other thread steps back on those exits, or in the
native app, with nothing earlier in its pane, closes that pane.
`EmailThreadHostView` merges the host with `mergeProps` so its list navigation
stays live instead of being copied at mount.

## How it was found

Found while verifying #13500 on its preview, after trashing a mail opened from Search.

## Prevention

`EmailDetailView.test.tsx` covers a thread from Search on desktop, phone and
the native app (its exits step back, no list navigation); those fail without
the change. Tests for a thread from Mail, in the native app too, and for a
reading-pane thread whose Mail entry was replaced (also after the list opens
another thread beside it, and after Back restores it) guard what must not
change. The live `listNavigation` through `EmailThreadHostView` has no test of its own.

## Prior art

- #13521 made the back arrow and Escape step back through history for a thread
  not reached from Mail; this extends that rule to the other exits.
- #13237 returns the list the keyboard after Trash in the reading pane; that
  still applies only when the thread closes to Mail's list.
- #7032 made Escape close a thread to the list it came from.
